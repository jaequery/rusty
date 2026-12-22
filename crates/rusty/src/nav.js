// Rusty client navigation, served at /_rusty/nav.js (see crates/rusty/src/nav.rs and
// AGENTS.md > Client navigation). Same-site links and GET forms fetch the next page with
// `x-rusty-nav: 1` and swap it in below the deepest layout both pages share; same-site
// POST forms (Server Actions) are sent with fetch. Anything unusual falls back to a
// normal navigation, except a POST, which is never sent twice; without JavaScript nothing
// changes.
const d = document, H = history, L = location, W = window;
const OPT_OUT = "[data-rusty-reload]";
const OPEN = "rusty-layout:";
const PREFETCH_TTL = 30000;
const prefetched = new Map(); // url (no hash) -> { at, page: Promise<page|null> }
const visited = new Map(); // history key -> page, for back/forward
const scrolls = new Map(); // history key -> [x, y]
let key = (H.state && H.state.rusty) || newKey();
let current = here(); // path + query of the page on screen
let seq = 0, ctrl = null, announcer = null;
let actions = 0; // successful actions so far: pages requested before the last one are stale

function newKey() { return Math.random().toString(36).slice(2, 10) + Date.now().toString(36); }
function here() { return L.pathname + L.search; }
function state(extra) { const s = H.state; return Object.assign({}, s && typeof s === "object" ? s : null, extra); }

if ("scrollRestoration" in H) H.scrollRestoration = "manual";
H.replaceState(state({ rusty: key }), "");
addEventListener("scroll", () => scrolls.set(key, [scrollX, scrollY]), { passive: true });

// ---------------------------------------------------------------- which links

/** The URL `a` navigates to, when client navigation may handle it; else null. */
function target(a) {
  if (!a || !(a instanceof HTMLAnchorElement) || !a.hasAttribute("href")) return null;
  if ((a.target && a.target !== "_self") || a.hasAttribute("download") || a.closest(OPT_OUT)) return null;
  return sameSite(a.href);
}

function sameSite(href) {
  let url;
  try { url = new URL(href, L.href); } catch { return null; }
  if (url.origin !== L.origin || !/^https?:$/.test(url.protocol)) return null;
  // Files (`/report.pdf`) and framework assets are not pages.
  const last = url.pathname.slice(url.pathname.lastIndexOf("/") + 1);
  if (url.pathname.startsWith("/_rusty/") || (/\.[a-z0-9]+$/i.test(last) && !/\.html?$/i.test(last))) return null;
  return url;
}

d.addEventListener("click", (e) => {
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  const a = e.target.closest && e.target.closest("a");
  const url = target(a);
  if (!url) return;
  // A link to a #fragment (or a bare `#`) of the page on screen: the browser scrolls.
  if (a.href.includes("#") && url.pathname + url.search === current) return;
  e.preventDefault();
  navigate(url.href, {});
});

d.addEventListener("submit", (e) => {
  const form = e.target, sub = e.submitter;
  if (e.defaultPrevented || !(form instanceof HTMLFormElement) || form.closest(OPT_OUT) || (sub && sub.closest(OPT_OUT))) return;
  const attr = (n) => (sub && sub.getAttribute("form" + n)) || form.getAttribute(n);
  const method = (attr("method") || "get").toLowerCase();
  const tgt = attr("target");
  if ((tgt && tgt !== "_self") || method === "dialog") return;
  const url = sameSite(attr("action") || L.href);
  if (!url) return;
  if (method !== "get") {
    // The hook for non-GET forms: a listener that cancels `rusty:submit` takes the
    // submission over (and can apply an HTML answer with `rusty.render`).
    const ev = new CustomEvent("rusty:submit", { bubbles: true, cancelable: true, detail: { form, submitter: sub, method, action: url.href } });
    if (!form.dispatchEvent(ev)) { e.preventDefault(); return; }
    if (method !== "post") return;
    e.preventDefault();
    post(form, sub, url, attr("enctype"));
    return;
  }
  let data;
  try { data = new FormData(form, sub); } catch { data = new FormData(form); }
  const query = new URLSearchParams();
  for (const [k, v] of data) query.append(k, typeof v === "string" ? v : v.name);
  url.search = query.toString();
  e.preventDefault();
  navigate(url.href, {});
});

