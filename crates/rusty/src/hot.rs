//! Hot-patched `view!` markup under `rusty dev`.
//!
//! In debug builds every `view!` with static markup reads its static strings through
//! [`template`], keyed by the call's file and position (see `rusty_build::view`). When an
//! edit changes only literal markup, `rusty dev` re-lowers the file and posts the new
//! strings to `POST /_rusty/dev/templates`, served only with `RUSTY_DEV=1` and the
//! per-run `RUSTY_DEV_TOKEN`. A patch applies only to the template whose compiled
//! strings hash to the value it names, so a stale or mismatched patch is never used.
//! Release builds never call any of this.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use serde::Deserialize;

use crate::http::{Method, Request, Response};

/// Where `rusty dev` posts template patches.
pub(crate) const PATH: &str = "/_rusty/dev/templates";

/// Set once the first patch arrives: until then [`template`] is one atomic load.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// When the last patch was applied (µs since the epoch): cached pages rendered before it
/// are dropped (see `cache::lookup`).
static EPOCH_US: AtomicU64 = AtomicU64::new(0);

struct Patch {
    hash: u64,
    statics: &'static [&'static str],
}

#[derive(Default)]
struct Table {
    patches: HashMap<String, Patch>,
    /// Keys whose mismatch was already logged.
    warned: HashSet<String>,
}

fn table() -> MutexGuard<'static, Table> {
    static TABLE: OnceLock<Mutex<Table>> = OnceLock::new();
    TABLE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// The static strings of the `view!` call `key`: `defaults` (what was compiled), or the
/// strings of a hot patch made for exactly those defaults (`hash`).
#[doc(hidden)]
pub fn template(
    key: &'static str,
    hash: u64,
    defaults: &'static [&'static str],
) -> &'static [&'static str] {
    if !ACTIVE.load(Ordering::Relaxed) {
        return defaults;
    }
    let mut table = table();
    let found = match table.patches.get(key) {
        None => return defaults,
        Some(p) if p.hash == hash && p.statics.len() == defaults.len() => return p.statics,
        Some(_) => key.to_string(),
    };
    if table.warned.insert(found) {
        eprintln!(
            "rusty: [RUSTY-E115] the hot patch for the view! at {key} does not match the running app; \
             it keeps the compiled markup. Save the file again or restart `rusty dev`"
        );
    }
    defaults
}

/// When the last patch was applied (0: never), in µs since the epoch.
pub(crate) fn epoch_us() -> u64 {
    EPOCH_US.load(Ordering::Relaxed)
}

/// One template in a patch request.
#[derive(Deserialize)]
pub(crate) struct TemplatePatch {
    pub key: String,
    pub hash: u64,
    pub statics: Vec<String>,
}

/// The body `rusty dev` posts.
#[derive(Deserialize)]
struct PatchRequest {
    /// The CLI's version: its lowering must be the one this app was compiled with.
    version: String,
    templates: Vec<TemplatePatch>,
    #[serde(default)]
    change: String,
    #[serde(default)]
    file: String,
    #[serde(default)]
    ms: Option<u64>,
}

/// Replaces the static strings of each template (strings are leaked: dev only).
pub(crate) fn apply(patches: Vec<TemplatePatch>) -> usize {
    let n = patches.len();
    {
        let mut table = table();
        for p in patches {
            let statics: Vec<&'static str> = p
                .statics
                .into_iter()
                .map(|s| &*Box::leak(s.into_boxed_str()))
                .collect();
            table.warned.remove(&p.key);
            table.patches.insert(
                p.key,
                Patch {
                    hash: p.hash,
                    statics: Box::leak(statics.into_boxed_slice()),
                },
            );
        }
    }
    if let Some(now) = crate::cache::now_us() {
        EPOCH_US.store(now, Ordering::Relaxed);
    }
    ACTIVE.store(true, Ordering::Relaxed);
    n
}

/// `POST /_rusty/dev/templates`: `None` for any other path, and outside `rusty dev`
/// (then the URL is routed like any other, usually to a 404).
pub(crate) fn endpoint(req: &Request) -> Option<Response> {
    if req.path() != PATH || !crate::dev::is_dev() {
        return None;
    }
    let expected = std::env::var("RUSTY_DEV_TOKEN").unwrap_or_default();
    let given = req.header_untracked("x-rusty-dev-token").unwrap_or("");
    if expected.is_empty() || !eq_constant_time(expected.as_bytes(), given.as_bytes()) {
        return Some(Response::new(403).body("forbidden"));
    }
    if *req.method() != Method::Post {
        return Some(Response::new(405).header("allow", "POST"));
    }
    let body: PatchRequest = match serde_json::from_slice(req.body()) {
        Ok(b) => b,
        Err(e) => return Some(Response::new(400).body(e.to_string())),
    };
    let version = env!("CARGO_PKG_VERSION");
    if body.version != version {
        return Some(Response::new(409).body(format!(
            "the app uses rusty {version}, not {}",
            body.version
        )));
    }
    let applied = apply(body.templates);
    if !body.change.is_empty() {
        crate::dev::set_status(crate::DevStatus {
            last_change: Some(body.change),
            last_file: Some(body.file).filter(|f| !f.is_empty()),
            rebuild_ms: body.ms,
        });
    }
    Some(
        Response::json(&serde_json::json!({ "applied": applied }))
            .header("cache-control", "no-store"),
    )
}

fn eq_constant_time(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
