"use client";

import { useActionState } from "react";
import { login } from "../actions";

export default function Page() {
  const [error, action] = useActionState(login, "");
  return (
    <main>
      <h1>Welcome</h1>
      <form action={action}>
        {error && <p role="alert">{error}</p>}
        <input name="email" type="email" aria-label="Email" />
        <input name="password" type="password" aria-label="Password" />
        <button>Sign in</button>
      </form>
    </main>
  );
}
