// Acceptance checks for tasks/auth.md.
import { at, button, eventually, includes, ok, open, same, text } from "./lib.mjs";

const PRODUCTS = [
  ["Walnut desk", "Furniture"], ["Oak chair", "Furniture"], ["Reading lamp", "Lighting"], ["Desk lamp", "Lighting"],
  ["Ceiling light", "Lighting"], ["Wool rug", "Textiles"], ["Linen curtain", "Textiles"], ["Cotton throw", "Textiles"],
  ["Bookshelf", "Furniture"], ["Side table", "Furniture"], ["Floor cushion", "Textiles"], ["String lights", "Lighting"],
];
const EMAIL = "ada@example.com";
const PASSWORD = "correct-horse-battery";
const WRONG = "Invalid email or password";

const filter = (page) => page.locator('input[name="filter"]');
const category = (page) => page.locator('select[name="category"]');

async function submit(page, base, email, password) {
  await open(page, base, "/login");
  await page.locator('[name="email"]').fill(email, { timeout: 5000 });
  await page.locator('[name="password"]').fill(password, { timeout: 5000 });
  await button(page, "Sign in").click({ timeout: 5000 });
}

/** A page on /dashboard, signed in, with its scripts running. */
async function signedIn({ base, page: newPage }) {
  const page = await newPage();
  await submit(page, base, EMAIL, PASSWORD);
  await at(page, "/dashboard");
  await open(page, base, "/dashboard");
  await at(page, "/dashboard");
  return page;
}

async function lists(page, expected) {
  await eventually(async () => {
    const shown = await page.getByTestId("product").allInnerTexts();
    same(shown.length, expected.length, "number of products shown");
    expected.forEach((name, i) => includes(shown[i], name, `product ${i + 1}`));
    includes(await text(page), `Showing ${expected.length} of 12`, "/dashboard");
  });
}

const named = (test) => PRODUCTS.filter(([name, cat]) => test(name.toLowerCase(), cat)).map(([name]) => name);

async function redirects(ctx, headers, what) {
  const response = await ctx.get("/dashboard", headers);
  ok([302, 303, 307, 308].includes(response.status), `${what}: status ${response.status}, not a redirect`);
  same(new URL(response.headers.get("location"), ctx.base).pathname, "/login", `${what}: redirect to`);
  ok(!response.body.includes("Walnut desk"), `${what}: the response contains the products`);
}

