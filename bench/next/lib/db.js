// The `items` table (bench/seed.sql), read with Node's built-in SQLite (node:sqlite).
// bench/harness.mjs seeds the file and passes its path in BENCH_DB.
import { DatabaseSync } from "node:sqlite";

let db;
function open() {
  db ??= new DatabaseSync(process.env.BENCH_DB ?? "bench.sqlite", { readOnly: true });
  return db;
}

const COLUMNS = "id, name, description, price_cents, stock";

export function list() {
  return open().prepare(`SELECT ${COLUMNS} FROM items ORDER BY id`).all();
}

export function get(id) {
  return open().prepare(`SELECT ${COLUMNS} FROM items WHERE id = ?`).get(id);
}

export function price(item) {
  return `$${Math.floor(item.price_cents / 100)}.${String(item.price_cents % 100).padStart(2, "0")}`;
}
