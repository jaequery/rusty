//! `rusty::db`: one async SQL API over SQLite (feature `db`).
//!
//! * Natively it opens a SQLite file with rusqlite: `RUSTY_DB` if set, else
//!   `.rusty/db.sqlite`, both relative to the project root (`RUSTY_ROOT`, set by
//!   `rusty dev` and `rusty start`; else the current directory).
//! * On Cloudflare Workers (`rusty build --target workers`) it uses the D1
//!   database bound as `DB` (`env.DB`), which Fredrin hosting provides.
//!
//! The schema lives in plain SQL files in `migrations/` (`0001_init.sql`, …),
//! applied natively when the app starts ([`migrate`], from `rusty::run`) and by
//! `rusty db migrate`, by `rusty preview --target workers` locally, and by the
//! host on deploy. All of them record applied files in `d1_migrations`.
//!
//! ```ignore
//! use rusty::db::{db, params};
//!
//! #[derive(serde::Deserialize, serde::Serialize)]
//! struct Note { id: i64, body: String }
//!
//! let db = db()?;
//! db.execute("INSERT INTO notes (body) VALUES (?1)", params![body]).await?;
//! let notes: Vec<Note> = db.query("SELECT id, body FROM notes ORDER BY id", params![]).await?;
//! ```
//!
//! Rows are deserialized with serde from a JSON object of column name → value,
//! so `T` can be a struct, `serde_json::Value` or a map. Integers come back as
//! numbers, text as strings, `NULL` as `null` and blobs as arrays of bytes.
//! Floats with no fractional part (`3.0`) come back as integers on both
//! backends, because D1 hands values over as JavaScript numbers.
//!
//! Natively a query runs on the request's thread while it holds the
//! connection: keep queries short (SQLite answers indexed queries in microseconds).

use serde::de::DeserializeOwned;

use crate::error::{Error, Result};

#[cfg(all(target_arch = "wasm32", not(feature = "workers")))]
compile_error!("rusty: feature `db` on wasm32 needs feature `workers` (D1)");

/// A value bound to a `?` / `?N` placeholder. Build them with [`params!`](crate::params).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// SQL `NULL`.
    Null,
    /// A 64-bit integer. On D1 it travels as a JavaScript number (exact up to 2^53).
    Integer(i64),
    /// A float.
    Real(f64),
    /// UTF-8 text.
    Text(String),
    /// Bytes.
    Blob(Vec<u8>),
}

macro_rules! value_from {
    ($variant:ident: $($t:ty),*) => {$(
        impl From<$t> for Value {
            fn from(v: $t) -> Self {
                Value::$variant(v.into())
            }
        }
    )*};
}
value_from!(Integer: i64, i32, i16, i8, u32, u16, u8);
value_from!(Real: f64, f32);
value_from!(Text: String, &str, &String);
value_from!(Blob: Vec<u8>, &[u8]);

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Integer(v as i64)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(v: Option<T>) -> Self {
        v.map_or(Value::Null, Into::into)
    }
}

/// Bind parameters for a query: `params![name, 3, Some(1.5)]`, or `params![]` for none.
#[macro_export]
macro_rules! params {
    () => {
        &[] as &[$crate::db::Value]
    };
    ($($value:expr),+ $(,)?) => {
        &[$($crate::db::Value::from($value)),+][..]
    };
}

pub use crate::params;

/// What [`Db::execute`] changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Executed {
    /// Rows inserted, updated or deleted.
    pub rows_affected: u64,
    /// For an `INSERT` (or `REPLACE`) that inserted rows: the rowid of the last one.
    pub last_insert_id: Option<i64>,
}

/// A handle to the app's database. Cheap to clone. Get one with [`db()`].
#[derive(Clone)]
pub struct Db {
    #[cfg(not(target_arch = "wasm32"))]
    conn: std::sync::Arc<std::sync::Mutex<rusqlite::Connection>>,
}

