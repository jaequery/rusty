// Acceptance checks for tasks/crud.md. The first check needs the empty database, so order matters;
// every later check creates its own items.
import { at, button, eventually, includes, link, ok, open, same, text } from "./lib.mjs";

const NAME_REQUIRED = "Name is required";
const NAME_LONG = "Name must be at most 60 characters";
const QUANTITY = "Quantity must be a whole number from 0 to 10000";

const field = (page, name) => page.locator(`[name="${name}"]`);
const rows = (page) => page.getByTestId("item");
const row = (page, name) => rows(page).filter({ hasText: name });

async function fill(page, values) {
  for (const [name, value] of Object.entries(values)) await field(page, name).fill(value, { timeout: 5000 });
  await button(page, "Save").click({ timeout: 5000 });
}

async function create(page, base, values) {
  await open(page, base, "/items/new");
  await fill(page, values);
  await at(page, "/items");
  await row(page, values.name).first().waitFor({ timeout: 5000 });
}

async function rejected(page, messages, absent = []) {
  await eventually(async () => {
    const body = await text(page);
    for (const m of messages) includes(body, m, "the form after an invalid submission");
    for (const m of absent) ok(!body.includes(m), `unexpected message ${JSON.stringify(m)}`);
  });
}

async function editor(page, base, name) {
  await open(page, base, "/items");
  await link(row(page, name), "Edit").click({ timeout: 5000 });
  await page.waitForURL(/\/items\/[^/]+\/edit\/?$/, { timeout: 5000 });
  await field(page, "name").waitFor({ timeout: 5000 });
  await page.waitForLoadState("networkidle");
  await page.waitForTimeout(300);
}