// ---------------------------------------------------------------- POST forms

/**
 * Sends a POST form with fetch (Server Actions): a redirect becomes a client navigation,
 * a re-rendered page is swapped in place (scroll kept, first invalid field focused), JSON
 * fires `rusty:action`. `aria-busy` and `data-pending` mark the form while it is pending.
 * A lost answer fires `rusty:action` with `status: 0`: the server may have run the action,
 * so the form is never submitted again from here.
 */
async function post(form, sub, url, enctype) {
  if (form.hasAttribute("data-pending")) return;
  let data;
  try { data = new FormData(form, sub); } catch { data = new FormData(form); if (sub && sub.name) data.append(sub.name, sub.value); }
  let body = data;
  if ((enctype || "").toLowerCase() !== "multipart/form-data") {
    body = new URLSearchParams();
    for (const [k, v] of data) body.append(k, typeof v === "string" ? v : v.name);
  }
  form.setAttribute("aria-busy", "true");
  form.setAttribute("data-pending", "");
  const keep = [scrollX, scrollY];
  let r, type, html;
  try {
    r = await fetch(url.href, { method: "POST", body, headers: { "x-rusty-nav": "1", accept: "text/html" }, credentials: "same-origin" });
    // The action changed something (a redirect or a 2xx; not a 422 re-render): pages fetched
    // before now may show old data.
    if (r.ok || r.redirected) { actions++; prefetched.clear(); }
    type = r.headers.get("content-type") || "";
    if (type.startsWith("text/html")) html = await r.text();
  } catch (error) {
    return lost(form, error);
  }
  try {
    const away = r.headers.get("x-rusty-location");
    if (away) {
      let to = null;
      try { to = new URL(away, L.href); } catch { to = null; }
      if (to && /^https?:$/.test(to.protocol)) return L.assign(to.href);
      return;
    }
    if (html !== undefined) {
      if (r.redirected) return await navigate(r.url, { page: { url: r.url, html, status: r.status } });
      return await navigate(L.href, { replace: true, keep, invalid: true, page: { url: L.href, html, status: r.status } });
    }
    let json = null;
    if (type.includes("json")) { try { json = await r.json(); } catch { json = null; } }
    form.dispatchEvent(new CustomEvent("rusty:action", { bubbles: true, detail: { status: r.status, json } }));
  } finally {
    done(form);
  }
}

/** The answer to a POST never arrived. Not pending first, so a listener may submit again. */
function lost(form, error) {
  done(form);
  form.dispatchEvent(new CustomEvent("rusty:action", { bubbles: true, detail: { status: 0, json: null, error } }));
}

function done(form) {
  form.removeAttribute("aria-busy");
  form.removeAttribute("data-pending");
}

// ---------------------------------------------------------------- prefetch

const saveData = () => !!(navigator.connection && navigator.connection.saveData);

/** Starts loading `a`'s page into a short-lived cache, reused by the click. */
function prefetch(a) {
  const url = target(a);
  if (!url || saveData() || /(^|\s)nofollow(\s|$)/i.test(a.rel) || a.dataset.rustyPrefetch === "false") return;
  url.hash = "";
  if (url.pathname + url.search === current) return;
  const hit = prefetched.get(url.href);
  if (hit && Date.now() - hit.at < PREFETCH_TTL) return;
  if (prefetched.size > 50) prefetched.delete(prefetched.keys().next().value);
  prefetched.set(url.href, { at: Date.now(), page: request(url.href).catch(() => null) });
}

/** The prefetched page for `href` (once), if still fresh. */
function takePrefetched(href) {
  const k = href.split("#")[0];
  const hit = prefetched.get(k);
  prefetched.delete(k);
  return hit && Date.now() - hit.at < PREFETCH_TTL ? hit.page : null;
}

let hover = null;
d.addEventListener("mouseover", (e) => {
  const a = e.target.closest && e.target.closest("a");
  if (!a) return;
  clearTimeout(hover);
  hover = setTimeout(() => prefetch(a), 65);
});
d.addEventListener("mouseout", () => clearTimeout(hover));
d.addEventListener("focusin", (e) => prefetch(e.target.closest && e.target.closest("a")));
d.addEventListener("touchstart", (e) => prefetch(e.target.closest && e.target.closest("a")), { passive: true });

