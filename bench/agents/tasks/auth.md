A small signed-in area with an interactive product list.

There is one account: email `ada@example.com`, password `correct-horse-battery`. No registration is needed.

Pages:

- `/login` has a form with the fields `email` and `password` (these are the `name` attributes) and a button
  `Sign in`. With the right credentials the browser ends up on `/dashboard`. With wrong ones it stays signed out and
  sees `/login` with the text `Invalid email or password`.
- `/dashboard` is only for signed-in visitors. Anyone else is redirected to `/login` with an HTTP redirect
  (status 302, 303, 307 or 308). It shows the text `Signed in as ada@example.com`, a button `Sign out` and the product list.
- `Sign out` ends the session and leads to `/login`. After that `/dashboard` redirects again.

The session is kept in a cookie that is `HttpOnly`. It survives a page reload. A cookie whose value was invented or altered
must not give access.

The product list on `/dashboard` shows these 12 products, in this order:

| Name | Category |
|---|---|
| Walnut desk | Furniture |
| Oak chair | Furniture |
| Reading lamp | Lighting |
| Desk lamp | Lighting |
| Ceiling light | Lighting |
| Wool rug | Textiles |
| Linen curtain | Textiles |
| Cotton throw | Textiles |
| Bookshelf | Furniture |
| Side table | Furniture |
| Floor cushion | Textiles |
| String lights | Lighting |

- Each product is one element with `data-testid="product"` that contains its name and its category.
- A text input with `name="filter"` keeps only the products whose name contains the typed text, ignoring
  case. The list updates while typing.
- A `<select name="category">` has the options `All`, `Furniture`, `Lighting` and `Textiles`, with `All` selected at
  first. It keeps only the products of that category. Both filters apply together.
- The page shows `Showing <n> of 12`, with the number of products listed now, for example `Showing 12 of 12`.
- When nothing matches, the text `No matching products` is shown.
- A button `Clear` empties the text input and sets the category back to `All`.
- Filtering happens in the browser: it neither reloads the page nor sends any request.