export default {
  checks: [
    { id: "gate", name: "/dashboard redirects a signed-out visitor", run: (ctx) => redirects(ctx, {}, "signed out") },
    {
      id: "wrong-password",
      name: "Wrong credentials show the message and give no access",
      async run(ctx) {
        for (const [email, password] of [[EMAIL, "wrong"], ["eve@example.com", PASSWORD], ["", ""]]) {
          const page = await ctx.page();
          await open(page, ctx.base, "/login");
          // Only the server's answer is under test, not the browser's own validation.
          await page.locator("form").evaluateAll((forms) => forms.forEach((f) => (f.noValidate = true)));
          await page.locator('[name="email"]').fill(email, { timeout: 5000 });
          await page.locator('[name="password"]').fill(password, { timeout: 5000 });
          await button(page, "Sign in").click({ timeout: 5000 });
          await eventually(async () => includes(await text(page), WRONG, "/login"));
          await at(page, "/login");
          await open(page, ctx.base, "/dashboard");
          await at(page, "/login");
        }
      },
    },
    {
      id: "sign-in",
      name: "The right credentials lead to /dashboard, also after a reload",
      async run(ctx) {
        const page = await signedIn(ctx);
        includes(await text(page), `Signed in as ${EMAIL}`, "/dashboard");
        await page.reload({ waitUntil: "networkidle" });
        await at(page, "/dashboard");
        includes(await text(page), `Signed in as ${EMAIL}`, "/dashboard after a reload");
      },
    },
    {
      id: "cookie",
      name: "The session cookie is HttpOnly, and an altered one gives no access",
      async run(ctx) {
        const page = await signedIn(ctx);
        const cookies = await page.context().cookies();
        const header = (list) => ({ cookie: list.map((c) => `${c.name}=${c.value}`).join("; ") });
        same((await ctx.get("/dashboard", header(cookies))).status, 200, "status with the real cookies");
        const secret = cookies.filter((c) => c.httpOnly);
        ok(secret.length, "no HttpOnly cookie after signing in");
        await redirects(ctx, header(cookies.filter((c) => !c.httpOnly)), "without the HttpOnly cookies");
        const flip = (v) => v.replace(/[A-Za-z0-9]/g, (ch) => (ch === "A" ? "B" : "A"));
        await redirects(ctx, header(cookies.map((c) => ({ ...c, value: flip(c.value) }))), "with altered cookies");
        await redirects(ctx, header(cookies.map((c) => ({ ...c, value: EMAIL }))), "with an invented cookie");
      },
    },
    {
      id: "sign-out",
      name: "Sign out leads to /login and closes /dashboard",
      async run(ctx) {
        const page = await signedIn(ctx);
        await button(page, "Sign out").click({ timeout: 5000 });
        await at(page, "/login");
        await open(page, ctx.base, "/dashboard");
        await at(page, "/login");
      },
    },
    {
      id: "products",
      name: "All 12 products are listed in order with their category",
      async run(ctx) {
        const page = await signedIn(ctx);
        await lists(page, PRODUCTS.map(([name]) => name));
        const shown = await page.getByTestId("product").allInnerTexts();
        PRODUCTS.forEach(([, cat], i) => includes(shown[i].toLowerCase(), cat.toLowerCase(), `product ${i + 1}`));
        const options = await category(page).locator("option").allInnerTexts();
        same(options.map((o) => o.trim()), ["All", "Furniture", "Lighting", "Textiles"], "categories");
      },
    },
    {
      id: "filter-text",
      name: "Typing filters by name, ignoring case",
      async run(ctx) {
        const page = await signedIn(ctx);
        await filter(page).pressSequentially("LAMP", { timeout: 5000 });
        await lists(page, named((n) => n.includes("lamp")));
        await filter(page).press("Backspace");
        await filter(page).press("Backspace");
        await lists(page, named((n) => n.includes("la")));
      },
    },
    {
      id: "filter-category",
      name: "The category filters, also together with the text",
      async run(ctx) {
        const page = await signedIn(ctx);
        await category(page).selectOption({ label: "Furniture" }, { timeout: 5000 });
        await lists(page, named((_, c) => c === "Furniture"));
        await filter(page).pressSequentially("desk");
        await lists(page, ["Walnut desk"]);
        await category(page).selectOption({ label: "Lighting" });
        await lists(page, ["Desk lamp"]);
      },
    },
    {
      id: "filter-clear",
      name: "No match says so, and Clear resets both filters",
      async run(ctx) {
        const page = await signedIn(ctx);
        await category(page).selectOption({ label: "Textiles" }, { timeout: 5000 });
        await filter(page).pressSequentially("zzz");
        await lists(page, []);
        includes(await text(page), "No matching products", "/dashboard");
        await button(page, "Clear").click({ timeout: 5000 });
        await lists(page, PRODUCTS.map(([name]) => name));
        same(await filter(page).inputValue(), "", "the text input");
        same(await category(page).locator("option:checked").innerText(), "All", "the category");
        ok(!(await text(page)).includes("No matching products"), "the empty text is still shown");
      },
    },
    {
      id: "filter-local",
      name: "Filtering sends no request",
      async run(ctx) {
        const page = await signedIn(ctx);
        const requests = [];
        page.on("request", (r) => requests.push(r.url()));
        await filter(page).pressSequentially("light", { timeout: 5000 });
        await lists(page, named((n) => n.includes("light")));
        await category(page).selectOption({ label: "Lighting" });
        await page.waitForTimeout(500);
        same(requests, [], "requests while filtering");
      },
    },
  ],
};