// `data-rusty-prefetch` links load as soon as they scroll into view.
const seen = "IntersectionObserver" in W ? new IntersectionObserver((es) => {
  for (const e of es) if (e.isIntersecting) { seen.unobserve(e.target); prefetch(e.target); }
}) : null;
function watchLinks() { if (seen) for (const a of d.querySelectorAll("a[data-rusty-prefetch]:not([data-rusty-prefetch=false])")) seen.observe(a); }
watchLinks();

// ---------------------------------------------------------------- loading

/** Fetches a page: `{ url, html, status }`, or null when it must load normally. */
async function request(href, signal) {
  const r = await fetch(href, { headers: { "x-rusty-nav": "1", accept: "text/html" }, signal, credentials: "same-origin" });
  const type = r.headers.get("content-type") || "";
  if (r.status >= 500 || !type.startsWith("text/html")) return null;
  return { url: r.url || href, html: await r.text(), status: r.status };
}

/** A normal navigation, for everything client navigation does not handle. */
function hard(href, o) {
  if (o.pop) L.reload();
  else if (o.replace) L.replace(href);
  else L.assign(href);
}

/**
 * Shows the page at `href`. `o.replace` replaces the history entry; `o.pop` is a
 * back/forward (the URL already changed); `o.page` is HTML already in hand; `o.keep`
 * is a scroll position to keep; `o.invalid` focuses the first `aria-invalid` field.
 */
async function navigate(href, o) {
  const id = ++seq;
  if (ctrl) ctrl.abort();
  const c = (ctrl = new AbortController());
  let page = o.page || null;
  if (!page) {
    let at;
    try {
      // An action that succeeds while the page loads makes it stale: load it again.
      do { at = actions; page = await (takePrefetched(href) || request(href, c.signal)); } while (at !== actions && id === seq);
    } catch { if (c.signal.aborted) return; page = null; }
  }
  if (id !== seq) return;
  if (!page) return hard(href, o);
  const doc = new DOMParser().parseFromString(page.html, "text/html");
  if (doc.documentElement.matches(OPT_OUT) || (doc.body && doc.body.matches(OPT_OUT))) return hard(page.url, o);
  const url = new URL(page.url, L.href);
  const wanted = new URL(href, L.href);
  if (!url.hash && wanted.hash) url.hash = wanted.hash;
  await stylesheets(doc);
  if (id !== seq) return;
  const show = () => {
    if (!o.pop) {
      H.replaceState(state({ rusty: key, scroll: [scrollX, scrollY] }), "");
      key = newKey();
      const same = url.href === L.href;
      H[o.replace || same ? "replaceState" : "pushState"]({ rusty: key }, "", url.href);
    }
    current = here();
    visited.set(key, { url: url.href, html: page.html, status: page.status });
    if (visited.size > 30) visited.delete(visited.keys().next().value);
    const region = swap(doc);
    syncHead(doc);
    islands(doc);
    jsIslands(doc);
    watchLinks();
    if (o.pop) scrollTo(o.scroll ? o.scroll[0] : 0, o.scroll ? o.scroll[1] : 0);
    else if (o.keep) scrollTo(o.keep[0], o.keep[1]);
    else if (url.hash) { const t = d.getElementById(decodeURIComponent(url.hash.slice(1))); t ? t.scrollIntoView() : scrollTo(0, 0); }
    else scrollTo(0, 0);
    const bad = o.invalid && region && region.querySelector && region.querySelector('[aria-invalid="true"]');
    if (bad && bad.focus) bad.focus({ preventScroll: !!o.keep });
    else focusContent(region);
    announce();
    d.dispatchEvent(new CustomEvent("rusty:navigate", { detail: { url: url.href, status: page.status } }));
  };
  const motion = !W.matchMedia || !W.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (d.startViewTransition && motion) {
    try { d.startViewTransition(show); return; } catch { /* fall through */ }
  }
  show();
}

addEventListener("popstate", (e) => {
  // A #fragment change on the page on screen: the browser handles it.
  if (here() === current) return;
  const s = e.state;
  key = (s && s.rusty) || newKey();
  const scroll = scrolls.get(key) || (s && s.scroll) || null;
  navigate(L.href, { pop: true, scroll, page: visited.get(key) });
});

