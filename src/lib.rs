//! The Rust client for the [Indrava](https://indrava.net) social media scheduler API.
//!
//! ```no_run
//! # async fn run() -> indrava::Result<()> {
//! let client = indrava::Client::new()?; // reads INDRAVA_API_KEY
//! let channels = client.channels().list(()).await?;
//! let post = client.posts().save(serde_json::json!({
//!     "action": "draft",
//!     "parts": [{ "text": "Hello from Rust" }],
//!     "targets": [{ "channelId": "ch_..." }],
//! })).await?;
//! # Ok(()) }
//! ```
//!
//! Every operation is a method of a group (`client.posts().list(..)`) or `client.call("posts.list", ..)`.
//! The input is flat: path, query and body fields together, any `Serialize` that makes a JSON object.

mod api;
mod client;
mod error;
mod events;
mod helpers;
mod operations;
mod webhooks;

pub use api::*;
pub use client::{CallOptions, Client, ClientBuilder, Pager};
pub use error::{Error, Result};
pub use events::*;
pub use helpers::{match_channels, UploadOptions, WaitOptions};
pub use webhooks::{verify_webhook, verify_webhook_at};
