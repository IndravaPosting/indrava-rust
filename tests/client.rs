use indrava::{CallOptions, Client, Error};
use mockito::{Matcher, Server};
use serde_json::json;
use std::time::{Duration, Instant};

fn client(server: &Server) -> Client {
    Client::builder().api_key("secret").base_url(format!("{}/", server.url())).build().unwrap()
}

#[tokio::test]
async fn sends_bearer_and_json() {
    let mut server = Server::new_async().await;
    let m = server
        .mock("POST", "/api/v1/posts")
        .match_header("authorization", "Bearer secret")
        .match_header("idempotency-key", "k1")
        .match_header("content-type", "application/json")
        .match_body(Matcher::PartialJson(json!({ "action": "draft" })))
        .with_body(r#"{"id":"p1"}"#)
        .create_async()
        .await;
    let options = CallOptions { idempotency_key: Some("k1".into()), ..Default::default() };
    let out = client(&server)
        .call_with("posts.save", json!({ "action": "draft", "parts": [], "targets": [] }), &options)
        .await
        .unwrap();
    assert_eq!(out["id"], "p1");
    m.assert_async().await;
}

#[tokio::test]
async fn group_methods_and_query() {
    let mut server = Server::new_async().await;
    let m = server
        .mock("GET", "/api/v1/posts")
        .match_query(Matcher::AllOf(vec![
            Matcher::UrlEncoded("status[]".into(), "draft".into()),
            Matcher::UrlEncoded("limit".into(), "5".into()),
        ]))
        .with_body("[]")
        .create_async()
        .await;
    let out = client(&server).posts().list(json!({ "status": ["draft"], "limit": 5 })).await.unwrap();
    assert_eq!(out, json!([]));
    m.assert_async().await;
}

#[tokio::test]
async fn error_carries_status_and_body() {
    let mut server = Server::new_async().await;
    server
        .mock("GET", "/api/v1/posts/x")
        .with_status(402)
        .with_body(r#"{"code":"PLAN_LIMIT_REACHED","message":"Upgrade"}"#)
        .create_async()
        .await;
    let err = client(&server).posts().get(json!({ "id": "x" })).await.unwrap_err();
    assert_eq!(err.status(), Some(402));
    assert_eq!(err.code(), Some("PLAN_LIMIT_REACHED"));
    assert!(err.to_string().contains("Upgrade"));
}

#[tokio::test]
async fn retries_on_429_after_retry_after() {
    let mut server = Server::new_async().await;
    let first = server.mock("GET", "/api/v1/me").with_status(429).with_header("retry-after", "1").with_body("{}").expect(1).create_async().await;
    let second = server.mock("GET", "/api/v1/me").with_body(r#"{"ok":true}"#).expect(1).create_async().await;
    let started = Instant::now();
    let out = client(&server).info().me(()).await.unwrap();
    assert_eq!(out["ok"], true);
    assert!(started.elapsed() >= Duration::from_millis(900));
    first.assert_async().await;
    second.assert_async().await;
}

#[tokio::test]
async fn gives_up_after_max_retries() {
    let mut server = Server::new_async().await;
    let m = server.mock("GET", "/api/v1/me").with_status(429).with_header("retry-after", "0").with_body("{}").expect(2).create_async().await;
    let c = Client::builder().api_key("k").base_url(server.url()).max_retries(1).build().unwrap();
    let err = c.info().me(()).await.unwrap_err();
    assert_eq!(err.status(), Some(429));
    assert_eq!(err.retry_after(), Some(Duration::ZERO));
    m.assert_async().await;
}

#[tokio::test]
async fn pages_follow_the_cursor() {
    let mut server = Server::new_async().await;
    server
        .mock("GET", "/api/v1/posts")
        .match_query(Matcher::UrlEncoded("limit".into(), "2".into()))
        .with_body(r#"[{"id":"a"},{"id":"b"}]"#)
        .create_async()
        .await;
    server
        .mock("GET", "/api/v1/posts")
        .match_query(Matcher::UrlEncoded("cursor".into(), "b".into()))
        .with_body(r#"[{"id":"c"}]"#)
        .create_async()
        .await;
    let mut pager = client(&server).pages("posts.list", json!({ "limit": 2 })).unwrap();
    let mut ids = Vec::new();
    while let Some(item) = pager.next().await.unwrap() {
        ids.push(item["id"].as_str().unwrap().to_string());
    }
    assert_eq!(ids, ["a", "b", "c"]);
}

#[tokio::test]
async fn upload_is_multipart_outside_the_api_prefix() {
    let mut server = Server::new_async().await;
    let m = server
        .mock("POST", "/media/upload")
        .match_query(Matcher::UrlEncoded("clientId".into(), "c1".into()))
        .match_header("content-type", Matcher::Regex("^multipart/form-data; boundary=".into()))
        .match_body(Matcher::Regex(r#"filename="a_b.png""#.into()))
        .with_body(r#"{"id":"m1"}"#)
        .create_async()
        .await;
    let out = client(&server).upload(b"bytes".to_vec(), "a\"b.png", "image/png", Some("c1")).await.unwrap();
    assert_eq!(out["id"], "m1");
    m.assert_async().await;
}

#[tokio::test]
async fn empty_answer_is_null_and_bad_input_is_an_error() {
    let mut server = Server::new_async().await;
    server.mock("GET", "/api/v1/me").with_status(204).create_async().await;
    let c = client(&server);
    assert!(c.call("info.me", ()).await.unwrap().is_null());
    assert!(matches!(c.call("posts.get", json!({})).await, Err(Error::Input(_))));
}
