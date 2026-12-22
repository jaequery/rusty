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
//! * `page.rs` and `layout.rs` may export `metadata()` returning a [`Metadata`];
//!   the merged tags are inserted into `<head>`.
//! * `<Suspense fallback={..}>..</Suspense>` (or [`suspense`]) streams a slow section
//!   after the shell; see [`App::handle_stream`].
//! * `page.rs` may export `REVALIDATE` / `DYNAMIC` to cache its HTML, ISR-style;
//!   [`cache`] also has on-demand revalidation and a data cache.
//! * A dynamic `page.rs` may export `generate_static_params()` returning [`Params`]: `rusty
//!   build` prerenders those pages into the cache, and `rusty build --static` writes the
//!   whole app as plain files (see `export`).
//! * `#[island]` components are server-rendered and hydrate in the browser from WASM. Inside
//!   an island, components work like React components: hooks ([`use_state`], [`use_effect`],
//!   [`use_memo`], [`use_ref`], [`use_reducer`]), `on:event` handlers, re-renders on state
//!   changes and keyed lists (`key=`). [`signal`], [`memo`] and [`effect`] still work there.
//! * Same-site links swap pages in place (client navigation, on by default): the shared
//!   layout and its islands keep their state; see [`App::spa`] and [`NAV_HEADER`].
//!
//! * Forms: [`Request::form`] and [`Request::multipart`] read urlencoded and multipart
//!   bodies (files included); `page.rs` may export Server Actions (`action`, `#[action]`)
//!   that answer `POST`s to the page, with field errors, `303` redirects and cross-site
//!   post protection ([`csrf`]); see [`form`].
//! * [`Request::cookie`], [`Request::set_cookie`] and [`Cookie`] read and set cookies;
//!   with feature `sessions` (default) [`Cookie::signed`] / [`Cookie::encrypted`] use
//!   `RUSTY_SECRET`, and [`Request::session`] gives a [`session::Session`].
//!   Feature `auth` adds Argon2id password hashing in `auth`.
//! * Typed links: the generated `routes` module (`routes::blog::slug("hi")`) and
//!   [`href!`] check every internal link against `app/` at compile time; see [`Href`].
//! * Locales (`[i18n]` in `rusty.toml`): every page under `/{locale}/…`, [`Request::locale`],
//!   compile-time checked messages with [`t!`] and automatic `hreflang`; see [`i18n`].
//! * [`Image`] (`<Image src alt width height sizes priority>`) renders responsive, lazy
//!   images with a blurred preview, resized by `/_rusty/image` or at build time; an
//!   `opengraph_image.rs` draws a route's Open Graph image from `view!` SVG; see [`image`].
//! * `app/middleware.rs` runs before route matching for auth gates, redirects, rewrites
//!   and response headers; see [`Next`].
//!
//! * Feature `test` adds [`test`](mod@test): send requests to the app in process (cookie
//!   jar, CSRF, redirects), assert on the response with CSS selectors, snapshot its HTML
//!   (`assert_snapshot!`) and give each test a fresh database.
//!
//! The core of this crate is runtime-agnostic. The `native` feature (on by default)
//! adds the tokio + hyper server in `native`; the `workers` feature adds the
//! Cloudflare Workers adapter in `workers` (wasm32). The `db` feature adds
//! [`db`](mod@db): SQLite natively, D1 on Workers.

extern crate self as rusty;

mod app;
#[cfg(feature = "auth")]
pub mod auth;
pub mod cache;
mod config;
pub mod cookie;
pub mod csrf;
mod dev;
mod error;
#[cfg(not(target_arch = "wasm32"))]
pub mod export;
mod fiber;
#[cfg(any(not(target_arch = "wasm32"), feature = "workers"))]
pub mod files;
pub mod form;
mod hot;
mod href;
mod http;
pub mod i18n;
pub mod image;
mod island;
mod js;
mod markdown;
mod metadata;
mod middleware;
mod nav;
#[cfg(any(not(target_arch = "wasm32"), feature = "workers"))]
pub mod rate_limit;
mod reactive;
mod reconcile;
#[cfg(feature = "sessions")]
mod secret;
#[cfg(feature = "sessions")]
pub mod session;
mod stream;
#[cfg(all(feature = "test", not(target_arch = "wasm32")))]
pub mod test;
mod view;

#[cfg(feature = "db")]
pub mod db;
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub mod native;
#[cfg(all(feature = "workers", target_arch = "wasm32"))]
pub mod workers;

