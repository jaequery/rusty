"use client";

import { useState } from "react";

const PRODUCTS = [
  ["Walnut desk", "Furniture"],
  ["Oak chair", "Furniture"],
  ["Reading lamp", "Lighting"],
  ["Desk lamp", "Lighting"],
  ["Ceiling light", "Lighting"],
  ["Wool rug", "Textiles"],
  ["Linen curtain", "Textiles"],
  ["Cotton throw", "Textiles"],
  ["Bookshelf", "Furniture"],
  ["Side table", "Furniture"],
  ["Floor cushion", "Textiles"],
  ["String lights", "Lighting"],
];

export function Products() {
  const [filter, setFilter] = useState("");
  const [category, setCategory] = useState("All");
  const shown = PRODUCTS.filter(
    ([name, cat]) => name.toLowerCase().includes(filter.toLowerCase()) && (category === "All" || category === cat),
  );
  return (
    <section>
      <input name="filter" aria-label="Filter" value={filter} onChange={(e) => setFilter(e.target.value)} />
      <select name="category" aria-label="Category" value={category} onChange={(e) => setCategory(e.target.value)}>
        {["All", "Furniture", "Lighting", "Textiles"].map((c) => (
          <option key={c}>{c}</option>
        ))}
      </select>
      <button type="button" onClick={() => (setFilter(""), setCategory("All"))}>
        Clear
      </button>
      <p>Showing {shown.length} of 12</p>
      {shown.length === 0 && <p>No matching products</p>}
      <ul>
        {shown.map(([name, cat]) => (
          <li key={name} data-testid="product">
            {name} <small>{cat}</small>
          </li>
        ))}
      </ul>
    </section>
  );
}