export default {
  checks: [
    {
      id: "empty",
      name: "The empty list says so and links to the form",
      async run({ base, page: newPage }) {
        const page = await newPage();
        same((await open(page, base, "/items")).status(), 200, "status of /items");
        includes(await text(page), "No items yet", "/items");
        await link(page, "New item").click({ timeout: 5000 });
        await at(page, "/items/new");
      },
    },
    {
      id: "create",
      name: "A valid item is saved and listed",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await create(page, base, { name: "Brass hinge", quantity: "42", note: "Drawer three" });
        const shown = await row(page, "Brass hinge").innerText();
        includes(shown, "42", "the item");
        includes(shown, "Drawer three", "the item");
        ok(!(await text(page)).includes("No items yet"), "the empty text is still shown");
      },
    },
    {
      id: "order",
      name: "The newest item is first",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await create(page, base, { name: "Older crate", quantity: "0" });
        await create(page, base, { name: "Newer crate", quantity: "10000" });
        await open(page, base, "/items");
        const names = await rows(page).allInnerTexts();
        const [older, newer] = ["Older crate", "Newer crate"].map((n) => names.findIndex((t) => t.includes(n)));
        ok(newer === 0 && older === 1, `Newer crate is at ${newer}, Older crate at ${older}`);
      },
    },
    {
      id: "required",
      name: "Empty fields show both messages",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await open(page, base, "/items/new");
        await fill(page, { name: "   ", quantity: "" });
        await rejected(page, [NAME_REQUIRED, QUANTITY], [NAME_LONG]);
      },
    },
    {
      id: "name-length",
      name: "61 characters are too many, 60 are not",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await open(page, base, "/items/new");
        await fill(page, { name: "x".repeat(61), quantity: "1" });
        await rejected(page, [NAME_LONG], [NAME_REQUIRED, QUANTITY]);
        await create(page, base, { name: "y".repeat(60), quantity: "1" });
      },
    },
    {
      id: "quantity",
      name: "Quantities that are not whole numbers from 0 to 10000 are refused",
      async run({ base, page: newPage }) {
        for (const quantity of ["-1", "10001", "2.5", "abc"]) {
          const page = await newPage();
          await open(page, base, "/items/new");
          // <input type="number"> takes no letters: the browser then sends an empty value.
          const numeric = (await field(page, "quantity").getAttribute("type", { timeout: 5000 })) === "number";
          await fill(page, { name: "Bad quantity", quantity: numeric && quantity === "abc" ? "" : quantity });
          await rejected(page, [QUANTITY], [NAME_REQUIRED]);
        }
      },
    },
    {
      id: "keeps-input",
      name: "A refused form keeps what was typed and saves nothing",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await open(page, base, "/items/new");
        await fill(page, { name: "Kept name", quantity: "10001", note: "Kept note" });
        await rejected(page, [QUANTITY]);
        same(await field(page, "name").inputValue(), "Kept name", "name");
        same(await field(page, "quantity").inputValue(), "10001", "quantity");
        same(await field(page, "note").inputValue(), "Kept note", "note");
        await open(page, base, "/items");
        same(await row(page, "Kept name").count(), 0, "items saved");
      },
    },
    {
      id: "edit",
      name: "Editing starts from the current values and saves the new ones",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await create(page, base, { name: "Tin of screws", quantity: "7", note: "M4" });
        await editor(page, base, "Tin of screws");
        same(await field(page, "name").inputValue(), "Tin of screws", "name");
        same(await field(page, "quantity").inputValue(), "7", "quantity");
        same(await field(page, "note").inputValue(), "M4", "note");
        await fill(page, { name: "Tin of bolts", quantity: "8", note: "M5" });
        await at(page, "/items");
        await row(page, "Tin of bolts").waitFor({ timeout: 5000 });
        includes(await row(page, "Tin of bolts").innerText(), "M5", "the item");
        same(await row(page, "Tin of screws").count(), 0, "items with the old name");
      },
    },
    {
      id: "edit-validation",
      name: "The edit form is validated too, and changes nothing when refused",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await create(page, base, { name: "Steady item", quantity: "5" });
        await editor(page, base, "Steady item");
        await fill(page, { name: "", quantity: "9.9" });
        await rejected(page, [NAME_REQUIRED, QUANTITY]);
        await open(page, base, "/items");
        includes(await row(page, "Steady item").innerText(), "5", "the item");
      },
    },
    {
      id: "edit-missing",
      name: "Editing an unknown item is a 404",
      async run({ get }) {
        same((await get("/items/999999/edit")).status, 404, "status");
      },
    },
    {
      id: "delete",
      name: "Delete removes that item only",
      async run({ base, page: newPage }) {
        const page = await newPage();
        await create(page, base, { name: "Goes away", quantity: "1" });
        await create(page, base, { name: "Stays here", quantity: "1" });
        await open(page, base, "/items");
        await button(row(page, "Goes away"), "Delete").click({ timeout: 5000 });
        await eventually(async () => same(await row(page, "Goes away").count(), 0, "deleted items shown"));
        await at(page, "/items");
        await open(page, base, "/items");
        same(await row(page, "Goes away").count(), 0, "deleted items after a reload");
        same(await row(page, "Stays here").count(), 1, "other items");
      },
    },
    {
      id: "special-characters",
      name: "Quotes and HTML are stored and shown as typed",
      async run({ base, page: newPage }) {
        const page = await newPage();
        const name = "O'Brien <b>& Sons</b>";
        await create(page, base, { name, quantity: "3", note: `"; DROP TABLE items; --` });
        await open(page, base, "/items");
        const shown = await row(page, "O'Brien").innerText();
        includes(shown, name, "the item");
        includes(shown, `"; DROP TABLE items; --`, "the item");
      },
    },
    {
      id: "restart",
      name: "Items survive a restart of the server",
      async run({ base, page: newPage, restart }) {
        await create(await newPage(), base, { name: "Survivor", quantity: "11" });
        await restart();
        const page = await newPage();
        await open(page, base, "/items");
        same(await row(page, "Survivor").count(), 1, "the item after a restart");
      },
    },
  ],
};
