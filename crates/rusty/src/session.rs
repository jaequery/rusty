//! `rusty::session`: per-visitor state kept across requests (feature `sessions`).
//!
//! ```ignore
//! pub async fn page(req: &Request) -> rusty::Result<View> {
//!     let session = req.session().await?;
//!     let visits = session.get::<u64>("visits").unwrap_or(0) + 1;
//!     session.insert("visits", &visits)?;
//!     Ok(view! { <p>"Visits: " {visits}</p> })
//! }
//! ```
//!
//! * The session is loaded on the first `req.session()` of a request and saved
//!   after the page shell or the handler, before the response head is sent. A
//!   session that holds no data sets no cookie and stores nothing.
//! * The cookie is `__Host-rusty-session`: `Secure`, `HttpOnly`, `SameSite=Lax`,
//!   `Path=/`, no `Domain`, so a page on a sibling domain cannot plant one.
//! * Stores (`RUSTY_SESSION_STORE`):
//!   - `cookie` (default): the whole session, encrypted with `RUSTY_SECRET`, in the
//!     cookie. No database; at most about 3 KB of data; `clear()` cannot revoke a
//!     copy someone already stole.
//!   - `db` (feature `db`): a 256-bit random ID in a signed cookie, the data in the
//!     `rusty_sessions` table of [`rusty::db`](crate::db) (SQLite natively, D1 on
//!     Workers). IDs are stored as SHA-256 hashes. Create the table with
//!     `rusty db add-sessions`, then `rusty db migrate`.
//!   - your own: implement [`SessionStore`] and call [`set_store`] at startup.
//! * Expiry: `RUSTY_SESSION_MAX_AGE` seconds after creation (default 30 days) and
//!   `RUSTY_SESSION_IDLE` seconds after the last request (default 7 days; `0`
//!   turns the idle timeout off). An expired session starts again empty.
//! * Call [`Session::regenerate_id`] whenever the visitor's privileges change (sign
//!   in, sign out, role change) so an ID someone learned before is useless, and
//!   [`Session::clear`] to sign out.
//! * Reading the session makes a page personal: the page cache never stores it.
//! * Requests that change the same session at once: the last one to finish wins.

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::app::BoxFuture;
use crate::cookie::{Cookie, Keys};
use crate::error::{Error, Result};
use crate::http::{lock_state, Request, SharedState};
use crate::secret::{config_var, random_token, sha256_hex};

/// The session cookie's name.
pub const COOKIE_NAME: &str = "__Host-rusty-session";

/// The schema the `db` store needs (also what `rusty db add-sessions` writes).
pub const SCHEMA_SQL: &str = "-- Sessions for rusty::session (RUSTY_SESSION_STORE=db).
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

/// The largest `Set-Cookie` value the cookie store writes (browsers keep 4096 bytes
/// per cookie, name and attributes included).
const MAX_COOKIE_VALUE: usize = 3800;
/// How long a session may go without updating `last_seen`, in seconds: reads within
/// this window store nothing.
const TOUCH_EVERY: u64 = 60;
const DEFAULT_MAX_AGE: u64 = 30 * 24 * 60 * 60;
const DEFAULT_IDLE: u64 = 7 * 24 * 60 * 60;

/// One stored session. Times are Unix seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// The values set with [`Session::insert`].
    pub data: Map<String, Value>,
    /// When the session was created.
    pub created_at: u64,
    /// The last request that saved it.
    pub last_seen: u64,
    /// When it expires regardless of activity.
    pub expires_at: u64,
}

