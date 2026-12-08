// cargo run --example schedule_post -- <channelId> <image.png>
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let client = indrava::Client::new()?;
    let media = client.upload(std::fs::read(&args[2])?, &args[2], "image/png", None).await?;
    let post = client
        .call_with(
            "posts.save",
            json!({
                "action": "schedule",
                "scheduledAt": "2027-01-05T09:00:00Z",
                "parts": [{ "text": "Hello from the Rust SDK", "mediaIds": [media["id"]] }],
                "targets": [{ "channelId": args[1] }],
            }),
            &indrava::CallOptions { idempotency_key: Some("my-retry-safe-key".into()), ..Default::default() },
        )
        .await?;
    println!("Created {}", post["id"]);
    Ok(())
}
