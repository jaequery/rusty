// Helpers for the acceptance checks. A check is { id, name, run(ctx) }; it fails by throwing.
// ctx: base (the app's URL), page() (a new page in a fresh browser context), get(path)
// (an HTTP request that follows nothing), restart() (stop and start the server again).

export class Failed extends Error {}

export function ok(value, message) {
  if (!value) throw new Failed(message);
}

export function same(actual, expected, what) {
  const [a, e] = [JSON.stringify(actual), JSON.stringify(expected)];
  ok(a === e, `${what}: expected ${e}, got ${a?.slice(0, 300)}`);
}

/** Ignores case: CSS may show text in capitals, and that is a matter of design. */
export function includes(text, part, what) {
  ok((text ?? "").toLowerCase().includes(part.toLowerCase()), `${what}: ${JSON.stringify(part)} is not in ${JSON.stringify((text ?? "").slice(0, 300))}`);
}

/** Waits until `test` returns without throwing; its last error is the failure. */
export async function eventually(test, ms = 5000) {
  const deadline = Date.now() + ms;
  for (;;) {
    try {
      return await test();
    } catch (error) {
      if (Date.now() > deadline) throw error;
      await new Promise((r) => setTimeout(r, 50));
    }
  }
}

export const path = (page) => new URL(page.url()).pathname.replace(/(.)\/$/, "$1");

export const at = (page, expected) => eventually(() => same(path(page), expected, "URL of the browser"));

/** The visible text of the page, with runs of white space as one space. */
export const text = async (page) => (await page.locator("body").innerText()).replace(/\s+/g, " ");

/** `name` as a button, submit input or link styled as one. */
export const button = (scope, name) => scope.getByRole("button", { name, exact: true });
export const link = (scope, name) => scope.getByRole("link", { name, exact: true });

/** Opens a path and lets its scripts settle, so typing is not lost to hydration. */
export async function open(page, base, url) {
  const response = await page.goto(base + url, { waitUntil: "networkidle" });
  await page.waitForTimeout(300);
  return response;
}
