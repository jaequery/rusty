//! Cached until revalidated; reads tagged data, so `revalidate_tag("posts")` drops it.
use std::sync::atomic::{AtomicU64, Ordering};

use rusty::cache::{cached, Dynamic};
use rusty::prelude::*;

pub const DYNAMIC: Dynamic = Dynamic::ForceStatic;

static LOADS: AtomicU64 = AtomicU64::new(0);

pub async fn page() -> Result<View> {
    let posts: Vec<String> = cached("fixture:posts", None, &["posts"], async {
        let n = LOADS.fetch_add(1, Ordering::SeqCst) + 1;
        Ok::<_, Error>(vec![format!("post load {n}")])
    })
    .await?;
    Ok(view! {
        <ul>
            for post in posts.iter() {
                <li>{post}</li>
            }
        </ul>
    })
}
