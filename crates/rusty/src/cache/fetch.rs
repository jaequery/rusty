//! `rusty::cache::fetch` (feature `fetch`): a cached HTTP `GET`, like Next.js
//! `fetch(url, { next: { revalidate, tags } })`. Natively it uses `ureq` on a short-lived
//! thread; on Workers, the runtime's `fetch`.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// A fetched response: status, content type and the body as text.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fetched {
    /// The HTTP status (always 2xx: other statuses are errors).
    pub status: u16,
    /// The `Content-Type` header, if any.
    pub content_type: Option<String>,
    /// The body, decoded as UTF-8 (lossy).
    pub body: String,
}

impl Fetched {
    /// The body.
    pub fn text(&self) -> &str {
        &self.body
    }

    /// The body parsed as JSON.
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_str(&self.body).map_err(|e| {
            Error::internal(format!(
                "[RUSTY-E092] the fetched body is not that JSON: {e}"
            ))
        })
    }
}

/// `GET url`, cached for `revalidate` seconds (`None`: until one of `tags` is
/// revalidated) under the key `fetch:<url>`. A transport error or a non-2xx status is an
/// error (`RUSTY-E092`) and is not cached.
///
/// ```ignore
/// let posts: Vec<Post> = rusty::cache::fetch("https://api.example.com/posts", Some(60), &["posts"])
///     .await?
///     .json()?;
/// ```
pub async fn fetch(url: &str, revalidate: Option<u64>, tags: &[&str]) -> Result<Fetched> {
    super::cached(&format!("fetch:{url}"), revalidate, tags, get(url)).await
}

fn failed(url: &str, detail: impl std::fmt::Display) -> Error {
    Error::internal(format!("[RUSTY-E092] GET {url} failed: {detail}"))
}

#[cfg(not(target_arch = "wasm32"))]
async fn get(url: &str) -> Result<Fetched> {
    let owned = url.to_string();
    let result = on_thread(move || -> std::result::Result<Fetched, String> {
        let mut response = ureq::get(&owned)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .build()
            .call()
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let bytes = response
            .body_mut()
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        Ok(Fetched {
            status,
            content_type,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        })
    })
    .await;
    match result {
        Some(Ok(fetched)) => Ok(fetched),
        Some(Err(e)) => Err(failed(url, e)),
        None => Err(failed(url, "the request thread panicked")),
    }
}

/// Runs blocking `f` on its own thread; the future resolves with its result (`None`
/// if it panicked). Keeps the core free of any async runtime.
#[cfg(not(target_arch = "wasm32"))]
async fn on_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    use std::sync::{Arc, Mutex};
    use std::task::{Poll, Waker};

    type Slot<T> = Arc<Mutex<(Option<Option<T>>, Option<Waker>)>>;
    let slot: Slot<T> = Arc::new(Mutex::new((None, None)));
    let theirs = slot.clone();
    std::thread::spawn(move || {
        let value = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok();
        let mut s = theirs.lock().unwrap_or_else(|e| e.into_inner());
        s.0 = Some(value);
        if let Some(w) = s.1.take() {
            w.wake();
        }
    });
    futures_util::future::poll_fn(move |cx| {
        let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
        match s.0.take() {
            Some(value) => Poll::Ready(value),
            None => {
                s.1 = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    })
    .await
}

#[cfg(target_arch = "wasm32")]
async fn get(url: &str) -> Result<Fetched> {
    let parsed: worker::Url = url.parse().map_err(|e| failed(url, e))?;
    let mut response = worker::Fetch::Url(parsed)
        .send()
        .await
        .map_err(|e| failed(url, e))?;
    let status = response.status_code();
    if !(200..300).contains(&status) {
        return Err(failed(url, format!("status {status}")));
    }
    let content_type = response.headers().get("content-type").ok().flatten();
    let body = response.text().await.map_err(|e| failed(url, e))?;
    Ok(Fetched {
        status,
        content_type,
        body,
    })
}
