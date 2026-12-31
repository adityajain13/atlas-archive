//! Turns the pages a person loads on AO3 or FF.net into an EPUB that goes through the
//! normal import. Pure: no network, no Tauri. The app loads each page itself in a site
//! window, one at a time, and hands the story HTML here.

pub mod ao3;
pub mod details;
pub mod epub;
pub mod ffnet;
pub mod links;
pub mod lists;
pub mod pacing;
pub mod saved;
pub mod session;
pub mod story;
pub mod xhtml;

use serde::{Deserialize, Serialize};

pub use ffnet::{find_summary, SummaryFound};
pub use links::{author_page, find_links, parse_link, FicRef, NOT_A_FIC_LINK};
pub use lists::{list_page, read_list, ListItem, ListPage};
pub use pacing::Pacer;
pub use session::{Clock, FetchStep, Fetcher};
pub use story::{Chapter, Facts, Fic};

/// The two sites a fic can come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Ao3,
    Ffnet,
}

impl Site {
    /// Short name used in keys and in the library: `ao3` or `ffnet`.
    pub fn as_str(self) -> &'static str {
        match self {
            Site::Ao3 => "ao3",
            Site::Ffnet => "ffnet",
        }
    }

    /// Name a person reads.
    pub fn label(self) -> &'static str {
        match self {
            Site::Ao3 => "AO3",
            Site::Ffnet => "FF.net",
        }
    }
}
