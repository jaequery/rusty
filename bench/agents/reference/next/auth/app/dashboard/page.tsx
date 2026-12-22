import { redirect } from "next/navigation";
import { user } from "@/lib/session";
import { logout } from "../actions";
import { Products } from "./products";

export default async function Page() {
  const email = await user();
  if (!email) redirect("/login");
  return (
    <main>
      <p>Signed in as {email}</p>
      <form action={logout}>
        <button>Sign out</button>
      </form>
      <Products />
    </main>
  );
}
