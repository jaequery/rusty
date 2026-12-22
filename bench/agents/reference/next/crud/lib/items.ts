import { mkdirSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";

export type Item = { id: number; name: string; quantity: number; note: string };

let opened: DatabaseSync | undefined;

/** Opened on first use, not on import: `next build` imports every page. */
export function db(): DatabaseSync {
  if (!opened) {
    mkdirSync("data", { recursive: true });
    opened = new DatabaseSync("data/items.sqlite");
    opened.exec(`CREATE TABLE IF NOT EXISTS items (
      id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, quantity INTEGER NOT NULL, note TEXT NOT NULL)`);
  }
  return opened;
}

export const list = () => db().prepare("SELECT * FROM items ORDER BY id DESC").all() as Item[];
export const find = (id: string) => db().prepare("SELECT * FROM items WHERE id = ?").get(id) as Item | undefined;