#[doc(hidden)]
#[cfg(not(target_arch = "wasm32"))]
pub trait MaybeSendSync: Send + Sync {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send + Sync> MaybeSendSync for T {}
#[doc(hidden)]
#[cfg(target_arch = "wasm32")]
pub trait MaybeSendSync {}
#[cfg(target_arch = "wasm32")]
impl<T> MaybeSendSync for T {}

/// Where sessions live on the server. `key` is the SHA-256 (hex) of the session ID,
/// never the ID itself. Implement it for another backend (KV, Redis) and register
/// it with [`set_store`].
pub trait SessionStore: MaybeSendSync + 'static {
    /// The session stored under `key`, if any (expired ones may be returned; the
    /// caller checks the times).
    fn load<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<Record>>>;
    /// Stores a new session under `key` (a fresh random ID).
    fn insert<'a>(&'a self, key: &'a str, record: &'a Record) -> BoxFuture<'a, Result<()>>;
    /// Replaces the session under `key` only if it still exists, and says whether it
    /// did. Never re-creates a deleted session: a request that loaded it before a
    /// sign-out (`clear`) or `regenerate_id` must not bring it back.
    fn update<'a>(&'a self, key: &'a str, record: &'a Record) -> BoxFuture<'a, Result<bool>>;
    /// Deletes the session under `key` (no error when it does not exist).
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<()>>;
}

#[cfg(not(target_arch = "wasm32"))]
static CUSTOM: std::sync::OnceLock<Arc<dyn SessionStore>> = std::sync::OnceLock::new();
#[cfg(target_arch = "wasm32")]
thread_local! {
    static CUSTOM: std::cell::OnceCell<Arc<dyn SessionStore>> = const { std::cell::OnceCell::new() };
}

/// Uses `store` for every session, instead of `RUSTY_SESSION_STORE`. Call it once,
/// before serving (in `main`, before `rusty::run`). Returns `false` (and keeps the
/// first store) when a store was already set.
pub fn set_store(store: impl SessionStore) -> bool {
    let store: Arc<dyn SessionStore> = Arc::new(store);
    #[cfg(not(target_arch = "wasm32"))]
    return CUSTOM.set(store).is_ok();
    #[cfg(target_arch = "wasm32")]
    return CUSTOM.with(|c| c.set(store).is_ok());
}

fn custom_store() -> Option<Arc<dyn SessionStore>> {
    #[cfg(not(target_arch = "wasm32"))]
    return CUSTOM.get().cloned();
    #[cfg(target_arch = "wasm32")]
    return CUSTOM.with(|c| c.get().cloned());
}

/// The configured store: `None` is the cookie store.
fn configured_store() -> Result<Option<Arc<dyn SessionStore>>> {
    if let Some(store) = custom_store() {
        return Ok(Some(store));
    }
    let kind = config_var("RUSTY_SESSION_STORE").unwrap_or_default();
    match kind.trim().to_ascii_lowercase().as_str() {
        "" | "cookie" => Ok(None),
        #[cfg(feature = "db")]
        "db" => Ok(Some(Arc::new(DbStore))),
        #[cfg(not(feature = "db"))]
        "db" => Err(Error::internal(
            "[RUSTY-E097] session store failed: RUSTY_SESSION_STORE=db needs the `db` feature of rusty",
        )),
        _ => Err(Error::internal(
            "[RUSTY-E097] session store failed: RUSTY_SESSION_STORE must be `cookie` or `db`",
        )),
    }
}

fn seconds(name: &str, default: u64) -> u64 {
    config_var(name)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn now() -> u64 {
    crate::cache::now_us().unwrap_or(0) / 1_000_000
}

/// The loaded session of a request (inside [`crate::http::RequestState`]).
pub(crate) struct State {
    store: Option<Arc<dyn SessionStore>>,
    /// The ID of the stored session this request continues (store mode).
    id: Option<String>,
    /// IDs to delete when saving: regenerated, cleared or expired sessions.
    stale: Vec<String>,
    record: Record,
    /// The request carried a session cookie (valid or not).
    had_cookie: bool,
    /// A stored session was found and is still current.
    existing: bool,
    /// Data changed, or a new ID was asked for.
    dirty: bool,
    idle: u64,
}

impl State {
    fn new_record(&mut self, now: u64, max_age: u64) {
        self.record = Record {
            data: Map::new(),
            created_at: now,
            last_seen: now,
            expires_at: now.saturating_add(max_age),
        };
        self.existing = false;
    }

    fn is_live(&self, record: &Record, now: u64) -> bool {
        now < record.expires_at
            && (self.idle == 0 || now < record.last_seen.saturating_add(self.idle))
    }
}

/// A handle to the request's session. Cheap to clone; every handle of a request
/// sees the same data. Get it with [`Request::session`].
#[derive(Clone)]
pub struct Session {
    state: SharedState,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Session(..)")
    }
}

