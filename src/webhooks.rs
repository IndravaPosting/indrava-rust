use crate::{Error, Result, WebhookEvent};
use base64::{engine::general_purpose::STANDARD, Engine};
use hmac::{Hmac, KeyInit, Mac};
use reqwest::header::HeaderMap;
use sha2::Sha256;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Checks a delivery signed with Standard Webhooks (5 minutes of clock skew allowed) and parses it.
/// `body` must be the raw request body, not re-serialised JSON.
pub fn verify_webhook(body: &[u8], headers: &HeaderMap, secret: &str) -> Result<WebhookEvent> {
    verify_webhook_at(body, headers, secret, Duration::from_secs(300), SystemTime::now())
}

/// [`verify_webhook`] with your own tolerance and clock.
pub fn verify_webhook_at(body: &[u8], headers: &HeaderMap, secret: &str, tolerance: Duration, now: SystemTime) -> Result<WebhookEvent> {
    let bad = |m: &str| Error::Input(format!("webhook verification failed: {m}"));
    let get = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).filter(|v| !v.is_empty());
    let (Some(id), Some(ts), Some(given)) = (get("webhook-id"), get("webhook-timestamp"), get("webhook-signature")) else {
        return Err(bad("missing webhook headers"));
    };
    let sec: u64 = ts.parse().map_err(|_| bad("bad timestamp"))?;
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    if now.abs_diff(sec) > tolerance.as_secs() {
        return Err(bad("timestamp outside the tolerance"));
    }
    let key = STANDARD.decode(secret.trim_start_matches("whsec_")).map_err(|_| bad("bad secret"))?;
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).map_err(|_| bad("bad secret"))?;
    mac.update(format!("{id}.{ts}.").as_bytes());
    mac.update(body);
    // several are listed while a secret is rotated
    let ok = given.split(' ').filter_map(|p| p.strip_prefix("v1,")).filter_map(|s| STANDARD.decode(s).ok()).any(|sig| mac.clone().verify_slice(&sig).is_ok());
    if !ok {
        return Err(bad("no signature matches"));
    }
    serde_json::from_slice(body).map_err(Error::Json)
}
