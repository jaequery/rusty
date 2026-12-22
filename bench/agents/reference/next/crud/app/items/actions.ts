"use server";

import { revalidatePath } from "next/cache";
import { redirect } from "next/navigation";
import { db } from "@/lib/items";

export type State = { errors: string[]; values: { name: string; quantity: string; note: string } };

export async function save(id: number | null, _: State, form: FormData): Promise<State> {
  const get = (key: string) => String(form.get(key) ?? "");
  const values = { name: get("name"), quantity: get("quantity"), note: get("note") };
  const name = values.name.trim();
  const quantity = values.quantity.trim();
  const errors = [];
  if (!name) errors.push("Name is required");
  if ([...name].length > 60) errors.push("Name must be at most 60 characters");
  if (!/^\d+$/.test(quantity) || Number(quantity) > 10000) errors.push("Quantity must be a whole number from 0 to 10000");
  if (errors.length) return { errors, values };
  if (id === null) db().prepare("INSERT INTO items (name, quantity, note) VALUES (?, ?, ?)").run(name, Number(quantity), values.note);
  else db().prepare("UPDATE items SET name = ?, quantity = ?, note = ? WHERE id = ?").run(name, Number(quantity), values.note, id);
  revalidatePath("/items");
  redirect("/items");
}

export async function remove(id: number) {
  db().prepare("DELETE FROM items WHERE id = ?").run(id);
  revalidatePath("/items");
  redirect("/items");
}
