//! The Cloudflare Workers store (feature `workers`, wasm32): a named cache of the Cache API
//! (`caches.open("rusty")`) for entries. Revalidation times go to the first of: the
//! `RUSTY_CACHE` KV namespace, the `FILES` R2 bucket (both shared by every location; Fredrin
//! hosting provides the bucket), the Cache API (per location).
//!
//! Never `caches.default`: hosts that run many customers' Workers (Workers for Platforms, so
//! Fredrin hosting) disable it, and touching it there throws. Entries stay out of R2 on
//! purpose: they are keyed by URL and query, so a crawler could fill a billed bucket.
//!
//! Where the Cache API is unavailable (a `*.workers.dev` route, or a host without it),
//! every call here is a no-op and the isolate's in-memory store is the only cache.

use worker::{Bucket, Cache, Headers, KvStore, Response};

use super::Entry;

/// The made-up origin of cache keys; never fetched.
const ORIGIN: &str = "https://rusty-cache.invalid";
/// The optional KV namespace for revalidation times.
const KV_BINDING: &str = "RUSTY_CACHE";
/// The name of the app's cache (each Worker has its own).
const CACHE_NAME: &str = "rusty";

async fn cache() -> Option<Cache> {
    // `Cache::open()` panics when the runtime has no `caches` global.
    let global = worker::js_sys::global();
    if !worker::js_sys::Reflect::has(&global, &"caches".into()).unwrap_or(false) {
        return None;
    }
    Some(Cache::open(CACHE_NAME.into()).await)
}

fn bucket() -> Option<Bucket> {
    crate::workers::env()?.bucket(crate::files::BINDING).ok()
}

static BUILD_ID: std::sync::OnceLock<&str> = std::sync::OnceLock::new();

/// Names the build whose entries this Worker reads and writes. Called by the generated
/// routes with `RUSTY_BUILD_ID`: were it read here, every edit would compile `rusty` again.
pub fn set_build_id(id: Option<&'static str>) {
    if let Some(id) = id {
        let _ = BUILD_ID.set(id);
    }
}

/// The object holding when `tag` was last revalidated (`rusty::files` refuses `_rusty/` keys).
fn tag_object(tag: &str) -> String {
    format!("_rusty/cache-tags/{}", encode(tag))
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
            BUILD_ID.get().copied().unwrap_or("dev")
        )
    } else {
        format!("{ORIGIN}/{kind}/")
    };
    out.push_str(&encode(key));
    out
}

fn encode(key: &str) -> String {
    let mut out = String::new();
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
    let mut response = cache().await?.get(url("e", key), true).await.ok()??;
    Entry::decode(&response.bytes().await.ok()?)
}

pub(super) async fn put(entry: &Entry) -> Result<(), String> {
    let Some(cache) = cache().await else {
        return Ok(());
    };
    cache
        .put(url("e", &entry.key), stored(entry.encode())?)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn remove(key: &str) {
    if let Some(cache) = cache().await {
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
    if let Some(bucket) = bucket() {
        let object = bucket.get(tag_object(tag)).execute().await.ok()??;
        return object.body()?.text().await.ok()?.trim().parse().ok();
    }
    let mut response = cache().await?.get(url("t", tag), true).await.ok()??;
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
    if let Some(bucket) = bucket() {
        return bucket
            .put(tag_object(tag), time.to_string())
            .execute()
            .await
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    let Some(cache) = cache().await else {
        return Ok(());
    };
    cache
        .put(url("t", tag), stored(time.to_string().into_bytes())?)
        .await
        .map_err(|e| e.to_string())
}
