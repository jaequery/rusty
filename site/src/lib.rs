//! Rusty's own site, built with Rusty: the marketing page, the docs (Markdown in
//! `content/`), the templates gallery and the changelog.
//!
//! A library so the same code runs natively (src/main.rs, `rusty dev`) and on
//! Cloudflare Workers (`rusty build --target workers`).

pub mod chrome;
pub mod content;
pub mod home;
pub mod seo;

// The route table generated from app/ by build.rs: defines `app()` and `MANIFEST`.
rusty::routes!();
