use serde_json::json;

#[tokio::main]
async fn main() -> indrava::Result<()> {
    let client = indrava::Client::new()?;
    let mut posts = client.pages("posts.list", json!({ "status": ["scheduled"], "limit": 50 }))?;
    while let Some(post) = posts.next().await? {
        println!("{}  {}", post["id"], post["status"]);
    }
    Ok(())
}
