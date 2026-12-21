// `/list`: 100 rows from SQLite in a table, read on every request.
import { list, price } from "../../lib/db.js";

export const dynamic = "force-dynamic";
export const metadata = { title: "List" };

export default function Page() {
  const items = list();
  return (
    <main>
      <h1>{`${items.length} items`}</h1>
      <table>
        <thead><tr><th>Name</th><th>Description</th><th>Price</th><th>Stock</th></tr></thead>
        <tbody>
          {items.map((item) => (
            <tr key={item.id}>
              <td><a href={`/items/${item.id}`}>{item.name}</a></td>
              <td>{item.description}</td>
              <td>{price(item)}</td>
              <td>{item.stock}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </main>
  );
}
