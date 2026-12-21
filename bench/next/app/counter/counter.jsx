"use client";
// The interactive widget: a counter, hydrated in the browser.
import { useState } from "react";

export default function Counter({ start }) {
  const [count, setCount] = useState(start);
  return (
    <div className="counter">
      <button aria-label="Decrement" onClick={() => setCount((n) => n - 1)}>−</button>
      <output>{count}</output>
      <button aria-label="Increment" onClick={() => setCount((n) => n + 1)}>+</button>
    </div>
  );
}
