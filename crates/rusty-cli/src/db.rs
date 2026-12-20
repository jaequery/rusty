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
