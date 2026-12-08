#[tokio::main]
async fn main() -> indrava::Result<()> {
    let client = indrava::Client::new()?; // INDRAVA_API_KEY
    for channel in client.channels().list(()).await?.as_array().into_iter().flatten() {
        println!("{}  {}", channel["id"], channel["name"]);
    }
    Ok(())
}
