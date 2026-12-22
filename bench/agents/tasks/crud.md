An inventory: create, list, edit and delete items stored in a SQLite database file inside the project.

An item has a name, a quantity and an optional note. The data must survive a restart of the server. The
database starts empty.

Pages:

- `/items` lists every item, most recently created first. Each item is one element with
  `data-testid="item"` that contains its name, its quantity, its note if it has one, a link `Edit` to `/items/<id>/edit`, and a button
  `Delete`. With no items the page shows the text `No items yet`. A link `New item` goes to `/items/new`.
- `/items/new` has a form with the fields `name`, `quantity` and `note` (these are the `name` attributes) and a
  button `Save`. After a valid submission the browser is on `/items`, which shows the new item.
- `/items/<id>/edit` has the same form, filled with the item's current values. After a valid submission the
  browser is on `/items`, which shows the changed item. For an id that does not exist it answers with status 404.
- `Delete` removes the item at once, without asking for confirmation. The browser is then on `/items`, without that item.

Validation, for both forms. The rules are checked on the server, and the browser must not block the submission
itself (no `required`, `maxlength` or similar constraint may stop it):

- An empty name, or one of only spaces, shows `Name is required`.
- A name longer than 60 characters shows `Name must be at most 60 characters`.
- A quantity that is empty or is not a whole number from 0 to 10000 shows
  `Quantity must be a whole number from 0 to 10000`.
- If several rules fail, every message is shown. Nothing is saved, the form is shown again (at any URL) and the fields keep what was
  typed.

Names and notes may contain any characters, such as `O'Brien <b>& Sons</b>`, and are shown exactly as typed.
