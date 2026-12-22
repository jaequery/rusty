//! `rusty::files`: uploads and other files, stored where the app runs.
//!
//! * On Cloudflare Workers (Fredrin hosting included) in the R2 bucket bound as `FILES`
//!   (`r2_buckets` in `wrangler.jsonc`, written by `rusty new`). There is no local disk there.
//! * Natively in the folder `RUSTY_FILES` (default `.rusty/files`), relative to the project
//!   root (`RUSTY_ROOT`).
//!
//! ```ignore
//! let file = form.file("photo").ok_or_else(|| Error::bad_request("no file"))?;
//! let ext = file.extension().ok_or_else(|| Error::bad_request("unknown file type"))?;
//! rusty::files::put(&format!("photos/{id}.{ext}"), file.bytes(), file.detected_type().unwrap_or("")).await?;
//!
//! // app/photos/[name]/route.rs: check who may read it, then serve it.
//! match rusty::files::get(&format!("photos/{name}")).await? {
//!     Some(file) => Ok(file.into_response()),
//!     None => Err(Error::not_found()),
//! }
//! ```
//!
//! Keys are `/`-separated names chosen by you, never the client's file name. The same keys
//! are accepted on every target: 1 to 512 bytes, no empty, `.`-leading or `..` segment, no
//! backslash, colon or control character, and nothing under `_rusty/` (the framework's own objects).

use crate::error::{Error, Result};
use crate::http::{IntoResponse, Response};

/// The R2 binding on Cloudflare Workers.
pub const BINDING: &str = "FILES";

/// A file read with [`get`].
#[derive(Clone)]
pub struct StoredFile {
    /// The contents.
    pub bytes: Vec<u8>,
    /// The type given to [`put`] (`application/octet-stream` when it was empty).
    pub content_type: String,
}

impl std::fmt::Debug for StoredFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredFile")
            .field("content_type", &self.content_type)
            .field("len", &self.bytes.len())
            .finish()
    }
}

/// Serves the file with its type and `nosniff`. Types a browser could run as a page of this
/// site (HTML, SVG, XML, ...) are sent as downloads: only common media types open in the browser.
impl IntoResponse for StoredFile {
    fn into_response(self) -> Response {
        let kind = self.content_type.split(';').next().unwrap_or("").trim();
        let inline = matches!(
            kind,
            "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/avif" | "text/plain"
        ) || kind.starts_with("audio/")
            || kind.starts_with("video/");
        let mut out = Response::new(200)
            .header("content-type", self.content_type.clone())
            .header("x-content-type-options", "nosniff");
        if !inline {
            out = out.header("content-disposition", "attachment");
        }
        out.body(self.bytes)
    }
}

/// Stores `bytes` under `key`, replacing what was there. `content_type`: what [`get`] gives
/// back (use `FilePart::detected_type`, not what the client claims).
pub async fn put(key: &str, bytes: impl Into<Vec<u8>>, content_type: &str) -> Result<()> {
    check_key(key)?;
    let kind = if content_type.is_empty() || content_type.chars().any(char::is_control) {
        "application/octet-stream"
    } else {
        content_type
    };
    backend::put(key, bytes.into(), kind)
        .await
        .map_err(|e| unavailable("store", key, e))
}

/// The file stored under `key`, if any.
pub async fn get(key: &str) -> Result<Option<StoredFile>> {
    check_key(key)?;
    backend::get(key)
        .await
        .map_err(|e| unavailable("read", key, e))
}

/// Deletes the file stored under `key` (fine when there is none).
pub async fn delete(key: &str) -> Result<()> {
    check_key(key)?;
    backend::delete(key)
        .await
        .map_err(|e| unavailable("delete", key, e))
}