impl Request {
    /// This request's session, loaded from its cookie (or a new, empty one). Fails
    /// with `RUSTY-E095` without `RUSTY_SECRET` and `RUSTY-E097` when the store
    /// cannot be read. Makes a page render personal (never cached).
    pub async fn session(&self) -> Result<Session> {
        crate::stream::note(|n| n.uncacheable = true);
        self.note_read(|| "uses the session".into());
        let handle = Session {
            state: self.state.clone(),
        };
        if lock_state(&self.state).session.is_some() {
            return Ok(handle);
        }
        let keys = Keys::from_env()?;
        let store = configured_store()?;
        let cookie = self.cookie_untracked(COOKIE_NAME);
        let loaded = load(&keys, store, cookie).await?;
        let mut state = lock_state(&self.state);
        if state.session.is_none() {
            state.session = Some(loaded);
        }
        Ok(handle)
    }
}

async fn load(
    keys: &Keys,
    store: Option<Arc<dyn SessionStore>>,
    cookie: Option<String>,
) -> Result<State> {
    let now = now();
    let max_age = seconds("RUSTY_SESSION_MAX_AGE", DEFAULT_MAX_AGE);
    let mut state = State {
        store,
        id: None,
        stale: Vec::new(),
        record: Record {
            data: Map::new(),
            created_at: now,
            last_seen: now,
            expires_at: now.saturating_add(max_age),
        },
        had_cookie: cookie.is_some(),
        existing: false,
        dirty: false,
        idle: seconds("RUSTY_SESSION_IDLE", DEFAULT_IDLE),
    };
    let Some(cookie) = cookie else {
        return Ok(state);
    };
    match &state.store {
        None => {
            let record = keys
                .decrypt(COOKIE_NAME, &cookie)
                .and_then(|json| serde_json::from_slice::<Record>(&json).ok());
            if let Some(record) = record.filter(|r| state.is_live(r, now)) {
                state.record = record;
                state.existing = true;
            }
        }
        Some(store) => {
            let id = keys
                .verify(COOKIE_NAME, &cookie)
                .filter(|id| id.len() == 43 && id.bytes().all(is_base64url));
            if let Some(id) = id {
                let found = store.load(&sha256_hex(&id)).await.map_err(store_error)?;
                match found {
                    Some(record) if state.is_live(&record, now) => {
                        state.record = record;
                        state.existing = true;
                        state.id = Some(id);
                    }
                    Some(_) => state.stale.push(id),
                    None => {}
                }
            }
        }
    }
    Ok(state)
}

