//! Information `rusty dev` passes to the app it runs.

/// What `rusty dev` last saw. Only present while running under `rusty dev`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevStatus {
    /// The last file change, e.g. `Added app/blog/[slug]/page.rs`.
    pub last_change: Option<String>,
    /// The file that changed, relative to the project: `app/blog/[slug]/page.rs`.
    pub last_file: Option<String>,
    /// How long the last rebuild took, in milliseconds.
    pub rebuild_ms: Option<u64>,
}

/// `Some` when the app runs under `rusty dev` (the `RUSTY_DEV` environment variable is set).
pub fn dev_status() -> Option<DevStatus> {
    if !is_dev() {
        return None;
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
