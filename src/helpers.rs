use crate::client::{Body, CallOptions, Client};
use crate::error::{Error, Result};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Settings of [`Client::upload_file`].
#[derive(Default)]
pub struct UploadOptions<'a> {
    pub client_id: Option<String>,
    /// The upload id of an upload started earlier (`on_progress` reports it).
    pub resume: Option<String>,
    /// Called after every piece with (upload id, bytes sent, size).
    pub on_progress: Option<Box<dyn FnMut(&str, u64, u64) + Send + 'a>>,
}

/// `timeout` defaults to 10 minutes; the pause starts at `interval` (2 s) and grows to 30 s.
#[derive(Default, Clone, Copy)]
pub struct WaitOptions {
    pub timeout: Option<Duration>,
    pub interval: Option<Duration>,
}

fn offset_of(v: &Value) -> Option<u64> {
    v.get("offset").and_then(Value::as_u64)
}

impl Client {
    async fn uploads(&self, method: &str, path: &str, body: Body) -> Result<Value> {
        // the resumable upload lives outside /api/v1, beside /media/upload
        let url = format!("{}/media/uploads{}", self.0.base_url, path);
        Ok(self.send(method, &url, &CallOptions::default(), || body.clone()).await?.0)
    }

    /// Adds a file of any size through the resumable upload, piece by piece (straight to the
    /// storage where the server offers it), going on from where it stopped after a dropped connection.
    pub async fn upload_file(&self, content: &[u8], name: &str, mut options: UploadOptions<'_>) -> Result<Value> {
        let size = content.len() as u64;
        let (id, mut offset, chunk, direct) = match options.resume.clone() {
            Some(id) => {
                let offset = offset_of(&self.uploads("GET", &format!("/{id}"), Body::None).await?).unwrap_or(0);
                // a piece is 16 MB on every server so far; `direct` is found out by asking for a part address
                let direct = self.uploads("GET", &format!("/{id}/part?offset={offset}"), Body::None).await.is_ok();
                (id, offset, 16 << 20, direct)
            }
            None => {
                let mut input = json!({ "name": name, "size": size });
                if let Some(c) = &options.client_id {
                    input["clientId"] = c.clone().into();
                }
                let made = self.uploads("POST", "", Body::Json(input.to_string().into_bytes())).await?;
                let id = made.get("id").and_then(Value::as_str).ok_or_else(|| Error::Input("The upload answered no id".into()))?;
                (id.to_string(), 0, made.get("chunkBytes").and_then(Value::as_u64).unwrap_or(16 << 20), made.get("direct") == Some(&Value::Bool(true)))
            }
        };
        let mut failures = 0;
        while offset < size {
            let piece = &content[offset as usize..(offset + chunk).min(size) as usize];
            match self.send_piece(&id, offset, piece, direct).await {
                Ok(next) => {
                    offset = next;
                    failures = 0;
                }
                Err(e) if matches!(e.status(), Some(s) if s < 500 && s != 429) => return Err(e),
                Err(e) => {
                    failures += 1;
                    if failures > 5 {
                        return Err(e);
                    }
                    tokio::time::sleep(Duration::from_secs(1 << failures)).await;
                    // where the server is now: a piece that arrived before the line dropped is not sent again
                    offset = offset_of(&self.uploads("GET", &format!("/{id}"), Body::None).await?).unwrap_or(offset);
                }
            }
            if let Some(f) = options.on_progress.as_mut() {
                f(&id, offset, size);
            }
        }
        self.uploads("POST", &format!("/{id}/complete"), Body::None).await
    }

    async fn send_piece(&self, id: &str, offset: u64, piece: &[u8], direct: bool) -> Result<u64> {
        if direct {
            let part = self.uploads("GET", &format!("/{id}/part?offset={offset}"), Body::None).await?;
            let url = part.get("url").and_then(Value::as_str).ok_or_else(|| Error::Input("No part address".into()))?;
            // a presigned address: our bearer must not go to the store
            let status = self.0.http.put(url).body(piece.to_vec()).send().await?.status().as_u16();
            if !(200..300).contains(&status) {
                return Err(Error::Api { status, body: Some(json!({ "message": "The storage refused a piece" })), retry_after: None });
            }
            return Ok(offset + piece.len() as u64);
        }
        let url = format!("{}/media/uploads/{id}", self.0.base_url);
        let mut options = CallOptions::default();
        options.headers.insert("Upload-Offset".into(), offset.to_string());
        let raw = || Body::Raw(piece.to_vec(), "application/offset+octet-stream".into());
        match self.send("PATCH", &url, &options, raw).await {
            Ok((v, _)) => Ok(offset_of(&v).unwrap_or(offset)),
            // 409: the server has more or less than we thought; it says how much
            Err(Error::Api { status: 409, body: Some(b), .. }) if offset_of(&b).is_some() => Ok(offset_of(&b).unwrap()),
            Err(e) => Err(e),
        }
    }

    /// Adds a file from a public address (`POST /media/import`); `extra` may be `Value::Null`.
    pub async fn import_url(&self, url: &str, extra: Value) -> Result<Value> {
        let mut input = match extra {
            Value::Object(m) => m,
            _ => Default::default(),
        };
        input.insert("url".into(), url.into());
        self.call("media.importUrl", input).await
    }