// ---------------------------------------------------------------- swapping

/** Layout boundary start markers under `root`, outermost first. */
function boundaries(root) {
  const out = [], w = d.createTreeWalker(root, NodeFilter.SHOW_COMMENT);
  for (let n = w.nextNode(); n; n = w.nextNode()) if (n.data.startsWith(OPEN)) out.push(n);
  return out;
}

/** The end marker that closes `start`. */
function closing(start) {
  const want = "/" + start.data;
  for (let n = start.nextSibling; n; n = n.nextSibling) if (n.nodeType === 8 && n.data === want) return n;
  return null;
}

/** Replaces the content below the deepest layout both pages share; returns its parent. */
function swap(doc) {
  const a = boundaries(d.body), b = boundaries(doc.body);
  let i = 0;
  while (i < a.length && i < b.length && a[i].data === b[i].data && closing(a[i]) && closing(b[i])) i++;
  if (i === 0) {
    // No shared layout: the whole body.
    release([d.body]);
    for (const at of [...d.body.attributes]) d.body.removeAttribute(at.name);
    for (const at of doc.body.attributes) d.body.setAttribute(at.name, at.value);
    const nodes = [...doc.body.childNodes].map((n) => d.adoptNode(n));
    d.body.replaceChildren(...nodes);
    rerun(nodes);
    return d.body;
  }
  const start = a[i - 1], end = closing(start), from = b[i - 1], to = closing(from);
  const old = [];
  for (let n = start.nextSibling; n && n !== end; n = n.nextSibling) old.push(n);
  release(old);
  old.forEach((n) => n.remove());
  const nodes = [];
  for (let n = from.nextSibling; n && n !== to; n = n.nextSibling) nodes.push(n);
  for (const n of nodes) end.parentNode.insertBefore(d.adoptNode(n), end);
  rerun(nodes);
  return end.parentNode;
}

/** Disposes the islands in nodes about to be removed (their effects and listeners). */
function release(nodes) {
  for (const n of nodes) {
    if (n.nodeType !== 1) continue;
    const els = n.matches("rusty-island") ? [n, ...n.querySelectorAll("rusty-island")] : n.querySelectorAll("rusty-island");
    for (const el of els) if (typeof el.__rustyDispose === "function") { const f = el.__rustyDispose; el.__rustyDispose = null; try { f(); } catch (err) { console.error(err); } }
    // JS islands: their module's unmount(el) and the cleanup mount() returned.
    if (W.rustyJs && W.rustyJs.unmount) W.rustyJs.unmount(n);
  }
}

/** Scripts inserted with the new HTML do not run by themselves: recreate them. */
function rerun(nodes) {
  for (const n of nodes) {
    if (n.nodeType !== 1) continue;
    for (const s of n.matches("script") ? [n] : [...n.querySelectorAll("script")]) {
      if (s.matches("[data-rusty-nav],[data-rusty-islands],[data-rusty-js],[data-rusty-dev]")) continue;
      const c = d.createElement("script");
      for (const at of s.attributes) c.setAttribute(at.name, at.value);
      c.textContent = s.textContent;
      s.replaceWith(c);
    }
  }
}

/** Hydrates the islands in the new content, loading the islands runtime if needed. */
function islands(doc) {
  if (W.__rustyIslands) return W.__rustyIslands.scan();
  const loader = doc.querySelector("script[data-rusty-islands]");
  if (!loader) return;
  const s = d.createElement("script");
  s.type = "module";
  s.setAttribute("data-rusty-islands", "");
  s.textContent = loader.textContent;
  d.body.append(s);
}

/** Mounts the JS islands in the new content, running the JS islands loader if needed. */
function jsIslands(doc) {
  const loader = doc.querySelector("script[data-rusty-js]");
  if (!loader) return;
  // Every page's loader names the same app-wide modules: reuse the running one.
  if (W.rustyJs && W.rustyJs.mount) return W.rustyJs.mount(d.body);
  const s = d.createElement("script");
  s.type = "module";
  s.setAttribute("data-rusty-js", "");
  s.textContent = loader.textContent;
  d.body.append(s);
}

