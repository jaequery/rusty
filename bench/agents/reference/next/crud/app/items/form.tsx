"use client";

import { useActionState } from "react";
import { save, type State } from "./actions";

export function ItemForm({ id, values }: { id: number | null; values: State["values"] }) {
  const [state, action] = useActionState(save.bind(null, id), { errors: [], values });
  return (
    <form action={action} noValidate>
      {state.errors.map((error) => (
        <p key={error} role="alert">
          {error}
        </p>
      ))}
      <label>
        Name <input name="name" defaultValue={state.values.name} />
      </label>
      <label>
        Quantity <input name="quantity" inputMode="numeric" defaultValue={state.values.quantity} />
      </label>
      <label>
        Note <input name="note" defaultValue={state.values.note} />
      </label>
      <button>Save</button>
    </form>
  );
}
