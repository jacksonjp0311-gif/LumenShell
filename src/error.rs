//! Error types for LumenShell.

use thiserror::Error;

pub type LumenResult<T> = Result<T, LumenError>;

#[derive(Debug, Error)]
pub enum LumenError {
    #[error("command not found: {0}")]
    CommandNotFound(String),

    #[error("invalid arguments: {0}")]
    InvalidArgs(String),

    #[error("protocol error: {0}")]
    Protocol(String),

    #[error("governance: {0}")]
    Governance(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Other(String),
}

impl From<anyhow::Error> for LumenError {
    fn from(e: anyhow::Error) -> Self {
        LumenError::Other(e.to_string())
    }
}
