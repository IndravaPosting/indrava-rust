use serde_json::Value;
use std::time::Duration;

pub type Result<T> = std::result::Result<T, Error>;

/// What can go wrong. An `Api` error carries the status and the decoded body of the API's answer.
#[derive(Debug)]
pub enum Error {
    /// The API refused or failed. `code` is the API's own (`FORBIDDEN`, `PLAN_LIMIT_REACHED`, ...).
    Api { status: u16, body: Option<Value>, retry_after: Option<Duration> },
    /// The request never completed (connection, TLS, timeout).
    Http(reqwest::Error),
    /// The input could not be turned into a request (unknown operation, missing path parameter, not a JSON object).
    Input(String),
    /// The answer was not JSON that could be decoded.
    Json(serde_json::Error),
}

impl Error {
    /// The HTTP status of an API error.
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    /// The API's error code, when it sent one.
    pub fn code(&self) -> Option<&str> {
        match self {
            Error::Api { body: Some(b), .. } => b.get("code")?.as_str(),
            _ => None,
        }
    }

    /// The API's extra detail of the error, when it sent any.
    pub fn data(&self) -> Option<&Value> {
        match self {
            Error::Api { body: Some(b), .. } => b.get("data"),
            _ => None,
        }
    }

    /// How long the API asked to wait, on a 429.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Error::Api { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Api { status, body, .. } => match body.as_ref().and_then(|b| b.get("message")?.as_str()) {
                Some(m) => write!(f, "{m} (HTTP {status})"),
                None => write!(f, "The API answered {status}"),
            },
            Error::Http(e) => write!(f, "request failed: {e}"),
            Error::Input(m) => write!(f, "{m}"),
            Error::Json(e) => write!(f, "invalid JSON in the answer: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error::Http(e)
    }
}
