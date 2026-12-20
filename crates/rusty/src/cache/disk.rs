//! The optional disk store (`RUSTY_CACHE_DISK=<dir>`, native only).
//!
//! `<dir>/<build>/pages/<hash>` holds one entry (a JSON line, then the body);
//! `<dir>/<build>/tags/<hash>` holds when a tag was last revalidated. `<build>` changes
//! with every build of the app binary, so a new build never serves pages rendered by
//! an old one. Old build folders can be deleted at any time.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::Entry;

pub(crate) struct Disk {
    dir: PathBuf,
}

impl Disk {
    pub(crate) fn open(root: &Path) -> Option<Disk> {
        let dir = root.join(build_id());
        let made = std::fs::create_dir_all(dir.join("pages"))
            .and_then(|_| std::fs::create_dir_all(dir.join("tags")));
        match made {
            Ok(()) => Some(Disk { dir }),
            Err(e) => {
                eprintln!(
                    "rusty: [RUSTY-E091] RUSTY_CACHE_DISK: cannot use {}: {e}; caching in memory only",
                    dir.display()
                );
                None
            }
        }
    }

    fn file(&self, kind: &str, key: &str) -> PathBuf {
        self.dir.join(kind).join(format!("{:016x}", fnv(key)))
    }

    pub(crate) fn get(&self, key: &str) -> Option<Entry> {
        let bytes = std::fs::read(self.file("pages", key)).ok()?;
        Entry::decode(&bytes).filter(|e| e.key == key)
    }

    pub(crate) fn put(&self, entry: &Entry) -> std::io::Result<()> {
        write_atomic(&self.file("pages", &entry.key), &entry.encode())
    }

    pub(crate) fn remove(&self, key: &str) {
        let _ = std::fs::remove_file(self.file("pages", key));
    }

    pub(crate) fn tag_get(&self, tag: &str) -> Option<u64> {
        let text = std::fs::read_to_string(self.file("tags", tag)).ok()?;
        let (time, name) = text.split_once('\n')?;
        (name == tag).then(|| time.trim().parse().ok())?
    }

    pub(crate) fn tag_set(&self, tag: &str, time: u64) -> std::io::Result<()> {
        let time = time.max(self.tag_get(tag).unwrap_or(0));
        write_atomic(&self.file("tags", tag), format!("{time}\n{tag}").as_bytes())
    }
}

/// Writes through a temporary file and a rename, so readers never see half a file.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static N: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_extension(format!(
        "tmp{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    drop(file);
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Identifies this build of the app: the binary's size and modification time.
fn build_id() -> String {
    let stamp = std::env::current_exe()
        .and_then(std::fs::metadata)
        .map(|m| {
            let modified = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{}-{modified}", m.len())
        })
        .unwrap_or_default();
    format!("build-{:016x}", fnv(&stamp))
}

/// FNV-1a: a stable file name for a key (collisions are caught by the stored key).
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_entries_and_tags() {
        let root =
            std::env::temp_dir().join(format!("rusty-cache-disk-test-{}", std::process::id()));
        let disk = Disk::open(&root).unwrap();
        let entry = Entry {
            key: "page:html:/a?".into(),
            status: 200,
            headers: vec![("content-type".into(), "text/html".into())],
            created: 5,
            revalidate: Some(1),
            tags: vec!["path:/a".into()],
            body: b"<h1>a</h1>".to_vec(),
        };
        disk.put(&entry).unwrap();
        assert_eq!(disk.get("page:html:/a?").unwrap().body, entry.body);
        assert!(disk.get("page:html:/b?").is_none());
        disk.remove("page:html:/a?");
        assert!(disk.get("page:html:/a?").is_none());

        assert_eq!(disk.tag_get("posts"), None);
        disk.tag_set("posts", 10).unwrap();
        disk.tag_set("posts", 7).unwrap(); // never goes back in time
        assert_eq!(disk.tag_get("posts"), Some(10));
        let _ = std::fs::remove_dir_all(&root);
    }
}
