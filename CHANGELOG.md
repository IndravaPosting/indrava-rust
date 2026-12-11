# Changelog

## 0.2.0

- Every operation of the live API: 686 (was 270).
- `upload_file` (resumable upload of any size, `resume`, `on_progress`), `import_url`,
  `wait_for_media`, `wait_until_settled`.
- `pages` follows the `X-Next-Cursor` header the server sends.
- `INSUFFICIENT_SCOPE` (403) names the missing scope in `Error::data()["required"]`.
- Breaking: `limits.channel` answers `{limits, credits}` instead of a bare array.
- Post statuses now include `partial` and `media_pending`; short links are opt-in
  (`standard.links.shorten`, a target's `settings.links.shorten`, or `links.updateSettings`).

## 0.1.0

- Initial release: a client for every operation in the Indrava public API, generated from `openapi.json`.
- Bearer API keys (`INDRAVA_API_KEY`), overridable base URL, retries on 429 that honour `Retry-After`.
- Cursor paging helper and media upload helper.
