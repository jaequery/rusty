-- The schema. Applied once, in name order, and recorded in d1_migrations:
-- natively when the app starts (and by `rusty db migrate`), on the local D1 by
-- `rusty preview --target workers`, and by the host on deploy.
-- Never edit a migration that has shipped: add 0002_*.sql instead.
CREATE TABLE items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  done INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

INSERT INTO items (title) VALUES ('Read AGENTS.md');
INSERT INTO items (title) VALUES ('Add a column in migrations/0002_add_column.sql');
