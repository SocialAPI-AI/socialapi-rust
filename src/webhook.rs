use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aws_lc_rs::{constant_time, hmac};
use reqwest::header::HeaderMap;

/// How far a delivery's timestamp may be from now when [`verify_webhook`] gets no tolerance.
pub const DEFAULT_WEBHOOK_TOLERANCE: Duration = Duration::from_secs(5 * 60);

/// A webhook delivery failed [`verify_webhook`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid webhook signature")]
pub struct InvalidWebhookSignature;

/// Checks the `X-SocialAPI-Signature-V2` and `X-SocialAPI-Timestamp` headers of a webhook
/// delivery against your endpoint secret.
///
/// Pass the raw request body, before any JSON decoding. A tolerance of `None` uses
/// [`DEFAULT_WEBHOOK_TOLERANCE`].
pub fn verify_webhook(
    secret: &str,
    body: &[u8],
    headers: &HeaderMap,
    tolerance: Option<Duration>,
) -> Result<(), InvalidWebhookSignature> {
    verify_webhook_at(secret, body, headers, tolerance, SystemTime::now())
}

fn verify_webhook_at(
    secret: &str,
    body: &[u8],
    headers: &HeaderMap,
    tolerance: Option<Duration>,
    now: SystemTime,
) -> Result<(), InvalidWebhookSignature> {
    let header = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let timestamp = header("X-SocialAPI-Timestamp").ok_or(InvalidWebhookSignature)?;
    let signature = header("X-SocialAPI-Signature-V2").ok_or(InvalidWebhookSignature)?;

    let sent: u64 = timestamp.parse().map_err(|_| InvalidWebhookSignature)?;
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    if now.abs_diff(Duration::from_secs(sent)) > tolerance.unwrap_or(DEFAULT_WEBHOOK_TOLERANCE) {
        return Err(InvalidWebhookSignature);
    }

    let mut mac = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes()));
    mac.update(timestamp.as_bytes());
    mac.update(b".");
    mac.update(body);
    let mut expected = String::from("sha256=");
    for byte in mac.sign().as_ref() {
        expected.push_str(&format!("{byte:02x}"));
    }
    constant_time::verify_slices_are_equal(expected.as_bytes(), signature.as_bytes())
        .map_err(|_| InvalidWebhookSignature)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reference vector shared by every SDK: HMAC-SHA256("whsec_test", "1700000000." + body).
    const SECRET: &str = "whsec_test";
    const TIMESTAMP: u64 = 1_700_000_000;
    const BODY: &[u8] = br#"{"event":"comment.received"}"#;
    const SIGNATURE: &str =
        "sha256=a1c084394bcdc1743e02d34447378108cde7b6ac0c963bd211e97ba76bb3f3bf";

    fn headers() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("X-SocialAPI-Timestamp", TIMESTAMP.into());
        headers.insert("X-SocialAPI-Signature-V2", SIGNATURE.parse().unwrap());
        headers
    }

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    const VALID: Result<(), InvalidWebhookSignature> = Ok(());
    const INVALID: Result<(), InvalidWebhookSignature> = Err(InvalidWebhookSignature);

    #[test]
    fn a_signed_delivery_is_accepted() {
        let now = at(TIMESTAMP + 60);
        assert_eq!(
            verify_webhook_at(SECRET, BODY, &headers(), None, now),
            VALID
        );
    }

    #[test]
    fn a_wrong_secret_is_rejected() {
        let now = at(TIMESTAMP);
        assert_eq!(
            verify_webhook_at("wrong", BODY, &headers(), None, now),
            INVALID
        );
    }

    #[test]
    fn a_changed_body_is_rejected() {
        let now = at(TIMESTAMP);
        assert_eq!(
            verify_webhook_at(SECRET, b"{}", &headers(), None, now),
            INVALID
        );
    }

    #[test]
    fn a_missing_or_malformed_header_is_rejected() {
        for name in ["X-SocialAPI-Timestamp", "X-SocialAPI-Signature-V2"] {
            let mut changed = headers();
            changed.remove(name);
            let now = at(TIMESTAMP);
            assert_eq!(
                verify_webhook_at(SECRET, BODY, &changed, None, now),
                INVALID
            );
            changed.insert(name, "not valid".parse().unwrap());
            assert_eq!(
                verify_webhook_at(SECRET, BODY, &changed, None, now),
                INVALID
            );
        }
    }

    #[test]
    fn the_default_tolerance_is_5_minutes_each_way() {
        for (now, expected) in [
            (TIMESTAMP + 300, VALID),
            (TIMESTAMP + 301, INVALID),
            (TIMESTAMP - 300, VALID),
            (TIMESTAMP - 301, INVALID),
        ] {
            let result = verify_webhook_at(SECRET, BODY, &headers(), None, at(now));
            assert_eq!(result, expected, "at {now}");
        }
    }

    #[test]
    fn the_tolerance_can_be_set() {
        let tolerance = Some(Duration::from_secs(10));
        for (now, expected) in [(TIMESTAMP + 10, VALID), (TIMESTAMP + 11, INVALID)] {
            let result = verify_webhook_at(SECRET, BODY, &headers(), tolerance, at(now));
            assert_eq!(result, expected, "at {now}");
        }
    }

    #[test]
    fn the_public_function_uses_the_current_time() {
        assert_eq!(verify_webhook(SECRET, BODY, &headers(), None), INVALID);
        assert_eq!(
            verify_webhook(SECRET, BODY, &headers(), Some(Duration::MAX)),
            VALID
        );
    }
}
