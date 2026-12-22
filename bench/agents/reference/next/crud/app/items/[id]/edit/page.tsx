import { notFound } from "next/navigation";
import { connection } from "next/server";
import { find } from "@/lib/items";
import { ItemForm } from "../../form";

// Every request reads the database: there is nothing to show before that.
export const instant = false;

export default async function Page({ params }: { params: Promise<{ id: string }> }) {
  await connection();
  const item = find((await params).id) ?? notFound();
  return (
    <main>
      <h1>Edit item</h1>
      <ItemForm id={item.id} values={{ name: item.name, quantity: String(item.quantity), note: item.note }} />
    </main>
  );
}
