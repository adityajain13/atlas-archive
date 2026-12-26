//! Errors. Every message is a plain sentence a person can act on.

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The library could not be opened: {0}")]
    Open(String),
    #[error("The library database failed: {0}")]
    Db(String),
    #[error("A library file could not be saved: {0}")]
    Io(String),
    #[error("No book with id {0} is in the library.")]
    NoFic(i64),
    #[error("No item {0} is in this book's report.")]
    NoItem(String),
    #[error("{0}")]
    Invalid(String),
    #[error(
        "That copy is no longer waiting to be used. It may have been used or discarded already."
    )]
    NoPendingCopy,
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Invalid(format!("A saved value could not be written: {e}"))
    }
}

impl From<archive_core::Error> for Error {
    fn from(e: archive_core::Error) -> Self {
        Error::Invalid(format!("This book could not be read: {e}"))
    }
}
