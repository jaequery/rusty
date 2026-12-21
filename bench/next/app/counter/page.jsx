// `/counter`: a server-rendered page with one interactive widget. It reads no data, so
// Next.js prerenders it at build time (its default).
import Counter from "./counter.jsx";

export const metadata = { title: "Counter" };

export default function Page() {
  return (
    <main>
      <h1>An interactive widget</h1>
      <p>The counter below is rendered on the server and hydrated in the browser.</p>
      <Counter start={0} />
    </main>
  );
}
