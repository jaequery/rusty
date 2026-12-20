//! # Rusty
//!
//! A Next.js-style web framework written in Rust and built for AI coding agents.
//!
//! * Pages are Rust functions in `app/**/page.rs` that return markup written with
//!   [`view!`]. They may be `async`.
//! * Routes come from the file tree: `app/blog/[slug]/page.rs` serves `/blog/:slug`,
//!   nested `layout.rs` files wrap their children, `app/api/**/route.rs` exports
//!   `GET`/`POST`/`PUT`/`PATCH`/`DELETE` handlers.
//! * The route table is generated at build time by `rusty-build` (from `build.rs`)
//!   and included with [`routes!`].
//!
//! The core of this crate is runtime-agnostic. The `native` feature (on by default)
//! adds the tokio + hyper server in [`native`].

extern crate self as rusty;

mod app;
mod dev;
mod error;
mod http;
mod view;

#[cfg(feature = "native")]
pub mod native;

pub use app::{
    ApiFn, App, BoxFuture, ErrorPageFn, Handler, IntoPage, Manifest, PageFn, RouteInfo, RouteKind,
};
pub use dev::{dev_status, DevStatus};
pub use error::{Error, Result};
pub use http::{IntoResponse, Json, Method, Request, Response};
pub use rusty_macros::{component, view};
pub use view::{escape, raw, AttrValue, Component, IntoView, View};

pub use serde;
pub use serde_json;
/// Build a `serde_json::Value`: `json!({ "ok": true })`.
pub use serde_json::json;

#[cfg(feature = "native")]
pub use native::run;

/// Everything a page, layout, component or route handler usually needs.
pub mod prelude {
    pub use crate::{
        component, json, raw, view, Component, Error, IntoResponse, IntoView, Json, Method,
        Request, Response, Result, View,
    };
}

/// Includes the route table that `rusty_build::generate()` wrote from `build.rs`.
///
/// Expands to the `app()` function that returns the [`App`]:
///
/// ```ignore
/// rusty::routes!();
///
/// fn main() {
///     rusty::run(app());
/// }
/// ```
#[macro_export]
macro_rules! routes {
    () => {
        include!(concat!(env!("OUT_DIR"), "/rusty_routes.rs"));
    };
}

#[doc(hidden)]
pub mod __private {
    pub use crate::view::{attr, push};
}