fn check_key(key: &str) -> Result<()> {
    let ok = !key.is_empty()
        && key.len() <= 512
        && !key.starts_with("_rusty/")
        && !key.chars().any(|c| c.is_control() || c == '\\' || c == ':')
        && key
            .split('/')
            .all(|s| !s.is_empty() && !s.starts_with('.') && s.len() <= 200);
    if ok {
        Ok(())
    } else {
        Err(Error::bad_request(format!(
            "[RUSTY-E175] `{}` is not a file key",
            key.escape_debug()
        )))
    }
}

fn unavailable(what: &str, key: &str, e: String) -> Error {
    Error::internal(format!(
        "[RUSTY-E176] cannot {what} the file `{}`: {e}",
        key.escape_debug()
    ))
}

#[cfg(target_arch = "wasm32")]
mod backend {
    use super::{StoredFile, BINDING};
    use worker::{Bucket, HttpMetadata};

    fn bucket() -> Result<Bucket, String> {
        crate::workers::env()
            .ok_or("no request is running")?
            .bucket(BINDING)
            .map_err(|e| format!("no R2 bucket is bound as {BINDING} ({e})"))
    }

    pub(super) async fn put(key: &str, bytes: Vec<u8>, kind: &str) -> Result<(), String> {
        bucket()?
            .put(key, bytes)
            .http_metadata(HttpMetadata {
                content_type: Some(kind.to_string()),
                ..HttpMetadata::default()
            })
            .execute()
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub(super) async fn get(key: &str) -> Result<Option<StoredFile>, String> {
        let object = bucket()?
            .get(key)
            .execute()
            .await
            .map_err(|e| e.to_string())?;
        let Some(object) = object else {
            return Ok(None);
        };
        let Some(body) = object.body() else {
            return Ok(None);
        };
        Ok(Some(StoredFile {
            bytes: body.bytes().await.map_err(|e| e.to_string())?,
            content_type: object
                .http_metadata()
                .content_type
                .unwrap_or_else(|| "application/octet-stream".into()),
        }))
    }

    pub(super) async fn delete(key: &str) -> Result<(), String> {
        bucket()?.delete(key).await.map_err(|e| e.to_string())
    }
}

/// One file per key: the content type on the first line, then the bytes.
#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use super::StoredFile;
    use std::io::ErrorKind;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn path(key: &str) -> PathBuf {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
        let root = var("RUSTY_ROOT").map_or_else(|| PathBuf::from("."), PathBuf::from);
        let dir = var("RUSTY_FILES").map_or_else(|| PathBuf::from(".rusty/files"), PathBuf::from);
        root.join(dir).join(key)
    }

    pub(super) async fn put(key: &str, bytes: Vec<u8>, kind: &str) -> Result<(), String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = path(key);
        let dir = path.parent().ok_or("no folder")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // Written aside, then renamed: a reader never sees half a file. Keys cannot start
        // with a dot, so the temporary name is never one.
        let temp = dir.join(format!(
            ".{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut out = Vec::with_capacity(kind.len() + 1 + bytes.len());
        out.extend_from_slice(kind.as_bytes());
        out.push(b'\n');
        out.extend_from_slice(&bytes);
        std::fs::write(&temp, out)
            .and_then(|_| std::fs::rename(&temp, &path))
            .map_err(|e| {
                let _ = std::fs::remove_file(&temp);
                e.to_string()
            })
    }

    pub(super) async fn get(key: &str) -> Result<Option<StoredFile>, String> {
        let path = path(key);
        if path.is_dir() {
            return Ok(None);
        }
        let mut bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                return Ok(None)
            }
            Err(e) => return Err(e.to_string()),
        };
        let end = bytes
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("not a file written by rusty::files")?;
        let content_type = String::from_utf8_lossy(&bytes[..end]).into_owned();
        bytes.drain(..=end);
        Ok(Some(StoredFile {
            bytes,
            content_type,
        }))
    }

    pub(super) async fn delete(key: &str) -> Result<(), String> {
        match std::fs::remove_file(path(key)) {
            Err(e) if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                Err(e.to_string())
            }
            _ => Ok(()),
        }
    }
}
