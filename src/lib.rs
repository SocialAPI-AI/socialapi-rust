#![doc = include_str!("../README.md")]

#[allow(clippy::all)]
#[rustfmt::skip]
mod generated;
mod webhook;

pub use generated::{client::*, types::*};
/// The HTTP library under the client, for [`HttpClient::with_client`] and [`reqwest::header::HeaderMap`].
pub use reqwest;
pub use webhook::{DEFAULT_WEBHOOK_TOLERANCE, InvalidWebhookSignature, verify_webhook};

/// How long a call made with [`client`] may take, from connecting to the last byte of the response.
pub const DEFAULT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Returns a client that sends this API key, gives up after [`DEFAULT_TIMEOUT`] and never retries.
pub fn client(api_key: impl Into<String>) -> reqwest::Result<HttpClient> {
    client_with_timeout(api_key, DEFAULT_TIMEOUT)
}

/// Like [`client`], with another timeout, for example for the upload of a large file.
pub fn client_with_timeout(
    api_key: impl Into<String>,
    timeout: std::time::Duration,
) -> reqwest::Result<HttpClient> {
    let http = reqwest::Client::builder()
        .timeout(timeout)
        .retry(reqwest::retry::never())
        .build()?;
    Ok(HttpClient::with_client(http).with_api_key(api_key))
}
