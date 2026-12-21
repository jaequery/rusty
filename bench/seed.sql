-- The data both benchmark apps read: 100 rows, the same on both sides.
-- bench/harness.mjs loads it into a fresh SQLite file for each app before a run.
CREATE TABLE items (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL,
  price_cents INTEGER NOT NULL,
  stock INTEGER NOT NULL
);

WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100)
INSERT INTO items (id, name, description, price_cents, stock)
SELECT
  i,
  'Item ' || i,
  'A sturdy, well-made thing, number ' || i || ' of 100, with a short description <& escaped>.',
  (i * 1379) % 10000 + 99,
  (i * 7) % 50
FROM n;
