use indrava::{match_channels, Client, UploadOptions, WaitOptions};
use mockito::{Matcher, Server};
use serde_json::json;
use std::time::Duration;

fn client(server: &Server) -> Client {
    Client::builder().api_key("secret").base_url(server.url()).build().unwrap()
}

const FAST: WaitOptions = WaitOptions { timeout: None, interval: Some(Duration::from_millis(5)) };

#[tokio::test]
async fn pages_use_x_next_cursor() {
    let mut server = Server::new_async().await;
    server
        .mock("GET", "/api/v1/posts")
        .match_query(Matcher::Exact("limit=2".into()))
        .with_header("x-next-cursor", "k9")
        .with_body(r#"[{"id":"a"}]"#)
        .create_async()
        .await;
    server
        .mock("GET", "/api/v1/posts")
        .match_query(Matcher::UrlEncoded("cursor".into(), "k9".into()))
        .with_body(r#"[{"id":"b"}]"#)
        .create_async()
        .await;
    let mut pager = client(&server).pages("posts.list", json!({ "limit": 2 })).unwrap();
    let mut ids = Vec::new();
    while let Some(item) = pager.next().await.unwrap() {
        ids.push(item["id"].as_str().unwrap().to_string());
    }
    assert_eq!(ids, ["a", "b"]);
}

#[tokio::test]
async fn upload_file_sends_pieces_and_follows_a_409() {
    let mut server = Server::new_async().await;
    server.mock("POST", "/media/uploads").with_body(r#"{"id":"u1","chunkBytes":4,"direct":false}"#).create_async().await;
    // the server kept only 2 bytes of the first piece and says so
    server.mock("PATCH", "/media/uploads/u1").match_header("upload-offset", "0").with_status(409).with_body(r#"{"offset":2}"#).create_async().await;
    server.mock("PATCH", "/media/uploads/u1").match_header("upload-offset", "2").match_body("cdef").with_body(r#"{"offset":6}"#).create_async().await;
    server.mock("PATCH", "/media/uploads/u1").match_header("upload-offset", "6").match_body("ghij").with_body(r#"{"offset":10}"#).create_async().await;
    let done = server.mock("POST", "/media/uploads/u1/complete").with_body(r#"{"id":"m1"}"#).create_async().await;
    let mut sent = Vec::new();
    let out = client(&server)
        .upload_file(b"abcdefghij", "a.mp4", UploadOptions { on_progress: Some(Box::new(|_, s, _| sent.push(s))), ..Default::default() })
        .await
        .unwrap();
    assert_eq!(out["id"], "m1");
    assert_eq!(sent, [2, 6, 10]);
    done.assert_async().await;
}

#[tokio::test]
async fn wait_until_settled_polls_until_partial() {
    let mut server = Server::new_async().await;
    server.mock("GET", "/api/v1/posts/p1").with_body(r#"{"status":"publishing"}"#).expect(2).create_async().await;
    server.mock("GET", "/api/v1/posts/p1").with_body(r#"{"status":"partial"}"#).create_async().await;
    let p = client(&server).wait_until_settled("p1", FAST).await.unwrap();
    assert_eq!(p["status"], "partial");
}

#[tokio::test]
async fn wait_for_media_waits_out_404() {
    let mut server = Server::new_async().await;
    server.mock("GET", "/api/v1/media/m1").with_status(404).with_body(r#"{"code":"NOT_FOUND"}"#).expect(1).create_async().await;
    server.mock("GET", "/api/v1/media/m1").with_body(r#"{"id":"m1"}"#).create_async().await;
    assert_eq!(client(&server).wait_for_media("m1", FAST).await.unwrap()["id"], "m1");
}

#[tokio::test]
async fn import_url_posts_the_address() {
    let mut server = Server::new_async().await;
    let m = server
        .mock("POST", "/api/v1/media/import")
        .match_body(Matcher::PartialJson(json!({ "url": "https://x.test/a.png" })))
        .with_body(r#"{"id":"m1"}"#)
        .create_async()
        .await;
    client(&server).import_url("https://x.test/a.png", serde_json::Value::Null).await.unwrap();
    m.assert_async().await;
}

#[test]
fn match_channels_by_id_set_platform_handle_or_name() {
    let chs = json!([
        { "id": "c1", "name": "Crossly", "provider": "instagram", "handle": "crosslycommerce" },
        { "id": "c2", "name": "Crossly", "provider": "tiktok", "handle": null },
        { "id": "c3", "name": "Partners", "provider": "discord-broadcast", "broadcast": true }
    ]);
    let sets = json!([{ "name": "Launch", "channelIds": ["c2"] }]);
    assert_eq!(match_channels("@crosslycommerce", &chs, &sets).unwrap(), ["c1"]);
    assert_eq!(match_channels("tiktok", &chs, &sets).unwrap(), ["c2"]);
    assert_eq!(match_channels("launch", &chs, &sets).unwrap(), ["c2"]);
    assert_eq!(match_channels("all", &chs, &sets).unwrap(), ["c1", "c2"]);
    assert_eq!(match_channels("all+broadcast", &chs, &sets).unwrap(), ["c1", "c2", "c3"]);
    assert_eq!(match_channels("partners", &chs, &sets).unwrap(), ["c3"]);
    assert!(match_channels("crossly", &chs, &sets).unwrap_err().to_string().contains("matches 2"));
    assert!(match_channels("x", &chs, &sets).unwrap_err().to_string().contains("No channel"));
}

#[tokio::test]
async fn resolve_channels_reads_channels_and_sets() {
    let mut server = Server::new_async().await;
    server
        .mock("GET", "/api/v1/channels")
        .match_query(Matcher::UrlEncoded("status".into(), "active".into()))
        .with_body(r#"[{"id":"c1","name":"A","provider":"x","handle":"a"}]"#)
        .create_async()
        .await;
    server.mock("GET", "/api/v1/sets").with_body(r#"[{"id":"s","name":"S","channelIds":["c1"]}]"#).create_async().await;
    assert_eq!(client(&server).resolve_channels(&["x", "S", "@a"]).await.unwrap(), ["c1"]);
}
