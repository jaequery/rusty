import Link from "next/link";
import { list } from "@/lib/items";
import { remove } from "./actions";

export const dynamic = "force-dynamic";

export default function Page() {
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
