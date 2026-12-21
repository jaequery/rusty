//! Information `rusty dev` passes to the app it runs.

/// What `rusty dev` last saw. Only present while running under `rusty dev`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevStatus {
    /// The last file change, e.g. `Added app/blog/[slug]/page.rs`.
    pub last_change: Option<String>,
    /// The file that changed, relative to the project: `app/blog/[slug]/page.rs`.
    pub last_file: Option<String>,
    /// How long the last rebuild (or hot patch) took, in milliseconds.
    pub rebuild_ms: Option<u64>,
}

/// `Some` when the app runs under `rusty dev` (the `RUSTY_DEV` environment variable is set).
pub fn dev_status() -> Option<DevStatus> {
    if !is_dev() {
        return None;
    }
    if let Some(status) = lock_status().clone() {
        return Some(status);
    }
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    Some(DevStatus {
        last_change: var("RUSTY_DEV_CHANGE"),
        last_file: var("RUSTY_DEV_FILE"),
        rebuild_ms: var("RUSTY_DEV_REBUILD_MS").and_then(|v| v.parse().ok()),
    })
}

pub(crate) fn is_dev() -> bool {
    std::env::var("RUSTY_DEV").is_ok_and(|v| v == "1")
}

/// What a hot patch reported (it does not restart the app, so the environment is stale).
fn lock_status() -> std::sync::MutexGuard<'static, Option<DevStatus>> {
    static STATUS: std::sync::Mutex<Option<DevStatus>> = std::sync::Mutex::new(None);
    STATUS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Replaces what [`dev_status`] returns (after a hot patch).
pub(crate) fn set_status(status: DevStatus) {
    *lock_status() = Some(status);
}
