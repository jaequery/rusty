-- Used by `rusty::test::db()` in tests/test_kit.rs.
CREATE TABLE notes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    body TEXT NOT NULL
);
