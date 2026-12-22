// POST forms in the client navigation runtime (../src/nav.js), run on a stubbed DOM:
//   node --test crates/rusty/tests/nav.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import vm from "node:vm";

const NAV_JS = readFileSync(new URL("../src/nav.js", import.meta.url), "utf8");
const PAGE = "https://app.test/orders";

/** Loads nav.js into a page holding one POST form; `fetch` answers its requests. */
function load(fetch) {
  const listeners = {};
  const requests = [];
  const events = [];
  let nativeSubmits = 0;

  class HTMLAnchorElement {}
  class HTMLFormElement {
    attributes = new Map([["method", "post"], ["action", "/orders"]]);
    getAttribute(name) { return this.attributes.get(name) ?? null; }
    setAttribute(name, value) { this.attributes.set(name, value); }
    hasAttribute(name) { return this.attributes.has(name); }
    removeAttribute(name) { this.attributes.delete(name); }
    closest() { return null; }
    append() {}
    submit() { nativeSubmits++; }
    dispatchEvent(event) {
      events.push({ type: event.type, detail: event.detail, pending: this.hasAttribute("data-pending") });
      if (event.type === "rusty:action") this.onaction?.();
      return true;
    }
  }
  class FormData {
    *[Symbol.iterator]() { yield ["item", "book"]; }
  }

  const window = {
    HTMLAnchorElement, HTMLFormElement, FormData, URL, URLSearchParams,
    CustomEvent: class { constructor(type, init) { this.type = type; Object.assign(this, init); } },
    document: {
      addEventListener: (type, listener) => { listeners[type] = listener; },
      querySelectorAll: () => [],
      createElement: () => ({}),
    },
    history: { state: null, replaceState() {} },
    location: { href: PAGE, origin: "https://app.test", pathname: "/orders", search: "" },
    navigator: { onLine: true },
    addEventListener() {},
    scrollX: 0,
    scrollY: 0,
    fetch: (url, init) => { requests.push({ url, method: init.method, body: String(init.body) }); return fetch(); },
  };
  window.window = window;
  vm.runInNewContext(NAV_JS, window, { filename: "nav.js" });

  const form = new HTMLFormElement();
  return {
    form, requests, window,
    nativeSubmits: () => nativeSubmits,
    actions: () => events.filter((event) => event.type === "rusty:action"),
    /** One click on the submit button; resolves once nav.js has settled. */
    async click() {
      let prevented = false;
      listeners.submit({ target: form, submitter: null, defaultPrevented: false, preventDefault() { prevented = true; } });
      assert.ok(prevented, "nav.js takes the submission over");
      await new Promise((resolve) => setImmediate(resolve));
    },
  };
}

function assertLost(page, error) {
  assert.deepEqual(page.requests, [{ url: PAGE, method: "POST", body: "item=book" }], "one POST per click");
  assert.equal(page.nativeSubmits(), 0, "no native resubmit");
  assert.ok(!page.form.hasAttribute("aria-busy"));
  assert.ok(!page.form.hasAttribute("data-pending"));
  const actions = page.actions();
  assert.equal(actions.length, 1);
  assert.equal(actions[0].detail.status, 0);
  assert.equal(actions[0].detail.json, null);
  assert.equal(actions[0].detail.error, error);
  assert.equal(actions[0].pending, false, "a listener may submit the form again");
}

test("a lost response is reported, never replayed", async () => {
  const error = new TypeError("Failed to fetch");
  const page = load(() => Promise.reject(error));
  await page.click();
  assertLost(page, error);
});

test("offline is no exception", async () => {
  const error = new TypeError("Failed to fetch");
  const page = load(() => Promise.reject(error));
  page.window.navigator.onLine = false;
  await page.click();
  assertLost(page, error);
});

test("a connection dropped while the page is being read is a lost response", async () => {
  const error = new TypeError("network error");
  const page = load(async () => ({
    status: 200,
    redirected: false,
    headers: new Headers({ "content-type": "text/html; charset=utf-8" }),
    text: () => Promise.reject(error),
  }));
  await page.click();
  assertLost(page, error);
});

test("the form is pending until the answer arrives, and can be sent again after a failure", async () => {
  let fail;
  const page = load(() => new Promise((_, reject) => { fail = reject; }));
  await page.click();
  assert.equal(page.form.getAttribute("aria-busy"), "true");
  await page.click();
  assert.equal(page.requests.length, 1, "a second submit while pending is ignored");
  fail(new TypeError("Failed to fetch"));
  await new Promise((resolve) => setImmediate(resolve));
  await page.click();
  assert.equal(page.requests.length, 2, "the visitor's own retry is sent");
});

test("a retry started by the listener stays pending", async () => {
  let calls = 0;
  const page = load(() => {
    if (++calls > 1) return new Promise(() => {});
    return Promise.resolve({
      status: 200,
      headers: new Headers({ "content-type": "text/html" }),
      text: () => Promise.reject(new TypeError("network error")),
    });
  });
  page.form.onaction = () => page.click();
  await page.click();
  assert.equal(page.requests.length, 2);
  assert.ok(page.form.hasAttribute("data-pending"));
});
