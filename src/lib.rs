//! Glasspit: the hub and the companion share everything here. All but the drawing of pages needs Windows.
#[cfg(windows)]
pub mod atlas;
#[cfg(windows)]
pub mod companion;
pub mod draw;
pub mod face;
#[cfg(windows)]
pub mod game;
#[cfg(windows)]
pub mod glass;
#[cfg(windows)]
pub mod history;
#[cfg(windows)]
pub mod http2;
#[cfg(windows)]
pub mod hub;
#[cfg(windows)]
pub mod lan;
#[cfg(windows)]
pub mod mock;
#[cfg(windows)]
pub mod panel;
#[cfg(windows)]
pub mod pictures;
#[cfg(windows)]
pub mod schema;
#[cfg(windows)]
pub mod screen_text;
#[cfg(windows)]
pub mod secret;
#[cfg(any(windows, test))]
pub mod sound;
#[cfg(windows)]
pub mod spotter;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod web;
pub mod when;
#[cfg(windows)]
pub mod window;
