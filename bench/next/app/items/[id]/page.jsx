// `/items/:id`: a dynamic page that reads one row on every request.
import { notFound } from "next/navigation";
import { get, price } from "../../../lib/db.js";

export const dynamic = "force-dynamic";

export async function generateMetadata({ params }) {
  const { id } = await params;
  return { title: `Item ${id}` };
}

export default async function Page({ params }) {
  const { id } = await params;
  const item = /^\d+$/.test(id) ? get(Number(id)) : undefined;
  if (!item) notFound();
  return (
    <main>
      <h1>{item.name}</h1>
      <p>{item.description}</p>
      <dl>
        <dt>Price</dt><dd>{price(item)}</dd>
        <dt>In stock</dt><dd>{item.stock}</dd>
      </dl>
      <a href="/list">All items</a>
    </main>
  );
}
