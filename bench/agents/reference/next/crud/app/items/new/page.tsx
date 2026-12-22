import { ItemForm } from "../form";

export default function Page() {
  return (
    <main>
      <h1>New item</h1>
      <ItemForm id={null} values={{ name: "", quantity: "", note: "" }} />
    </main>
  );
}