/// The app's database: SQLite natively, D1 (`env.DB`) on Workers.
///
/// Fails with `RUSTY-E087` when the database cannot be opened (natively) or the
/// `DB` binding is missing (on Workers).
pub fn db() -> Result<Db> {
    #[cfg(all(feature = "test", not(target_arch = "wasm32")))]
    if let Some(db) = testing::current() {
        return Ok(db);
    }
    backend::open()
}

/// The per-test databases of `rusty::test::db()`: while one is alive, [`db`] on its thread
/// returns it instead of the app's database file.
#[cfg(all(feature = "test", not(target_arch = "wasm32")))]
pub(crate) mod testing {
    use std::cell::RefCell;

    use super::Db;
    use crate::error::Result;

    thread_local! {
        static STACK: RefCell<Vec<Db>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn current() -> Option<Db> {
        STACK.with(|s| s.borrow().last().cloned())
    }

    /// A fresh in-memory SQLite database with the `.sql` files of `dir` applied, installed
    /// for this thread until [`pop`].
    pub(crate) fn push(dir: &std::path::Path) -> Result<Db> {
        let db = super::backend::open_memory()?;
        super::backend::migrate(&db, dir)?;
        STACK.with(|s| s.borrow_mut().push(db.clone()));
        Ok(db)
    }

    pub(crate) fn pop(db: &Db) {
        STACK.with(|s| {
            let mut stack = s.borrow_mut();
            if let Some(i) = stack.iter().rposition(|d| d.same(db)) {
                stack.remove(i);
            }
        });
    }
}

impl Db {
    #[cfg(all(feature = "test", not(target_arch = "wasm32")))]
    pub(crate) fn same(&self, other: &Db) -> bool {
        std::sync::Arc::ptr_eq(&self.conn, &other.conn)
    }

    /// Runs a query and deserializes every row into `T`.
    pub async fn query<T: DeserializeOwned>(&self, sql: &str, params: &[Value]) -> Result<Vec<T>> {
        let rows = backend::query(self, sql, params).await?;
        rows.into_iter().map(|row| from_row(sql, row)).collect()
    }

    /// Runs a query and deserializes its first row, if any.
    pub async fn query_one<T: DeserializeOwned>(
        &self,
        sql: &str,
        params: &[Value],
    ) -> Result<Option<T>> {
        let rows = backend::query(self, sql, params).await?;
        rows.into_iter()
            .next()
            .map(|row| from_row(sql, row))
            .transpose()
    }

    /// Runs one `INSERT`, `UPDATE`, `DELETE` or DDL statement.
    pub async fn execute(&self, sql: &str, params: &[Value]) -> Result<Executed> {
        backend::execute(self, sql, params).await
    }

    /// Runs several `;`-separated statements without parameters (schema setup).
    /// Prefer files in `migrations/` for schema changes.
    pub async fn execute_batch(&self, sql: &str) -> Result<()> {
        backend::execute_batch(self, sql).await
    }
}

/// Applies the `*.sql` files in `dir` that are not yet recorded in `d1_migrations`,
/// in name order, each in its own transaction, and returns their names. Native only:
/// on Workers the host (or wrangler) applies migrations to D1.
///
/// `rusty::run` calls it with `<root>/migrations` before listening, unless
/// `RUSTY_MIGRATE=0`. A missing directory applies nothing. Fails with `RUSTY-E089`
/// naming the file; nothing from that file is applied.
#[cfg(not(target_arch = "wasm32"))]
pub fn migrate(dir: &std::path::Path) -> Result<Vec<String>> {
    backend::migrate(&db()?, dir)
}

fn from_row<T: DeserializeOwned>(sql: &str, row: serde_json::Value) -> Result<T> {
    serde_json::from_value(row).map_err(|e| {
        Error::internal(format!(
            "[RUSTY-E088] a row from `{}` does not match the requested type: {e}",
            short(sql)
        ))
    })
}

fn query_error(sql: &str, err: impl std::fmt::Display) -> Error {
    Error::internal(format!(
        "[RUSTY-E086] database query failed: {err} (in `{}`)",
        short(sql)
    ))
}

/// A float as JSON: integral values within 2^53 become integers, as they do on D1.
fn number(f: f64) -> serde_json::Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_992.0 {
        serde_json::Value::from(f as i64)
    } else {
        serde_json::Number::from_f64(f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null)
    }
}

