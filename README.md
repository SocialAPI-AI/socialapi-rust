# SocialAPI Rust SDK

Official Rust client for the [SocialAPI](https://social-api.ai) REST API. It needs Rust 1.85 or later and a [Tokio](https://tokio.rs) runtime.

The crate is not published on crates.io yet. Until it is, install it from this repository:

```bash
cargo add socialapi --git https://github.com/SocialAPI-AI/socialapi-rust
```

```rust,no_run
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = socialapi::client("sapi_key_...")?;
    let brands = client.list_brands().await?;
    for brand in brands.data {
        println!("{}", brand.name);
    }
    Ok(())
}
```

Every endpoint is a method of the client, with a typed request and response. Many methods also have a `_builder` form, such as `connect_account_builder`, where you set only the parameters you need. The API reference is at [docs.social-api.ai](https://docs.social-api.ai).

An enum value that this version does not know decodes as `Custom`, with its text.

## Errors

```rust,no_run
use socialapi::{ApiOpError, HttpClient};

async fn print_post(client: &HttpClient, id: &str) {
    match client.get_post(id).await {
        Ok(post) => println!("{}", post.status),
        Err(ApiOpError::Api(error)) => eprintln!("HTTP {}: {}", error.status, error.body),
        Err(ApiOpError::Transport(error)) => eprintln!("no usable response: {error}"),
    }
}
```

`error.typed` holds the decoded error body, with its code and message.

## Settings

```rust,no_run
use std::time::Duration;

fn media_client() -> socialapi::reqwest::Result<socialapi::HttpClient> {
    let client = socialapi::client_with_timeout("sapi_key_...", Duration::from_secs(600))?;
    Ok(client
        .with_base_url("https://api.social-api.ai/v1")
        .with_max_response_body_bytes(64 * 1024 * 1024))
}
```

- A call fails after 60 seconds. Use `client_with_timeout` to set another limit.
- A response larger than 8 MiB fails with `HttpError::ResponseTooLarge`. Raise the limit with `with_max_response_body_bytes` before you download large media.
- The client sends each request once. If you retry a write yourself, the API can run it twice.
- For a proxy, TLS or other transport settings, build a `socialapi::reqwest::Client`, pass it to `HttpClient::with_client`, then call `with_api_key`. Set a timeout on it, because it has none by default.

## Verifying webhooks

```rust
use socialapi::{reqwest::header::HeaderMap, verify_webhook};

/// Returns the HTTP status to answer with.
fn receive(headers: &HeaderMap, raw_body: &[u8]) -> u16 {
    if verify_webhook("whsec_...", raw_body, headers, None).is_err() {
        return 401;
    }
    200
}
```

Pass the raw request body, before JSON parsing. `HeaderMap` comes from the `http` crate, so axum and hyper headers work as they are. With `None`, deliveries older than 5 minutes are rejected. Pass `Some(duration)` for another tolerance.

## How this package is built

`src/generated` is generated from the API's OpenAPI spec by [openapi-to-rust](https://crates.io/crates/openapi-to-rust). Do not edit it: every release regenerates it. The other files are hand-written. To regenerate, run `bash scripts/generate.sh`, which needs `jq` and `cargo`. Releases are fully automated by `.github/workflows/release.yml`, and versions follow semver from the spec diff.

### For maintainers

Publishing is off until the repository variable `PUBLISH` is `true`. crates.io accepts trusted publishing only for a crate that already exists, so publish the first version by hand:

1. In this README, replace the sentence that says the crate is not published, and the git install command below it, with `cargo add socialapi`. crates.io shows this file as the page of the crate, and a published version cannot be changed. Commit the edit and push it to `main`.
2. On that commit, run `cargo publish --locked` with a crates.io API token.
3. Tag the same commit and push the tag: `git tag -a v0.1.0 -m v0.1.0`, then `git push origin v0.1.0`. The workflow works out the next version from the last tag.
4. On crates.io, open the crate's settings and add a trusted publisher: repository `SocialAPI-AI/socialapi-rust`, workflow `release.yml`.
5. Set the repository variable `PUBLISH` to `true`, and revoke the token.
