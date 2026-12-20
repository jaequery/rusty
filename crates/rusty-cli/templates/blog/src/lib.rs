//! The app: its routes (generated from app/ by build.rs) and shared modules.
//!
//! It is a library so the same code runs natively (src/main.rs) and on Cloudflare
//! Workers (`rusty build --target workers` compiles this crate to WebAssembly).
//! Declare shared modules here and import them with `use crate::module::Item;`.

/// Starter components (nav, hero, feature grid, cards, CTA band, footer).
pub mod components;
/// Markdown → HTML for post bodies.
pub mod markdown;
/// The posts in content/posts/.
pub mod posts;

// Includes the route table generated from app/ by build.rs: defines `app()` and `MANIFEST`.
rusty::routes!();
