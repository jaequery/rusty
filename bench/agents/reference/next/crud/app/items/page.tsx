import Link from "next/link";
import { connection } from "next/server";
import { list } from "@/lib/items";
import { remove } from "./actions";

// Every request reads the database: there is nothing to show before that.
export const instant = false;

export default async function Page() {
  await connection();
  const items = list();
  return (
    <main>
      <h1>Inventory</h1>
      <Link href="/items/new">New item</Link>
      {items.length === 0 && <p>No items yet</p>}
      {items.map((item) => (
        <div key={item.id} data-testid="item">
          <b>{item.name}</b> <span>{item.quantity}</span> <span>{item.note}</span>{" "}
          <Link href={`/items/${item.id}/edit`}>Edit</Link>
          <form action={remove.bind(null, item.id)}>
            <button>Delete</button>
          </form>
        </div>
      ))}
    </main>
  );
}
