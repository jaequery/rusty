// Run with Node, playwright-core and Chrome installed. No server required.
const { chromium } = require("playwright-core");
const assert = require("node:assert/strict");
const path = require("node:path");
const test = require("node:test");

test("a later navigation wins over a pending form submission", async (t) => {
  const browser = await chromium.launch({ channel: "chrome" });
  t.after(() => browser.close());
  for (const scenario of ["html", "redirect", "external", "network failure", "no navigation"]) {
    await t.test(scenario, async (t) => {
      const page = await browser.newPage({ reducedMotion: "reduce" });
      t.after(() => page.close());
      await page.route("https://example.test/**", (route) =>
        route.fulfill({ contentType: "text/html", body: '<form method="post"></form>' }));
      await page.goto("https://example.test/");
      await page.addScriptTag({ path: path.join(__dirname, "../crates/rusty/src/nav.js"), type: "module" });
      await page.waitForFunction(() => window.rusty);
      const result = await page.evaluate(async (scenario) => {
        const form = document.querySelector("form");
        let hardNavigation = false;
        HTMLFormElement.prototype.submit = () => { hardNavigation = true; };
        navigation.addEventListener("navigate", (event) => {
          if (!event.destination.sameDocument) {
            hardNavigation = true;
            event.preventDefault();
          }
        });
        let release;
        const pending = new Promise(resolve => { release = resolve; });
        window.fetch = async () => {
          const response = new Response("<main>saved</main>", { headers: { "content-type": "text/html" } });
          if (scenario === "external" || scenario === "network failure") {
            await pending;
            if (scenario === "network failure") throw new TypeError("offline");
            response.headers.set("x-rusty-location", "/away");
          } else {
            // The user can leave after headers arrive but before the body finishes.
            response.text = async () => { await pending; return "<main>saved</main>"; };
            if (scenario === "redirect") Object.defineProperties(response, {
              redirected: { value: true }, url: { value: "https://example.test/redirect" },
            });
          }
          return response;
        };
        form.requestSubmit();
        if (!form.hasAttribute("data-pending")) throw new Error("POST was not intercepted");
        if (scenario !== "no navigation") await rusty.render("<main>cart</main>", "/cart");
        release();
        const deadline = performance.now() + 3000;
        while (form.hasAttribute("data-pending")) {
          if (performance.now() > deadline) throw new Error("form still pending");
          await new Promise(resolve => setTimeout(resolve, 5));
        }
        if (hardNavigation) throw new Error("unexpected document navigation");
        return [location.pathname, document.querySelector("main").textContent, form.hasAttribute("aria-busy")];
      }, scenario);
      assert.deepEqual(result, scenario === "no navigation" ? ["/", "saved", false] : ["/cart", "cart", false]);
    });
  }
});
