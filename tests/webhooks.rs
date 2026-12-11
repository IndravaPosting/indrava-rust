use indrava::{verify_webhook_at, WebhookEvent};
use reqwest::header::HeaderMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECRET: &str = "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw";
const SIG: &str = "v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=";
const BODY: &[u8] = br#"{"test": 2432232314}"#;

fn headers(sig: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert("webhook-id", "msg_p5jXN8AQM9LWM0D4loKWxJek".parse().unwrap());
    h.insert("webhook-timestamp", "1614265330".parse().unwrap());
    h.insert("webhook-signature", sig.parse().unwrap());
    h
}

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

const T: Duration = Duration::from_secs(300);

#[test]
fn signature_vector() {
    // the vector's body is no event, so a valid signature ends in a JSON error, never a signature error
    let ok = |r: indrava::Result<WebhookEvent>| matches!(r, Err(indrava::Error::Json(_)));
    assert!(ok(verify_webhook_at(BODY, &headers(SIG), SECRET, T, at(1614265330))));
    assert!(ok(verify_webhook_at(BODY, &headers(&format!("v1,AAAA {SIG}")), SECRET, T, at(1614265330))));
    assert!(matches!(verify_webhook_at(br#"{"test": 2432232315}"#, &headers(SIG), SECRET, T, at(1614265330)), Err(indrava::Error::Input(_))));
    assert!(matches!(verify_webhook_at(BODY, &headers(SIG), SECRET, T, at(1614265631)), Err(indrava::Error::Input(_))));
    let mut h = headers(SIG);
    h.remove("webhook-signature");
    assert!(matches!(verify_webhook_at(BODY, &h, SECRET, T, at(1614265330)), Err(indrava::Error::Input(_))));
}

#[test]
fn typed_events() {
    let e: WebhookEvent = serde_json::from_str(r#"{"id":"evt_1","type":"target.failed","timestamp":"2026-12-11T00:00:00Z","organization_id":"org_1","data":{"postId":"p","targetId":"t","channelId":"c","error":"no","retriable":false}}"#).unwrap();
    let WebhookEvent::TargetFailed(e) = e else { panic!("{e:?}") };
    assert_eq!((e.organization_id.as_str(), e.data.post_id.as_str(), e.data.retriable, e.data.error_code), ("org_1", "p", Some(false), None));
    let u: WebhookEvent = serde_json::from_str(r#"{"id":"evt_2","type":"brand.new","timestamp":"","organization_id":"o","data":{}}"#).unwrap();
    assert_eq!(u, WebhookEvent::Unknown);
}
