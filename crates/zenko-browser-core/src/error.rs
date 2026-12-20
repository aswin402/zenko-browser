use thiserror::Error;

#[derive(Debug, Error)]
pub enum BrowserError {
    #[error("configuration error: {0}")]
    Config(String),

    #[error("tool error: {0}")]
    Tool(String),

    #[error("policy denied: {0}")]
    PolicyDenied(String),

    #[error("vault error: {0}")]
    Vault(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, BrowserError>;