fn is_base64url(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn store_error(err: Error) -> Error {
    if err.message().contains("RUSTY-E097") {
        return err;
    }
    Error::internal(format!(
        "[RUSTY-E097] session store failed: {} (for the db store, run `rusty db add-sessions` then `rusty db migrate`)",
        err.message()
    ))
}

impl Session {
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> Option<T> {
        lock_state(&self.state).session.as_mut().map(f)
    }

    fn change<T>(&self, f: impl FnOnce(&mut State) -> T) -> Result<T> {
        let mut state = lock_state(&self.state);
        if state.sent {
            return Err(Error::internal(
                "[RUSTY-E098] the session was changed after the response head was sent (inside a <Suspense> section?); change it in the page body",
            ));
        }
        match state.session.as_mut() {
            Some(session) => Ok(f(session)),
            None => Err(Error::internal(
                "[RUSTY-E097] session store failed: the session is no longer loaded",
            )),
        }
    }

    /// The value under `key`, if it is set and deserializes into `T`.
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        self.with(|s| s.record.data.get(key).cloned())
            .flatten()
            .and_then(|v| serde_json::from_value(v).ok())
    }

    /// Whether `key` is set.
    pub fn contains(&self, key: &str) -> bool {
        self.with(|s| s.record.data.contains_key(key))
            .unwrap_or(false)
    }

    /// Sets `key` to `value` (anything serde serializes to JSON).
    pub fn insert<T: Serialize + ?Sized>(&self, key: &str, value: &T) -> Result<()> {
        let value = serde_json::to_value(value)
            .map_err(|e| Error::internal(format!("[RUSTY-E097] session store failed: {e}")))?;
        self.change(|s| {
            s.record.data.insert(key.to_string(), value);
            s.dirty = true;
        })
    }

    /// Removes `key`.
    pub fn remove(&self, key: &str) -> Result<()> {
        self.change(|s| {
            if s.record.data.remove(key).is_some() {
                s.dirty = true;
            }
        })
    }

    /// Ends the session (sign out): drops every value, deletes the stored session and
    /// its cookie. Values inserted afterwards start a new session with a new ID.
    pub fn clear(&self) -> Result<()> {
        self.change(|s| {
            if let Some(id) = s.id.take() {
                s.stale.push(id);
            }
            let max_age = s.record.expires_at.saturating_sub(s.record.created_at);
            s.new_record(now(), max_age);
            s.dirty = true;
        })
    }

    /// Keeps the values under a new session ID and invalidates the old one. Call it
    /// when privileges change (sign in, sign out, new role) to prevent session
    /// fixation.
    pub fn regenerate_id(&self) -> Result<()> {
        self.change(|s| {
            if let Some(id) = s.id.take() {
                s.stale.push(id);
            }
            s.dirty = true;
        })
    }

    /// Whether this session was created by this request (no valid cookie came in).
    pub fn is_new(&self) -> bool {
        self.with(|s| !s.existing).unwrap_or(true)
    }
}

/// Saves the request's session, if it was loaded, and returns the cookies to set.
/// Called once per request, right before the response head is built.
pub(crate) async fn commit(state: &SharedState) -> Vec<Cookie> {
    let Some(mut s) = lock_state(state).session.take() else {
        return Vec::new();
    };
    match save(&mut s).await {
        Ok(cookies) => cookies,
        Err(err) => {
            eprintln!("rusty: {}", store_error(err).message());
            Vec::new()
        }
    }
}

async fn save(s: &mut State) -> Result<Vec<Cookie>> {
    let now = now();
    let mut cookies = Vec::new();
    if let Some(store) = &s.store {
        for id in s.stale.drain(..) {
            store.delete(&sha256_hex(&id)).await?;
        }
    }
    if s.record.data.is_empty() {
        // Nothing to keep: drop what is stored, and the cookie if one came in.
        if let (Some(store), Some(id)) = (&s.store, s.id.take()) {
            store.delete(&sha256_hex(&id)).await?;
        }
        if s.had_cookie {
            cookies.push(Cookie::removal(COOKIE_NAME));
        }
        return Ok(cookies);
    }
    let touch = s.existing && now >= s.record.last_seen.saturating_add(TOUCH_EVERY);
    if !s.dirty && !touch {
        return Ok(cookies);
    }
    s.record.last_seen = now;
    let max_age = s.record.expires_at.saturating_sub(now);
    let keys = Keys::from_env()?;
    match &s.store {
        Some(store) => match s.id.clone() {
            Some(id) => {
                // Gone since this request loaded it (signed out or regenerated
                // elsewhere): it stays gone, and so does the cookie.
                if !store.update(&sha256_hex(&id), &s.record).await? {
                    cookies.push(Cookie::removal(COOKIE_NAME));
                }
            }
            None => {
                let id = random_token();
                store.insert(&sha256_hex(&id), &s.record).await?;
                s.id = Some(id.clone());
                let value = keys.sign(COOKIE_NAME, &id);
                cookies.push(Cookie::new(COOKIE_NAME, value).max_age(max_age));
            }
        },
        None => {
            let json = serde_json::to_vec(&s.record)
                .map_err(|e| Error::internal(format!("[RUSTY-E097] session store failed: {e}")))?;
            let value = keys.encrypt(COOKIE_NAME, &json);
            if value.len() > MAX_COOKIE_VALUE {
                return Err(Error::internal(format!(
                    "[RUSTY-E097] session store failed: the session is {} bytes, too large for the cookie store (keep it under about 3 KB, or use RUSTY_SESSION_STORE=db); it was not saved",
                    json.len()
                )));
            }
            cookies.push(Cookie::new(COOKIE_NAME, value).max_age(max_age));
        }
    }
    Ok(cookies)
}

