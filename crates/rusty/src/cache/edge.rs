//! The Cloudflare Workers store (feature `workers`, wasm32): the Cache API
//! (`caches.default`) for entries, and for revalidation times either the `RUSTY_CACHE`
//! KV namespace (when bound: shared by every location) or the Cache API (per location).
//!
//! Where the Cache API is unavailable (a `*.workers.dev` route, or a host without it),
//! every call here is a no-op and the isolate's in-memory store is the only cache.

use worker::{Cache, Headers, KvStore, Response};

use super::Entry;

/// The made-up origin of cache keys; never fetched.
const ORIGIN: &str = "https://rusty-cache.invalid";
/// The optional KV namespace for revalidation times.
const KV_BINDING: &str = "RUSTY_CACHE";

fn cache() -> Option<Cache> {
    // `Cache::default()` panics when the runtime has no `caches` global.
    let global = worker::js_sys::global();
    let has = worker::js_sys::Reflect::has(&global, &"caches".into()).unwrap_or(false);
    has.then(Cache::default)
}

fn kv() -> Option<KvStore> {
    crate::workers::env()?.kv(KV_BINDING).ok()
}

fn url(kind: &str, key: &str) -> String {
    // Entries belong to one build (set by `rusty build --target workers`); revalidation
    // times are shared by every build.
    let mut out = if kind == "e" {
        format!(
            "{ORIGIN}/{}/{kind}/",
            option_env!("RUSTY_BUILD_ID").unwrap_or("dev")
        )
    } else {
        format!("{ORIGIN}/{kind}/")
    };
    for b in key.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn stored(body: Vec<u8>) -> Result<Response, String> {
    let headers = Headers::new();
    // Stale copies are still served (and refreshed), so keep them as long as allowed.
    headers
        .set("cache-control", "public, max-age=31536000")
        .map_err(|e| e.to_string())?;
    headers
        .set("content-type", "application/octet-stream")
        .map_err(|e| e.to_string())?;
    Ok(Response::from_bytes(body)
        .map_err(|e| e.to_string())?
        .with_headers(headers))
}

pub(super) async fn get(key: &str) -> Option<Entry> {
    let mut response = cache()?.get(url("e", key), true).await.ok()??;
    Entry::decode(&response.bytes().await.ok()?)
}

pub(super) async fn put(entry: &Entry) -> Result<(), String> {
    let Some(cache) = cache() else { return Ok(()) };
    cache
        .put(url("e", &entry.key), stored(entry.encode())?)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn remove(key: &str) {
    if let Some(cache) = cache() {
        let _ = cache.delete(url("e", key), true).await;
    }
}

pub(super) async fn tag_get(tag: &str) -> Option<u64> {
    if let Some(kv) = kv() {
        return kv
            .get(&format!("tag:{tag}"))
            .text()
            .await
            .ok()??
            .trim()
            .parse()
            .ok();
    }
    let mut response = cache()?.get(url("t", tag), true).await.ok()??;
    response.text().await.ok()?.trim().parse().ok()
}

pub(super) async fn tag_set(tag: &str, time: u64) -> Result<(), String> {
    if let Some(kv) = kv() {
        return kv
            .put(&format!("tag:{tag}"), time.to_string())
            .map_err(|e| e.to_string())?
            .execute()
            .await
            .map_err(|e| e.to_string());
    }
    let Some(cache) = cache() else { return Ok(()) };
    cache
        .put(url("t", tag), stored(time.to_string().into_bytes())?)
        .await
        .map_err(|e| e.to_string())
}
