//! Something a Navigation's strip can pin: a playlist, an album or an artist. A panel offers
//! "Pin to Navigation" with one of these, and the strip saves it as written here.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pin {
    /// A playlist by its id in the library.
    Playlist(i64),
    /// An album by its album artist, empty for an album with none, and its title.
    Album { artist: String, title: String },
    /// An artist by name.
    Artist(String),
}
