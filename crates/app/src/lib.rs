//! The window of the editor. `main.rs` holds the command line.

mod app;
pub mod bootstrap;
mod code;
mod engine;
pub mod mcp;
pub mod packs;
mod player;
pub mod self_update;
mod theme;
mod timeline;
pub mod tools;

pub use app::App;
