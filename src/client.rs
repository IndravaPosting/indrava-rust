use crate::error::{Error, Result};
use crate::operations::TABLE;
use reqwest::multipart::{Form, Part};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Extra settings of one call.
#[derive(Default, Clone, Debug)]
pub struct CallOptions {
    /// Extra headers.
    pub headers: BTreeMap<String, String>,
    /// Sent as `Idempotency-Key`: the same key answers the first post instead of making a second.
    pub idempotency_key: Option<String>,
}

pub(crate) struct Inner {
    pub(crate) api_key: String,
    pub(crate) base_url: String,
    pub(crate) max_retries: u32,
    pub(crate) http: reqwest::Client,
}

/// The API client; cheap to clone. `Client::new()` reads `INDRAVA_API_KEY`.
#[derive(Clone)]
pub struct Client(pub(crate) Arc<Inner>);

/// Builds a [`Client`].
#[derive(Default)]
pub struct ClientBuilder {
    api_key: Option<String>,
    base_url: Option<String>,
    max_retries: Option<u32>,
    timeout: Option<Duration>,
    http: Option<reqwest::Client>,
}

impl ClientBuilder {
    /// An API key or OAuth access token. Default: the `INDRAVA_API_KEY` environment variable.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// The API origin without `/api/v1`. Default: `INDRAVA_BASE_URL`, else `https://api.indrava.net`.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    /// How often a 429 is retried after its `Retry-After`. Default 2.
    pub fn max_retries(mut self, n: u32) -> Self {
        self.max_retries = Some(n);
        self
    }

    /// Per-request timeout. Default 30 seconds. Ignored when you pass your own `reqwest::Client`.
    pub fn timeout(mut self, t: Duration) -> Self {
        self.timeout = Some(t);
        self
    }

    /// Your own `reqwest::Client` (proxy, TLS, pool).
    pub fn http_client(mut self, c: reqwest::Client) -> Self {
        self.http = Some(c);
        self
    }

    pub fn build(self) -> Result<Client> {
        let api_key = self
            .api_key
            .or_else(|| std::env::var("INDRAVA_API_KEY").ok())
            .filter(|k| !k.is_empty())
            .ok_or_else(|| Error::Input("No API key: pass one or set INDRAVA_API_KEY".into()))?;
        let base = self
            .base_url
            .or_else(|| std::env::var("INDRAVA_BASE_URL").ok())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| "https://api.indrava.net".into());
        let http = match self.http {
            Some(c) => c,
            None => reqwest::Client::builder().timeout(self.timeout.unwrap_or(Duration::from_secs(30))).build()?,
        };
        Ok(Client(Arc::new(Inner {
            api_key,
            base_url: base.trim_end_matches('/').to_string(),
            max_retries: self.max_retries.unwrap_or(2),
            http,
        })))
    }
}

/// Percent-encodes everything but the RFC 3986 unreserved characters.
pub(crate) fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// `a[]=1&b[c]=2`: the bracket form the API reads arrays and objects from.
fn query(pairs: &mut Vec<String>, name: &str, value: &Value) {
    match value {
        Value::Null => {}
        Value::Array(items) => items.iter().for_each(|i| query(pairs, &format!("{name}[]"), i)),
        Value::Object(map) => map.iter().for_each(|(k, i)| query(pairs, &format!("{name}[{k}]"), i)),
        other => pairs.push(format!("{}={}", encode(name), encode(&scalar(other).unwrap_or_default()))),
    }
}