pub use app::{
    Action, ActionFn, ApiFn, App, BoxFuture, ErrorPageFn, Handler, IntoPage, IntoStaticParams,
    Manifest, MetadataFn, Page, PageFn, Params, RouteInfo, RouteKind, StaticParamsFn,
};
pub use cookie::{Cookie, SameSite};
pub use dev::{dev_status, DevStatus};
pub use error::{Error, Result};
pub use fiber::{
    use_effect, use_memo, use_reducer, use_ref, use_state, Deps, Dispatch, EffectCleanup, Mount,
    Ref, SetState,
};
pub use form::{ActionData, ActionResult, FieldErrors, FilePart, IntoActionResult, Multipart};
pub use href::{encode_segment, FromRequest, Href};
pub use http::{IntoResponse, Json, Method, Request, Response};
pub use i18n::I18n;
pub use image::Image;
pub use island::{log, Event, IslandAssets, ISLANDS_URL_PREFIX};
pub use js::{JsIsland, JsModule, JS_URL_PREFIX};
pub use markdown::html_to_markdown;
pub use metadata::{Icon, IntoMetadata, Metadata, OpenGraph, Twitter};
pub use middleware::{IntoNext, Middleware, MiddlewareFn, Next};
pub use nav::{NAV_HEADER, NAV_SCRIPT_PATH};
pub use reactive::{effect, memo, signal, untrack, Memo, Signal};
pub use rusty_macros::{action, component, href, island, t, view};
pub use stream::{suspense, wants_buffered, BodyStream, StreamResponse, JS_COOKIE};
pub use view::{escape, raw, AttrValue, Component, IntoView, View};

pub use serde;
pub use serde_json;
/// Build a `serde_json::Value`: `json!({ "ok": true })`.
pub use serde_json::json;

#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub use native::run;

/// Everything a page, layout, component or route handler usually needs.
pub mod prelude {
    pub use crate::{
        action, component, effect, href, island, json, memo, raw, signal, suspense, t, use_effect,
        use_memo, use_reducer, use_ref, use_state, view, ActionData, ActionResult, Component,
        Cookie, Error, Event, FieldErrors, FilePart, Href, Icon, Image, IntoResponse, IntoView,
        JsIsland, Json, Memo, Metadata, Method, Mount, Multipart, Next, OpenGraph, Params, Ref,
        Request, Response, Result, SameSite, SetState, Signal, Twitter, View,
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

/// Compares a response (or HTML) with its snapshot in `tests/snapshots/` (feature `test`).
///
/// `assert_snapshot!(res)` names the file after the test file and fn
/// (`tests/snapshots/app__home_page.snap.html`); `assert_snapshot!("name", res)` names it.
/// The HTML is normalized (one tag per line; CSRF tokens, hashed asset names, layout hashes
/// and the build id masked). A missing snapshot is written (under `CI` it fails instead);
/// a different one fails with `RUSTY-E141` and a diff. `RUSTY_UPDATE_SNAPSHOTS=1` accepts
/// the new output. See [`test`](crate::test).
#[cfg(all(feature = "test", not(target_arch = "wasm32")))]
#[macro_export]
macro_rules! assert_snapshot {
    ($name:expr, $value:expr $(,)?) => {{
        fn __rusty_snapshot_anchor() {}
        $crate::test::snapshot::assert(
            env!("CARGO_MANIFEST_DIR"),
            file!(),
            Some($name),
            $crate::test::snapshot::type_name_of(__rusty_snapshot_anchor),
            &$value,
        )
    }};
    ($value:expr $(,)?) => {{
        fn __rusty_snapshot_anchor() {}
        $crate::test::snapshot::assert(
            env!("CARGO_MANIFEST_DIR"),
            file!(),
            None,
            $crate::test::snapshot::type_name_of(__rusty_snapshot_anchor),
            &$value,
        )
    }};
}

#[doc(hidden)]
pub mod __private {
    pub use crate::hot::template;
    pub use crate::href::private as href;
    #[cfg(feature = "hydrate")]
    pub use crate::island::hydrate_island;
    #[cfg(not(feature = "hydrate"))]
    pub use crate::island::TestIsland;
    pub use crate::island::{
        attr_el, el_marker, in_island, key_attr, on, render_component, render_island, render_keyed,
        unkeyed_list, Island, Probe, ProbeClone, ProbeNone,
    };
    pub use crate::nav::{layout_close, layout_open};

    /// Used by `t!`.
    pub mod i18n {
        pub use crate::i18n::{locale_or, plural, Plural};
    }
    pub use crate::view::{attr, push};

    /// `Ok::<View, Error>`: the result of a `<Suspense>` body in `view!`.
    #[inline]
    pub fn section_ok(view: crate::View) -> crate::Result<crate::View> {
        Ok(view)
    }
}
