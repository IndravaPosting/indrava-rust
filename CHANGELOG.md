# Changelog

## 0.2.6 (2026-12-11)

- `includeBroadcast` on `POST /posts`, its dry run and `POST /posts/validate`: required (400 `broadcast_not_confirmed`) when a key or token sends partner broadcast channels by id.
- Channel words: the docs and README say when to add `includeBroadcast: true` (any words but `all` alone), as the CLI does; the doc comments describe `all` and `all+broadcast`.

## 0.2.5 (2026-12-11)

- `broadcast` on channels: a partner/broadcast channel (Discord partner broadcasts).
- Channel words: `all` now leaves out broadcast channels; `all+broadcast` includes them (a broadcast
  channel is also reached by its own name or id).
- `unknown_field` validation errors for a field the API does not know.
- Connect links: invite status `connected` and `usedAt`; the connect answer `use_oauth_start`.

## 0.2.4 (2026-12-11)

- Channel post templates: `GET /channels/templates` (every channel's template, with `source`:
  `channel` or `default`), `PATCH /channels/{channelId}/template` (change part of one),
  `PUT /channels/templates` (set many channels at once); `GET` of one template now always answers,
  with `source`.
- Copy-only posts: `parts` is optional on create, dry run and validate (the post's `copy` fills it);
  `copy` on `PATCH /posts/{id}`; `campaign` and `ignore` on posts; dry run and validate answer per
  channel in `channels[]`.
- Link presets: `GET /links/presets`, `POST /links/presets/{name}/apply` (`link-in-first-comment`).
- UTM: `GET /links/utm/resolve` (the tags one channel's links would get, and where each came from),
  `PUT /links/channels/utm` (many channels at once); `shortenOnX` in link settings.
- 701 operations (was 694).

## 0.2.3 (2026-12-11)

- Channel post templates: `GET`/`PUT`/`DELETE /channels/{channelId}/template`.
- `copy` on posts (create, dry run, validate, get, list): stored copy variants.
- `standard.firstCommentPin` (pin the first comment, reported `not_supported` per platform) and
  `shortenToFit`; target setting `inboxCaption` (TikTok inbox uploads).
- Link domains: `POST /links/domains/{host}/dns/cloudflare` sets the DNS records, `GET /dns/domain-connect` links to a Domain Connect flow;
  the setup snippets changed (visitor IP and country forwarded).
- 694 operations (was 689).
- `match_channels(word, &channels, &sets)` and `client.resolve_channels(&words)`: channel ids for the words the CLI's
  `--channel` takes (an id, `all`, a channel set's name, a platform, `@handle` or name); a word
  that matches several channels, or none, is an error listing them.

## 0.2.2 (2026-12-11)

- Typed webhook events: `WebhookEvent`, tagged by `type`, with one `<Type>Data` struct per event.
- `verify_webhook` / `verify_webhook_at`: check a Standard Webhooks signature and parse the event.
- Minimum Rust is now 1.88 (the `sha2` crate's).

## 0.2.1

- `GET /links/domains/{host}/setup`: the setup snippets for a short-link domain (proxy or redirect).
- Link domains take and answer `pathPrefix` and `mode` (short links on a path of your own domain).
- `firstCommentDelayMinutes`: post the first comment a set number of minutes after the post.
- Preview parts carry `kind` (post, comment or reply).
- Channels answer `expiresAt` and `statusReason`; the API sends a `channel.expiring` webhook
  before a channel's access runs out.
- `GET /channels/{channelId}/options/{field}`: live options for a provider field.
- 689 operations (was 686).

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
