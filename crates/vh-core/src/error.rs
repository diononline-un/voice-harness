use thiserror::Error;

#[derive(Debug, Error)]
pub enum VhError {
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("File watcher error: {0}")]
    Notify(#[from] notify::Error),

    #[error("Entity not found: {0}")]
    NotFound(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("External provider error: {0}")]
    Provider(String),

    #[error("Internal concurrency error: {0}")]
    Concurrency(String),
}

pub type VhResult<T> = Result<T, VhError>;
