pub mod art;
pub mod artist_grid;
pub mod biography;
pub mod bookmarks;
pub mod cover;
pub mod discs;
pub mod drag_anchor;
pub mod eq_widget;
pub mod filter;
pub mod folder_tree;
pub mod genre_grid;
pub mod greeting;
pub mod grid;
mod grid_core;
pub use grid_core::hits;
pub mod health_widget;
pub mod history;
pub mod library;
pub mod lyrics;
pub mod metadata;
pub mod milkdrop;
pub mod orders;
pub mod oscilloscope;
pub mod output;
pub mod playlists;
pub mod queue;
pub mod search;
pub mod shader;
pub mod source_browser;
pub mod source_tree;
pub mod spacer;
pub mod spectrogram;
pub mod spectrum;
pub mod stations;
pub mod stats_widget;
pub mod status;
pub mod theme_toggle;
pub mod transport;
pub mod vu;
pub mod waveform;

mod playing_bars;
mod preview;
mod reel;
mod settings;
mod unknown_play;

pub(crate) use rox_design as design;
pub(crate) use rox_design::assets;
pub(crate) use rox_net::providers;
pub(crate) use rox_panel_api::{
    bookmark_ui, group_head, marks, panel, panel_settings, query, rating_ui, signal_ui, source,
    track_ui,
};
pub(crate) use rox_playback::continuation;

pub(crate) use rox_services::{artists, catalog, peaks, player, selection, thumbs};