/// The HTTP request of an operation: method, path under `/api/v1` with its query string, JSON body.
pub(crate) fn build_request(operation: &str, input: Value) -> Result<(&'static str, String, Option<Value>)> {
    let idx = TABLE
        .binary_search_by_key(&operation, |row| row.0)
        .map_err(|_| Error::Input(format!("Unknown operation: {operation}")))?;
    let (_, method, template, query_names) = TABLE[idx];
    let mut rest: Map<String, Value> = match input {
        Value::Null => Map::new(),
        Value::Object(m) => m,
        _ => return Err(Error::Input("The input must serialize to a JSON object".into())),
    };
    let mut path = String::new();
    let mut tail = template;
    while let Some(open) = tail.find('{') {
        let close = tail[open..].find('}').map(|c| c + open).expect("balanced braces in the operation table");
        let name = &tail[open + 1..close];
        let value = rest.remove(name).as_ref().and_then(scalar).filter(|s| !s.is_empty());
        let value = value.ok_or_else(|| Error::Input(format!("{operation} needs {name}")))?;
        path.push_str(&tail[..open]);
        path.push_str(&encode(&value));
        tail = &tail[close + 1..];
    }
    path.push_str(tail);
    let mut pairs = Vec::new();
    let mut body = Map::new();
    for (name, value) in rest {
        if query_names.contains(&name.as_str()) {
            query(&mut pairs, &name, &value);
        } else if !value.is_null() {
            body.insert(name, value);
        }
    }
    if !pairs.is_empty() {
        path.push('?');
        path.push_str(&pairs.join("&"));
    }
    let body = (method != "GET" && !body.is_empty()).then(|| Value::Object(body));
    Ok((method, path, body))
}

impl Client {
    /// A client configured from the environment (`INDRAVA_API_KEY`, `INDRAVA_BASE_URL`).
    pub fn new() -> Result<Client> {
        Self::builder().build()
    }

    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Calls an operation by its id (`"posts.get"`) and returns the decoded JSON (`null` for an empty answer).
    pub async fn call(&self, operation: &str, input: impl Serialize) -> Result<Value> {
        self.call_with(operation, input, &CallOptions::default()).await
    }

    /// Like [`Client::call`], with extra headers or an idempotency key.
    pub async fn call_with(&self, operation: &str, input: impl Serialize, options: &CallOptions) -> Result<Value> {
        let input = serde_json::to_value(input).map_err(Error::Json)?;
        let (method, path, body) = build_request(operation, input)?;
        let url = format!("{}/api/v1{}", self.0.base_url, path);
        Ok(self
            .send(method, &url, options, || match &body {
                Some(b) => Body::Json(b.to_string().into_bytes()),
                None => Body::None,
            })
            .await?
            .0)
    }

    /// Every item of a list that pages with `cursor` (`posts.list`, `media.list`), page after page.
    pub fn pages(&self, operation: &str, input: impl Serialize) -> Result<Pager> {
        let mut input = match serde_json::to_value(input).map_err(Error::Json)? {
            Value::Null => Map::new(),
            Value::Object(m) => m,
            _ => return Err(Error::Input("The input must serialize to a JSON object".into())),
        };
        let limit = input.get("limit").and_then(Value::as_u64).unwrap_or(100);
        input.insert("limit".into(), limit.into());
        Ok(Pager { client: self.clone(), operation: operation.into(), input, limit: limit as usize, buffer: Vec::new().into_iter(), done: false })
    }

    /// Adds a file to the media library; the answer's `id` goes into a post part's `mediaIds`.
    pub async fn upload(&self, content: Vec<u8>, name: &str, content_type: &str, client_id: Option<&str>) -> Result<Value> {
        let safe = name.replace(['"', '\r', '\n'], "_");
        // outside /api/v1: the one route that takes a file instead of JSON
        let query = client_id.map(|c| format!("?clientId={}", encode(c))).unwrap_or_default();
        let url = format!("{}/media/upload{}", self.0.base_url, query);
        let ct = content_type.to_string();
        Ok(self.send("POST", &url, &CallOptions::default(), || Body::File(content.clone(), safe.clone(), ct.clone())).await?.0)
    }