    /// Calls `poll` with a growing pause until it answers something, or the timeout passes.
    async fn wait_for<F, Fut>(&self, what: String, o: WaitOptions, poll: F) -> Result<Value>
    where
        F: Fn() -> Fut,
        Fut: std::future::Future<Output = Result<Option<Value>>>,
    {
        let until = Instant::now() + o.timeout.unwrap_or(Duration::from_secs(600));
        let mut wait = o.interval.unwrap_or(Duration::from_secs(2));
        loop {
            if let Some(found) = poll().await? {
                return Ok(found);
            }
            if Instant::now() + wait > until {
                return Err(Error::Input(format!("Timed out waiting for {what}")));
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 3 / 2).min(Duration::from_secs(30));
        }
    }

    /// The file once the library has it: waits while `GET /media/{id}` answers 404.
    pub async fn wait_for_media(&self, id: &str, o: WaitOptions) -> Result<Value> {
        self.wait_for(format!("media {id}"), o, || async move {
            match self.call("media.get", json!({ "id": id })).await {
                Err(e) if e.status() == Some(404) => Ok(None),
                other => other.map(Some),
            }
        })
        .await
    }

    /// The post once every channel is done: published, failed, partly published, or a draft again
    /// after its `mediaAsync` files failed. The targets carry `remoteUrl`, `error` and `errorCode`.
    pub async fn wait_until_settled(&self, post_id: &str, o: WaitOptions) -> Result<Value> {
        self.wait_for(format!("post {post_id}"), o, || async move {
            let p = self.call("posts.get", json!({ "id": post_id })).await?;
            let status = p.get("status").and_then(Value::as_str).unwrap_or_default();
            // a draft with a problem: its `mediaAsync` files could not be fetched
            let settled = ["published", "failed", "partial"].contains(&status)
                || (status == "draft" && p.get("draftProblem").is_some_and(|d| !d.is_null()));
            Ok(settled.then_some(p))
        })
        .await
    }

    /// Channel ids for words as [`match_channels`] takes them, without duplicates.
    /// Only ids come back: when the words were anything but `all` alone, add
    /// `"includeBroadcast": true` to the post, or the API answers 400 `broadcast_not_confirmed`
    /// for a partner channel.
    pub async fn resolve_channels(&self, words: &[&str]) -> Result<Vec<String>> {
        let channels = self.call("channels.list", json!({ "status": "active" })).await?;
        let sets = self.call("channelSets.list", json!({})).await.unwrap_or_else(|_| json!([]));
        let mut out: Vec<String> = Vec::new();
        for w in words {
            for id in match_channels(w, &channels, &sets)? {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        Ok(out)
    }
}

fn same(a: Option<&Value>, b: &str) -> bool {
    let strip = |s: &str| s.strip_prefix('@').unwrap_or(s).to_lowercase();
    a.and_then(Value::as_str).is_some_and(|a| !a.is_empty() && strip(a) == strip(b))
}

fn text<'v>(c: &'v Value, key: &str) -> &'v str {
    c.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Channel ids for one word as the CLI's `--channel` takes it: an id, `all` (every channel but
/// partner/broadcast ones), `all+broadcast` (those too), a channel set's name
/// (all its channels), or one channel by platform (`instagram`), `@handle` or name. `channels` and
/// `sets` are the answers of `channels.list` and `channelSets.list`. A word that matches several
/// channels (or none) is an [`Error::Input`] listing them.
pub fn match_channels(word: &str, channels: &Value, sets: &Value) -> Result<Vec<String>> {
    let empty = Vec::new();
    let all = channels.as_array().unwrap_or(&empty);
    // a broadcast channel fans out to partners: only `all+broadcast` or its own name sends there
    if word == "all" {
        return Ok(all
            .iter()
            .filter(|c| c.get("broadcast").and_then(Value::as_bool) != Some(true))
            .map(|c| text(c, "id").to_string())
            .collect());
    }
    if word == "all+broadcast" {
        return Ok(all.iter().map(|c| text(c, "id").to_string()).collect());
    }
    if all.iter().any(|c| text(c, "id") == word) {
        return Ok(vec![word.to_string()]);
    }
    if let Some(set) = sets.as_array().unwrap_or(&empty).iter().find(|x| same(x.get("name"), word)) {
        return Ok(set["channelIds"].as_array().unwrap_or(&empty).iter().filter_map(|i| i.as_str().map(String::from)).collect());
    }
    let pick = |ok: &dyn Fn(&Value) -> bool| all.iter().filter(|c| ok(c)).collect::<Vec<_>>();
    let found = if word.starts_with('@') {
        pick(&|c| same(c.get("handle"), word))
    } else {
        let by_provider = pick(&|c| text(c, "provider") == word);
        if by_provider.is_empty() { pick(&|c| same(c.get("name"), word) || same(c.get("handle"), word)) } else { by_provider }
    };
    match found.len() {
        1 => Ok(vec![text(found[0], "id").to_string()]),
        0 => Err(Error::Input(format!("No channel matches \"{word}\""))),
        n => Err(Error::Input(format!(
            "\"{word}\" matches {n} channels: {}",
            found.iter().map(|c| format!("{} ({} {})", text(c, "id"), text(c, "provider"), text(c, "name"))).collect::<Vec<_>>().join(", ")
        ))),
    }
}
