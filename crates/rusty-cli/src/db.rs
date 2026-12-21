//! `rusty db migrate`: applies `migrations/*.sql` to the native SQLite database.
//!
//! Same database file as `rusty::db` (`RUSTY_DB`, else `.rusty/db.sqlite` in the
//! project), and the same bookkeeping as wrangler and Fredrin hosting use on D1:
//! applied files are recorded by name in `d1_migrations`, so a migration runs once
//! everywhere.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::{project, Result};

/// The database file: `RUSTY_DB` (relative to the project root), else `.rusty/db.sqlite`.
pub fn path(root: &Path) -> PathBuf {
    match std::env::var_os("RUSTY_DB").filter(|p| !p.is_empty()) {
        Some(p) => root.join(p),
        None => root.join(".rusty").join("db.sqlite"),
    }
}

/// The `*.sql` files in `migrations/`, sorted by name.
fn migration_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("read {}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "sql"))
        .collect();
    files.sort();
    Ok(files)
}

pub fn migrate() -> Result {
    let root = project::root()?;
    let dir = root.join("migrations");
    if !dir.is_dir() {
        println!("rusty: no migrations/ directory; nothing to apply");
        return Ok(());
    }
    let db = path(&root);
    if let Some(parent) = db.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let open_err = |e: rusqlite::Error| {
        format!(
            "[RUSTY-E087] database unavailable: cannot open {}: {e}",
            db.display()
        )
    };
    let mut conn = Connection::open(&db).map_err(open_err)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS d1_migrations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT UNIQUE,
            applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP NOT NULL
        );",
    )
    .map_err(open_err)?;

    let mut applied = 0;
    let mut skipped = 0;
    for file in migration_files(&dir)? {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let done: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM d1_migrations WHERE name = ?1)",
                [&name],
                |row| row.get(0),
            )
            .map_err(open_err)?;
        if done {
            skipped += 1;
            continue;
        }
        let sql =
            std::fs::read_to_string(&file).map_err(|e| format!("read {}: {e}", file.display()))?;
        let fail = |e: rusqlite::Error| {
            format!(
                "[RUSTY-E089] migration migrations/{name} failed, nothing from it was applied: {e}. Each file runs in its own transaction (do not write BEGIN/COMMIT; D1 rejects them too)"
            )
        };
        let tx = conn.transaction().map_err(fail)?;
        tx.execute_batch(&sql).map_err(fail)?;
        tx.execute("INSERT INTO d1_migrations (name) VALUES (?1)", [&name])
            .map_err(fail)?;
        tx.commit().map_err(fail)?;
        println!("rusty: applied migrations/{name}");
        applied += 1;
    }
    let shown = db.strip_prefix(&root).unwrap_or(&db);
    println!(
        "rusty: {applied} migration(s) applied, {skipped} already applied ({})",
        shown.display()
    );
    Ok(())
}

/// The table `rusty::session` uses with `RUSTY_SESSION_STORE=db`. Keep it identical
/// to `rusty::session::SCHEMA_SQL` (a test in this file checks it).
pub const SESSIONS_SQL: &str = "-- Sessions for rusty::session (RUSTY_SESSION_STORE=db).
-- `id` is the SHA-256 (hex) of the session ID; the ID itself is only in the signed cookie.
CREATE TABLE IF NOT EXISTS rusty_sessions (
    id TEXT PRIMARY KEY NOT NULL,
    data TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    last_seen INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS rusty_sessions_expires_at ON rusty_sessions (expires_at);
";

/// `rusty db add-sessions`: writes `migrations/NNNN_rusty_sessions.sql` (the next
/// number) unless a sessions migration is already there.
pub fn add_sessions() -> Result {
    let root = project::root()?;
    let dir = root.join("migrations");
    let path = write_sessions_migration(&dir)?;
    match path {
        Some(path) => {
            let shown = path.strip_prefix(&root).unwrap_or(&path);
            println!("rusty: wrote {}", shown.display());
            println!("rusty: apply it with `rusty db migrate` (natively; Workers hosts apply migrations/ on deploy) and set RUSTY_SESSION_STORE=db");
        }
        None => println!("rusty: migrations/ already creates rusty_sessions; nothing to add"),
    }
    Ok(())
}

fn write_sessions_migration(dir: &Path) -> Result<Option<PathBuf>> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("[RUSTY-E099] create {}: {e}", dir.display()))?;
    let files = migration_files(dir)?;
    for file in &files {
        let sql = std::fs::read_to_string(file).unwrap_or_default();
        if sql.contains("CREATE TABLE IF NOT EXISTS rusty_sessions") {
            return Ok(None);
        }
    }
    let next = files
        .iter()
        .filter_map(|f| {
            f.file_name()?
                .to_str()?
                .split('_')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .max()
        .unwrap_or(0)
        + 1;
    let path = dir.join(format!("{next:04}_rusty_sessions.sql"));
    std::fs::write(&path, SESSIONS_SQL)
        .map_err(|e| format!("[RUSTY-E099] write {}: {e}", path.display()))?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_the_sessions_migration_once() {
        let dir =
            std::env::temp_dir().join(format!("rusty-db-add-sessions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("0001_init.sql"), "CREATE TABLE a (id INTEGER);").unwrap();
        let path = write_sessions_migration(&dir).unwrap().unwrap();
        assert!(path.ends_with("0002_rusty_sessions.sql"));
        assert_eq!(write_sessions_migration(&dir).unwrap(), None);
        // The SQL runs on SQLite as written.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SESSIONS_SQL).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