    /// `make` yields the body; it runs once per attempt. Answers the JSON and the `X-Next-Cursor` header.
    pub(crate) async fn send(&self, method: &str, url: &str, options: &CallOptions, make: impl Fn() -> Body) -> Result<(Value, Option<String>)> {
        let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| Error::Input(e.to_string()))?;
        let mut attempt = 0;
        loop {
            let mut req = self
                .0
                .http
                .request(method.clone(), url)
                .bearer_auth(&self.0.api_key)
                .header("Accept", "application/json")
                .header("User-Agent", format!("indrava-rust/{VERSION}"));
            for (k, v) in &options.headers {
                req = req.header(k, v);
            }
            if let Some(key) = &options.idempotency_key {
                req = req.header("Idempotency-Key", key);
            }
            match make() {
                Body::Json(json) => req = req.header("Content-Type", "application/json").body(json),
                Body::Raw(bytes, ct) => req = req.header("Content-Type", ct).body(bytes),
                Body::File(bytes, name, ct) => {
                    let part = Part::bytes(bytes).file_name(name).mime_str(&ct).map_err(Error::Http)?;
                    req = req.multipart(Form::new().part("file", part));
                }
                Body::None => {}
            }
            let res = req.send().await?;
            let status = res.status().as_u16();
            let retry_after = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(Duration::from_secs_f64);
            let next = res.headers().get("x-next-cursor").and_then(|v| v.to_str().ok()).map(String::from);
            let text = res.text().await?;
            let decoded = if text.is_empty() {
                None
            } else {
                Some(serde_json::from_str::<Value>(&text).unwrap_or_else(|_| serde_json::json!({ "message": text.chars().take(500).collect::<String>() })))
            };
            if (200..300).contains(&status) {
                return Ok((decoded.unwrap_or(Value::Null), next));
            }
            if status == 429 && attempt < self.0.max_retries {
                attempt += 1;
                tokio::time::sleep(retry_after.unwrap_or(Duration::from_secs(1)).min(Duration::from_secs(60))).await;
                continue;
            }
            return Err(Error::Api { status, body: decoded, retry_after: if status == 429 { retry_after } else { None } });
        }
    }
}

/// A request body.
#[derive(Clone)]
pub(crate) enum Body {
    None,
    Json(Vec<u8>),
    Raw(Vec<u8>, String),
    File(Vec<u8>, String, String),
}

/// Walks a paged list item by item: `while let Some(item) = pager.next().await? { .. }`.
pub struct Pager {
    client: Client,
    operation: String,
    input: Map<String, Value>,
    limit: usize,
    buffer: std::vec::IntoIter<Value>,
    done: bool,
}

impl Pager {
    /// The next item, or `None` after the last one.
    pub async fn next(&mut self) -> Result<Option<Value>> {
        loop {
            if let Some(item) = self.buffer.next() {
                return Ok(Some(item));
            }
            if self.done {
                return Ok(None);
            }
            let (method, path, body) = build_request(&self.operation, Value::Object(self.input.clone()))?;
            let url = format!("{}/api/v1{}", self.client.0.base_url, path);
            let (page, next) = self
                .client
                .send(method, &url, &CallOptions::default(), || body.as_ref().map_or(Body::None, |b| Body::Json(b.to_string().into_bytes())))
                .await?;
            let page = match page {
                Value::Array(items) => items,
                _ => Vec::new(),
            };
            // the server says where the next page starts; an older one only fills the page
            if let Some(cursor) = next {
                self.input.insert("cursor".into(), cursor.into());
            } else {
                self.done = page.len() < self.limit;
                if let Some(id) = page.last().and_then(|p| p.get("id")) {
                    self.input.insert("cursor".into(), id.clone());
                }
            }
            self.buffer = page.into_iter();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_requests() {
        let (m, p, b) = build_request("posts.get", json!({ "id": "a/b" })).unwrap();
        assert_eq!((m, p.as_str(), b), ("GET", "/posts/a%2Fb", None));
        let (_, p, _) = build_request("posts.list", json!({ "status": ["draft", "failed"], "limit": 5 })).unwrap();
        assert!(p.contains("status%5B%5D=draft") && p.contains("limit=5"), "{p}");
        let (_, _, b) = build_request("posts.save", json!({ "action": "draft", "parts": [], "targets": [] })).unwrap();
        assert_eq!(b.unwrap()["action"], "draft");
        assert!(build_request("posts.get", json!({})).is_err());
        assert!(build_request("nope.nope", Value::Null).is_err());
    }

    #[test]
    fn table_is_sorted_for_binary_search() {
        assert!(TABLE.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(TABLE.len() > 200);
    }
}