// ---------------------------------------------------------------- <head>

const sheetKey = (el) => (el.href ? new URL(el.getAttribute("href"), L.href).pathname : el.outerHTML);
const sheets = (root) => [...root.querySelectorAll('link[rel~="stylesheet"], style')];

/** Adds the new page's stylesheets that are missing, and waits (briefly) for them. */
function stylesheets(doc) {
  const have = new Set(sheets(d.head).map(sheetKey));
  const added = [];
  for (const el of sheets(doc.head)) {
    if (have.has(sheetKey(el))) continue;
    const c = d.importNode(el, true);
    if (c.tagName === "LINK") added.push(new Promise((r) => { c.onload = c.onerror = r; setTimeout(r, 3000); }));
    d.head.append(c);
  }
  return Promise.all(added);
}

/** `<title>`, the `metadata()` tags (meta, canonical, alternates, icons), styles the new
 * page no longer uses (removed after the swap, so nothing flashes) and `<html lang>`. */
function syncHead(doc) {
  if (doc.title) d.title = doc.title;
  const keep = new Set(sheets(doc.head).map(sheetKey));
  for (const el of sheets(d.head)) if (!keep.has(sheetKey(el))) el.remove();
  const managed = (el) =>
    (el.tagName === "META" && !el.hasAttribute("charset") && el.getAttribute("name") !== "viewport") ||
    (el.tagName === "LINK" && !/(^|\s)(stylesheet|preload|modulepreload|preconnect|dns-prefetch)(\s|$)/i.test(el.rel));
  const old = [...d.head.children].filter(managed), fresh = [...doc.head.children].filter(managed);
  const oldSet = new Set(old.map((el) => el.outerHTML)), freshSet = new Set(fresh.map((el) => el.outerHTML));
  for (const el of old) if (!freshSet.has(el.outerHTML)) el.remove();
  for (const el of fresh) if (!oldSet.has(el.outerHTML)) d.head.append(d.importNode(el, true));
  for (const el of doc.head.querySelectorAll("script[src]")) {
    if (d.querySelector(`script[src="${CSS.escape(el.getAttribute("src"))}"]`)) continue;
    const c = d.createElement("script");
    for (const at of el.attributes) c.setAttribute(at.name, at.value);
    d.head.append(c);
  }
  for (const at of ["lang", "dir"]) {
    const v = doc.documentElement.getAttribute(at);
    if (v === null) d.documentElement.removeAttribute(at);
    else d.documentElement.setAttribute(at, v);
  }
}

// ---------------------------------------------------------------- accessibility

/** Moves focus to the new content, so keyboard and screen reader users start there. */
function focusContent(region) {
  const el = (region && region.querySelector && region.querySelector("[autofocus]")) || d.querySelector("main") || region || d.body;
  if (!el || !el.focus) return;
  if (!el.matches("a[href], button, input, select, textarea, [tabindex]")) el.setAttribute("tabindex", "-1");
  el.focus({ preventScroll: true });
}

/** Announces the new page's title. */
function announce() {
  if (!announcer || !announcer.isConnected) {
    announcer = d.createElement("div");
    announcer.setAttribute("aria-live", "polite");
    announcer.setAttribute("aria-atomic", "true");
    announcer.setAttribute("data-rusty-announcer", "");
    announcer.style.cssText = "position:absolute;width:1px;height:1px;margin:-1px;padding:0;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap;border:0";
    d.body.append(announcer);
  }
  announcer.textContent = d.title;
}

// ---------------------------------------------------------------- API

W.rusty = Object.assign(W.rusty || {}, {
  /** Client-navigates to `href` (`{ replace: true }` replaces the history entry). */
  navigate: (href, o = {}) => { const url = sameSite(href); return url ? navigate(url.href, { replace: !!o.replace }) : hard(href, o); },
  /** Loads `href` into the prefetch cache. */
  prefetch: (href) => { const a = d.createElement("a"); a.href = href; prefetch(a); },
  /** Shows an HTML page already fetched (e.g. a form's answer) as `url`. */
  render: (html, url, o = {}) => navigate(url, { replace: !!o.replace, page: { url, html, status: o.status || 200 } }),
});