/// Whether `sql` inserts rows (so `last_insert_id` means something).
fn is_insert(sql: &str) -> bool {
    let first = sql.split_whitespace().next().unwrap_or("");
    first.eq_ignore_ascii_case("insert") || first.eq_ignore_ascii_case("replace")
}

fn short(sql: &str) -> String {
    let one_line = sql.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() > 80 {
        let cut: String = one_line.chars().take(77).collect();
        format!("{cut}...")
    } else {
        one_line
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, OnceLock};

    use rusqlite::types::ValueRef;
    use rusqlite::{params_from_iter, Connection};

    use super::{query_error, Db, Executed, Value};
    use crate::error::{Error, Result};

    fn sql_value(value: &Value) -> ValueRef<'_> {
        match value {
            Value::Null => ValueRef::Null,
            Value::Integer(i) => ValueRef::Integer(*i),
            Value::Real(f) => ValueRef::Real(*f),
            Value::Text(s) => ValueRef::Text(s.as_bytes()),
            Value::Blob(b) => ValueRef::Blob(b),
        }
    }

    /// `RUSTY_DB` (relative paths resolve against the project root, like
    /// `rusty db migrate`), else `.rusty/db.sqlite` in the project root. The root is
    /// `RUSTY_ROOT` (set by `rusty dev` and `rusty start`), else the current directory.
    pub(super) fn path() -> PathBuf {
        let root = std::env::var_os("RUSTY_ROOT")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        match std::env::var_os("RUSTY_DB").filter(|p| !p.is_empty()) {
            Some(p) => root.join(p),
            None => root.join(".rusty").join("db.sqlite"),
        }
    }

    type Shared = Arc<Mutex<Connection>>;
    static CONN: OnceLock<std::result::Result<Shared, String>> = OnceLock::new();

    pub(super) fn open() -> Result<Db> {
        let conn = CONN.get_or_init(|| {
            let path = path();
            let opened = (|| {
                if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                let conn = Connection::open(&path).map_err(|e| e.to_string())?;
                conn.busy_timeout(std::time::Duration::from_secs(5))
                    .map_err(|e| e.to_string())?;
                conn.execute_batch("PRAGMA foreign_keys = ON;")
                    .map_err(|e| e.to_string())?;
                Ok::<_, String>(conn)
            })();
            opened
                .map(|c| Arc::new(Mutex::new(c)))
                .map_err(|e| format!("cannot open {}: {e}", path.display()))
        });
        match conn {
            Ok(conn) => Ok(Db { conn: conn.clone() }),
            Err(e) => Err(Error::internal(format!(
                "[RUSTY-E087] database unavailable: {e}"
            ))),
        }
    }

    #[cfg(feature = "test")]
    pub(super) fn open_memory() -> Result<Db> {
        let conn = Connection::open_in_memory()
            .and_then(|c| c.execute_batch("PRAGMA foreign_keys = ON;").map(|_| c))
            .map_err(|e| Error::internal(format!("[RUSTY-E087] database unavailable: {e}")))?;
        Ok(Db {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub(super) fn migrate(db: &Db, dir: &std::path::Path) -> Result<Vec<String>> {
        let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
            Ok(entries) => entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "sql"))
                .collect(),
            Err(_) => return Ok(Vec::new()),
        };
        files.sort();
        with_conn(db, |conn| {
            let open_err = |e: rusqlite::Error| {
                Error::internal(format!("[RUSTY-E087] database unavailable: {e}"))
            };
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS d1_migrations (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT UNIQUE,
                    applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP NOT NULL
                );",
            )
            .map_err(open_err)?;
            let mut applied = Vec::new();
            for file in files {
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
                    continue;
                }
                let fail = |e: &dyn std::fmt::Display| {
                    Error::internal(format!(
                        "[RUSTY-E089] migration migrations/{name} failed, nothing from it was applied: {e}"
                    ))
                };
                let sql = std::fs::read_to_string(&file).map_err(|e| fail(&e))?;
                let tx = conn.unchecked_transaction().map_err(|e| fail(&e))?;
                tx.execute_batch(&sql).map_err(|e| fail(&e))?;
                tx.execute("INSERT INTO d1_migrations (name) VALUES (?1)", [&name])
                    .map_err(|e| fail(&e))?;
                tx.commit().map_err(|e| fail(&e))?;
                applied.push(name);
            }
            Ok(applied)
        })
    }

    fn with_conn<T>(db: &Db, f: impl FnOnce(&Connection) -> T) -> T {
        let guard = db.conn.lock().unwrap_or_else(|p| p.into_inner());
        f(&guard)
    }

    fn cell(value: ValueRef<'_>) -> serde_json::Value {
        match value {
            ValueRef::Null => serde_json::Value::Null,
            ValueRef::Integer(i) => i.into(),
            ValueRef::Real(f) => super::number(f),
            ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned().into(),
            ValueRef::Blob(b) => b.iter().map(|&x| serde_json::Value::from(x)).collect(),
        }
    }

    fn query_sync(
        conn: &Connection,
        sql: &str,
        params: &[Value],
    ) -> rusqlite::Result<Vec<serde_json::Value>> {
        let mut stmt = conn.prepare(sql)?;
        let names: Vec<String> = stmt.column_names().map(str::to_string).collect();
        let mut rows = stmt.query(params_from_iter(params.iter().map(sql_value)))?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let mut map = serde_json::Map::with_capacity(names.len());
            for (i, name) in names.iter().enumerate() {
                map.insert(name.clone(), cell(row.get_ref(i)?));
            }
            out.push(serde_json::Value::Object(map));
        }
        Ok(out)
    }

    pub(super) async fn query(
        db: &Db,
        sql: &str,
        params: &[Value],
    ) -> Result<Vec<serde_json::Value>> {
        with_conn(db, |conn| query_sync(conn, sql, params)).map_err(|e| query_error(sql, e))
    }

    pub(super) async fn execute(db: &Db, sql: &str, params: &[Value]) -> Result<Executed> {
        with_conn(db, |conn| {
            let changed = conn.execute(sql, params_from_iter(params.iter().map(sql_value)))?;
            let id = conn.last_insert_rowid();
            Ok(Executed {
                rows_affected: changed as u64,
                last_insert_id: (changed > 0 && id != 0 && super::is_insert(sql)).then_some(id),
            })
        })
        .map_err(|e: rusqlite::Error| query_error(sql, e))
    }

    pub(super) async fn execute_batch(db: &Db, sql: &str) -> Result<()> {
        with_conn(db, |conn| conn.execute_batch(sql)).map_err(|e| query_error(sql, e))
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
    use worker::wasm_bindgen::JsValue;

    use super::{query_error, Db, Executed, Value};
    use crate::error::{Error, Result};

    pub(super) fn open() -> Result<Db> {
        d1().map(|_| Db {})
    }

    fn d1() -> Result<worker::D1Database> {
        let env = crate::workers::env().ok_or_else(|| {
            Error::internal(
                "[RUSTY-E087] database unavailable: rusty::db is only usable while the Worker handles a request",
            )
        })?;
        env.d1("DB").map_err(|e| {
            Error::internal(format!(
                "[RUSTY-E087] database unavailable: no D1 binding named `DB` ({e}). Add it to wrangler.jsonc under `d1_databases`"
            ))
        })
    }

    fn js(value: &Value) -> JsValue {
        match value {
            Value::Null => JsValue::NULL,
            Value::Integer(i) => JsValue::from_f64(*i as f64),
            Value::Real(f) => JsValue::from_f64(*f),
            Value::Text(s) => JsValue::from_str(s),
            Value::Blob(b) => worker::js_sys::Uint8Array::from(b.as_slice()).into(),
        }
    }

    fn statement(sql: &str, params: &[Value]) -> Result<worker::D1PreparedStatement> {
        let args: Vec<JsValue> = params.iter().map(js).collect();
        d1()?
            .prepare(sql)
            .bind(&args)
            .map_err(|e| query_error(sql, e))
    }

    /// One D1 cell as JSON. D1 hands over numbers, strings, `null` and, for blobs,
    /// an `ArrayBuffer` that serde-wasm-bindgen passes on as bytes, which
    /// `serde_json::Value` cannot take, so blobs become arrays of bytes here.
    struct Cell(serde_json::Value);

    impl<'de> Deserialize<'de> for Cell {
        fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
            d.deserialize_any(CellVisitor)
        }
    }

    struct CellVisitor;

    impl<'de> Visitor<'de> for CellVisitor {
        type Value = Cell;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a D1 value")
        }
        fn visit_unit<E>(self) -> std::result::Result<Cell, E> {
            Ok(Cell(serde_json::Value::Null))
        }
        fn visit_none<E>(self) -> std::result::Result<Cell, E> {
            Ok(Cell(serde_json::Value::Null))
        }
        fn visit_some<D: Deserializer<'de>>(self, d: D) -> std::result::Result<Cell, D::Error> {
            Cell::deserialize(d)
        }
        fn visit_bool<E>(self, v: bool) -> std::result::Result<Cell, E> {
            Ok(Cell(v.into()))
        }
        fn visit_i64<E>(self, v: i64) -> std::result::Result<Cell, E> {
            Ok(Cell(v.into()))
        }
        fn visit_u64<E>(self, v: u64) -> std::result::Result<Cell, E> {
            Ok(Cell(v.into()))
        }
        fn visit_f64<E>(self, v: f64) -> std::result::Result<Cell, E> {
            Ok(Cell(super::number(v)))
        }
        fn visit_str<E>(self, v: &str) -> std::result::Result<Cell, E> {
            Ok(Cell(v.into()))
        }
        fn visit_string<E>(self, v: String) -> std::result::Result<Cell, E> {
            Ok(Cell(v.into()))
        }
        fn visit_bytes<E>(self, v: &[u8]) -> std::result::Result<Cell, E> {
            Ok(Cell(
                v.iter().map(|&b| serde_json::Value::from(b)).collect(),
            ))
        }
        fn visit_byte_buf<E>(self, v: Vec<u8>) -> std::result::Result<Cell, E> {
            Ok(Cell(v.into_iter().map(serde_json::Value::from).collect()))
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<Cell, A::Error> {
            let mut items = Vec::new();
            while let Some(Cell(item)) = seq.next_element()? {
                items.push(item);
            }
            Ok(Cell(serde_json::Value::Array(items)))
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Cell, A::Error> {
            let mut out = serde_json::Map::new();
            while let Some((key, Cell(value))) = map.next_entry::<String, Cell>()? {
                out.insert(key, value);
            }
            Ok(Cell(serde_json::Value::Object(out)))
        }
    }

    pub(super) async fn query(
        _db: &Db,
        sql: &str,
        params: &[Value],
    ) -> Result<Vec<serde_json::Value>> {
        let result = statement(sql, params)?
            .all()
            .await
            .map_err(|e| query_error(sql, e))?;
        let rows: Vec<Cell> = result.results().map_err(|e| query_error(sql, e))?;
        Ok(rows.into_iter().map(|Cell(row)| row).collect())
    }

    pub(super) async fn execute(_db: &Db, sql: &str, params: &[Value]) -> Result<Executed> {
        let result = statement(sql, params)?
            .run()
            .await
            .map_err(|e| query_error(sql, e))?;
        let meta = result.meta().map_err(|e| query_error(sql, e))?;
        let changes = meta.as_ref().and_then(|m| m.changes).unwrap_or(0) as u64;
        let id = meta.and_then(|m| m.last_row_id).filter(|&id| id != 0);
        Ok(Executed {
            rows_affected: changes,
            last_insert_id: id.filter(|_| changes > 0 && super::is_insert(sql)),
        })
    }

    pub(super) async fn execute_batch(_db: &Db, sql: &str) -> Result<()> {
        d1()?.exec(sql).await.map_err(|e| query_error(sql, e))?;
        Ok(())
    }
}
