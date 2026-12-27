//! Fanfiction Archive for a Kobo. The library is copied to the Kobo over USB as KEPUB
//! files, and the reading progress of those books is read back from the device. The
//! device's database is never written. No Tauri and no network.

mod drives;
mod kepub;
mod names;
mod reading;
mod sync;

pub use drives::find_kobos;
pub use kepub::to_kepub;
pub use reading::{reading_state, KoboRead};
pub use sync::{sync, sync_with_free_space, would_remove, Book, KoboReport, FOLDER};

/// Errors. Each message is a plain sentence a person can act on.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("This book could not be made ready for the Kobo: {0}")]
    Book(String),
    #[error("{0}")]
    Device(String),
    #[error("{0}")]
    NoSpace(String),
    #[error("The copy to the Kobo was stopped before it finished.")]
    Cancelled,
    #[error("{0}")]
    Database(String),
    #[error("The Kobo's list of books could not be saved: {0}")]
    List(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::List(e.to_string())
    }
}