/// The `db` store: the `rusty_sessions` table of [`rusty::db`](crate::db).
#[cfg(feature = "db")]
pub struct DbStore;

#[cfg(feature = "db")]
#[derive(Deserialize)]
struct Row {
    data: String,
    created_at: i64,
    last_seen: i64,
    expires_at: i64,
}

#[cfg(feature = "db")]
fn to_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

#[cfg(feature = "db")]
fn data_json(record: &Record) -> Result<String> {
    serde_json::to_string(&record.data)
        .map_err(|e| Error::internal(format!("[RUSTY-E097] session store failed: {e}")))
}

#[cfg(feature = "db")]
impl SessionStore for DbStore {
    fn load<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<Record>>> {
        Box::pin(async move {
            let db = crate::db::db()?;
            let row: Option<Row> = db
                .query_one(
                    "SELECT data, created_at, last_seen, expires_at FROM rusty_sessions WHERE id = ?1",
                    crate::params![key],
                )
                .await?;
            let Some(row) = row else {
                return Ok(None);
            };
            let Ok(data) = serde_json::from_str(&row.data) else {
                return Ok(None);
            };
            let time = |v: i64| u64::try_from(v).unwrap_or(0);
            Ok(Some(Record {
                data,
                created_at: time(row.created_at),
                last_seen: time(row.last_seen),
                expires_at: time(row.expires_at),
            }))
        })
    }

    fn insert<'a>(&'a self, key: &'a str, record: &'a Record) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let db = crate::db::db()?;
            db.execute(
                "INSERT INTO rusty_sessions (id, data, created_at, last_seen, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                crate::params![
                    key,
                    data_json(record)?,
                    to_i64(record.created_at),
                    to_i64(record.last_seen),
                    to_i64(record.expires_at)
                ],
            )
            .await?;
            // Now and then, drop sessions that expired (keeps the table small).
            if crate::secret::random_bytes::<1>()[0] < 4 {
                db.execute(
                    "DELETE FROM rusty_sessions WHERE expires_at <= ?1",
                    crate::params![to_i64(now())],
                )
                .await?;
            }
            Ok(())
        })
    }

    fn update<'a>(&'a self, key: &'a str, record: &'a Record) -> BoxFuture<'a, Result<bool>> {
        Box::pin(async move {
            let done = crate::db::db()?
                .execute(
                    "UPDATE rusty_sessions SET data = ?2, last_seen = ?3, expires_at = ?4 WHERE id = ?1",
                    crate::params![
                        key,
                        data_json(record)?,
                        to_i64(record.last_seen),
                        to_i64(record.expires_at)
                    ],
                )
                .await?;
            Ok(done.rows_affected > 0)
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            crate::db::db()?
                .execute(
                    "DELETE FROM rusty_sessions WHERE id = ?1",
                    crate::params![key],
                )
                .await?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_migration_matches_the_schema() {
        // `rusty db add-sessions` writes its own copy of the schema.
        assert!(include_str!("../../rusty-cli/src/db.rs").contains(SCHEMA_SQL));
    }
}
