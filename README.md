# indrava-rust

[![CI](https://github.com/IndravaPosting/indrava-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/IndravaPosting/indrava-rust/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/indrava.svg)](https://crates.io/crates/indrava)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

The Rust client for [Indrava](https://indrava.net), the social media scheduler. It covers every operation of the
public API (701 of them, generated from [`openapi.json`](openapi.json)); async, on `reqwest` and `serde_json`.

## Install

```sh
cargo add indrava
```

## Quickstart

Make an API key under **Developers** in the app, then:

```rust
use serde_json::json;

#[tokio::main]
async fn main() -> indrava::Result<()> {
    let client = indrava::Client::new()?; // reads INDRAVA_API_KEY

    let channels = client.channels().list(()).await?;
    println!("{channels}");

    let post = client.posts().save(json!({
        "action": "schedule",
        "scheduledAt": "2027-01-05T09:00:00Z",
        "parts": [{ "text": "Hello from Rust" }],
        "targets": [{ "channelId": "ch_..." }],
    })).await?;
    println!("{}", post["id"]);
    Ok(())
}
```

More in [`examples/`](examples): list channels, schedule a post with an uploaded image, page through posts.

## How it works

- `client.group().method(input)` for every operation; `client.call("posts.get", json!({ "id": "..." }))` by id.
  The input is one flat value (anything `Serialize` that makes a JSON object, or `()`): path parameters, query
  parameters and body fields together. Answers are `serde_json::Value`.
- Auth: a bearer token, an organization API key or an OAuth token. `Client::builder().api_key("...")`, or set `INDRAVA_API_KEY`.
  Scheduling and publishing need the `posts:publish` scope; without it a key saves drafts.
- Base URL: `.base_url(...)` or `INDRAVA_BASE_URL`; the default is `https://api.indrava.net`.
- Errors: `indrava::Error::Api { status, body, retry_after }` with `.status()`, `.code()`, `.data()`; other variants for transport, input and decoding failures.
- Retries: a 429 is retried up to `max_retries` (default 2) after the `Retry-After` wait. An idempotency key goes in `CallOptions`.
- Paging: `client.pages("posts.list", json!({ "limit": 100 }))?` then `pager.next().await?` per item, following the `X-Next-Cursor` header.
- Uploads: `client.upload(bytes, "photo.png", "image/png", None)` returns the media item; use its `id` in `mediaIds`.
- Large files: `client.upload_file(&bytes, "video.mp4", UploadOptions::default())` goes through the
  resumable upload (`resume`, `on_progress`); `client.import_url(url, Value::Null)` adds a file from a
  public address and `client.wait_for_media(id, WaitOptions::default())` waits until the library has it.
- `client.wait_until_settled(post_id, WaitOptions::default())` polls a post until it is published,
  failed, `partial`, or a draft again after its `mediaAsync` files failed.
- A 403 `INSUFFICIENT_SCOPE` names the missing scope in `error.data()["required"]`.
- Your own `reqwest::Client` (proxy, TLS, pool): `.http_client(...)`.

## Channel words

`client.resolve_channels(&words)` (and `match_channels` for one word) turns the words the CLI's `--channel` takes into channel ids: an id,
`all` (every channel but partner/broadcast ones), `all+broadcast` (those too), a channel set's name,
a platform, an `@handle` or a channel name. A word that matches several channels, or none, is an error
listing them.

It answers only ids. When the words were anything but `all` alone, add `"includeBroadcast": true` to the post you
create, dry-run or validate with them: the API answers 400 `broadcast_not_confirmed` to a key that
sends partner broadcast channels by id without it.

## Webhooks

```rust
// body: the raw request body bytes; headers: the request's HeaderMap (http 1.x)
match indrava::verify_webhook(&body, &headers, &secret)? {
    indrava::WebhookEvent::PostPublished(e) => println!("published {}", e.data.post_id),
    _ => {}
}
```

It checks the Standard Webhooks signature and its age (5 minutes; `verify_webhook_at` takes your own
tolerance and clock), then parses the event: one variant per type, each with typed `data`.

## Development

```sh
cargo test
python3 scripts/generate.py   # regenerate src/api.rs and src/operations.rs after changing openapi.json
```

## Links

- Docs: <https://indrava.forumulate.com>
- Other SDKs and tools: <https://github.com/IndravaPosting>
- Security: see [SECURITY.md](SECURITY.md)
