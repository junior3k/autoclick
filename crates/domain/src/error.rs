use thiserror::Error;

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("{0}")]
    Validation(String),
    #[error("assinatura inválida: {0}")]
    InvalidSignature(String),
    #[error("dados JSON inválidos: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, DomainError>;
