import { notFound } from "next/navigation";
import { find } from "@/lib/items";
import { ItemForm } from "../../form";

export default async function Page({ params }: { params: Promise<{ id: string }> }) {
  const item = find((await params).id) ?? notFound();
  return (
    <main>
      <h1>Edit item</h1>
      <ItemForm id={item.id} values={{ name: item.name, quantity: String(item.quantity), note: item.note }} />
    </main>
  );
}
