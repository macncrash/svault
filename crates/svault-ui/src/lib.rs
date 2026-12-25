pub mod keymap;
pub mod theme;
pub mod tui;

use rust_embed::Embed;

/// Captured React + TypeScript + Tailwind SPA embedded directly into the Rust binary.
/// Zero Node/Bun runtime dependency in production!
#[derive(Embed)]
#[folder = "../../ui/dist"]
pub struct EmbeddedUi;
