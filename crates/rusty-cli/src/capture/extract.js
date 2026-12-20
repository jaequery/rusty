// Runs inside the captured page (`rusty capture`). Returns design data as JSON.
//
// It never returns the page's text, image URLs or other content: only lengths, sizes, roles and
// computed styles. The Rust side turns this into layout.md, tokens.json and theme.css.
(() => {
  const MAX_ELEMENTS = 8000;
  const SKIP = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "LINK", "META", "BR", "WBR"]);
  const CONTENT = new Set([
    "P", "H1", "H2", "H3", "H4", "H5", "H6", "A", "SPAN", "IMG", "SVG", "UL", "OL", "DL", "BUTTON",
    "PICTURE", "FIGURE", "BLOCKQUOTE", "PRE", "TABLE", "FORM", "INPUT", "LABEL", "STRONG", "EM",
    "CODE", "SMALL", "VIDEO", "CANVAS", "IFRAME", "HR", "B", "I",
  ]);
  const doc = document.documentElement;
  const body = document.body || doc;
  const pageW = doc.clientWidth;
  const pageH = Math.max(doc.scrollHeight, body.scrollHeight, 1);
  const styles = new Map();
  const cs = (el) => {
    let s = styles.get(el);
    if (!s) styles.set(el, (s = getComputedStyle(el)));
    return s;
  };
  const rectOf = (el) => {
    const r = el.getBoundingClientRect();
    return { x: r.left + scrollX, y: r.top + scrollY, w: r.width, h: r.height };
  };
  const visible = (el) => {
    if (SKIP.has(el.tagName)) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1) return false;
    const s = cs(el);
    return s.display !== "none" && s.visibility !== "hidden" && parseFloat(s.opacity) > 0.01;
  };
  const kids = (el) => [...el.children].filter(visible);
  const words = (t) => (t.match(/\S+/g) || []).length;
  const textOf = (el) => (el.innerText || el.textContent || "").replace(/\s+/g, " ").trim();
  const ownText = (el) => {
    let t = "";
    for (const n of el.childNodes) if (n.nodeType === 3) t += n.nodeValue;
    return t.replace(/\s+/g, " ").trim();
  };

  // Colours: normalise anything the browser accepts (rgb(), oklch(), color()) through a canvas.
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  const colorCache = new Map();
  const hex = (n) => n.toString(16).padStart(2, "0");
  const color = (c) => {
    if (!c || c === "transparent" || c === "rgba(0, 0, 0, 0)") return null;
    if (colorCache.has(c)) return colorCache.get(c);
    let out = null;
    try {
      ctx.clearRect(0, 0, 1, 1);
      ctx.fillStyle = "#000";
      ctx.fillStyle = c;
      ctx.fillRect(0, 0, 1, 1);
      const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
      if (a >= 250) out = "#" + hex(r) + hex(g) + hex(b);
      else if (a >= 13) out = `rgb(${r} ${g} ${b} / ${(a / 255).toFixed(2)})`;
    } catch (_) {}
    colorCache.set(c, out);
    return out;
  };
  const tally = (map, key, n = 1) => {
    if (key == null || key === "") return;
    map.set(key, (map.get(key) || 0) + n);
  };
  const ranked = (map, limit = 24) =>
    [...map.entries()].sort((a, b) => b[1] - a[1]).slice(0, limit).map(([k, n]) => [k, Math.round(n)]);

  // ---- Tokens, from every visible element ----
  const textColors = new Map(), textOnPage = new Map(), bgColors = new Map(), borderColors = new Map(), accents = new Map();
  const bodyFonts = new Map(), headingFonts = new Map(), monoFonts = new Map();
  const sizes = new Map(), spacing = new Map(), radii = new Map(), shadows = new Map();
  const pageBg = color(cs(body).backgroundColor) || color(cs(doc).backgroundColor) || "#ffffff";
  tally(bgColors, pageBg, pageW * pageH);
  // The first opaque background behind an element (its own or an ancestor's).
  const bgCache = new Map();
  const behind = (el) => {
    const chain = [];
    let e = el, out = null;
    while (e && e.nodeType === 1) {
      if (bgCache.has(e)) { out = bgCache.get(e); break; }
      chain.push(e);
      const c = color(cs(e).backgroundColor);
      if (c && c[0] === "#") { out = c; break; }
      e = e.parentElement;
    }
    if (out == null) out = pageBg;
    for (const x of chain) bgCache.set(x, out);
    return out;
  };

  const all = [...body.querySelectorAll("*")].slice(0, MAX_ELEMENTS);
  for (const el of all) {
    if (!visible(el)) continue;
    const s = cs(el);
    const r = el.getBoundingClientRect();
    const tag = el.tagName;
    const own = ownText(el).length;
    if (own > 0) {
      tally(textColors, color(s.color), own);
      if (behind(el) === pageBg) tally(textOnPage, color(s.color), own);
      const heading = /^H[1-3]$/.test(tag) || !!el.closest("h1,h2,h3");
      tally(heading ? headingFonts : bodyFonts, s.fontFamily, own);
      if (el.closest("pre,code,kbd,samp")) tally(monoFonts, s.fontFamily, own);
      const key = s.fontSize;
      let e = sizes.get(key);
      if (!e) sizes.set(key, (e = { size: parseFloat(key), chars: 0, count: 0, weights: new Map(), lineHeights: new Map(), tags: new Map(), letterSpacing: new Map() }));
      e.chars += own;
      e.count += 1;
      tally(e.weights, s.fontWeight, own);
      tally(e.lineHeights, s.lineHeight, own);
      tally(e.tags, tag.toLowerCase(), 1);
      tally(e.letterSpacing, s.letterSpacing, own);
    }
    const bg = color(s.backgroundColor);
    if (bg) tally(bgColors, bg, Math.min(r.width, pageW) * Math.min(r.height, pageH));
    for (const side of ["Top", "Right", "Bottom", "Left"]) {
      if (parseFloat(s[`border${side}Width`]) > 0 && s[`border${side}Style`] !== "none") {
        tally(borderColors, color(s[`border${side}Color`]), 1);
        break;
      }
    }
    if (tag === "A" || tag === "BUTTON" || el.getAttribute("role") === "button") {
      if (bg && bg !== pageBg) tally(accents, bg, 4);
      tally(accents, color(s.color), 1);
    }
    for (const p of ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "marginTop", "marginBottom", "rowGap", "columnGap"]) {
      const v = parseFloat(s[p]);
      if (v > 0 && v <= 256 && /px$/.test(s[p])) tally(spacing, Math.round(v));
    }
    if (s.borderTopLeftRadius && s.borderTopLeftRadius !== "0px") tally(radii, s.borderTopLeftRadius);
    if (s.boxShadow && s.boxShadow !== "none") tally(shadows, s.boxShadow);
  }

  // ---- Breakpoints, from readable stylesheets (cross-origin ones throw and are skipped) ----
  const breakpoints = new Map();
  const scanRules = (rules, depth) => {
    if (!rules || depth > 4) return;
    for (const rule of rules) {
      const cond = rule.conditionText || (rule.media && rule.media.mediaText) || "";
      if (cond) {
        const add = (v, unit, max) => {
          let px = parseFloat(v) * (unit === "px" ? 1 : 16);
          if (max) px = Number.isInteger(px) ? px + 1 : Math.ceil(px);
          if (px >= 200 && px <= 3000) tally(breakpoints, Math.round(px));
        };
        for (const m of cond.matchAll(/(min|max)-width\s*:\s*([\d.]+)(px|em|rem)/g)) add(m[2], m[3], m[1] === "max");
        for (const m of cond.matchAll(/width\s*(>=|>|<=|<)\s*([\d.]+)(px|em|rem)/g)) add(m[2], m[3], m[1][0] === "<");
      }
      if (rule.cssRules) scanRules(rule.cssRules, depth + 1);
    }
  };
  for (const sheet of document.styleSheets) {
    try { scanRules(sheet.cssRules, 0); } catch (_) {}
  }

  // ---- Sections ----
  const contentish = (el) => {
    const k = kids(el);
    if (!k.length) return true;
    return k.filter((c) => CONTENT.has(c.tagName)).length / k.length > 0.5;
  };
  const stacked = (list, parentW) => list.filter((c) => c.getBoundingClientRect().width >= parentW * 0.6).length >= list.length * 0.6;
  let root = body;
  for (let i = 0; i < 12; i++) {
    const k = kids(root);
    if (k.length === 1 && rectOf(k[0]).h >= rectOf(root).h * 0.6 && !contentish(root)) root = k[0];
    else break;
  }
  const flatten = (el, depth) => {
    const out = [];
    for (const c of kids(el)) {
      const r = rectOf(c);
      if (r.h < 4) continue;
      const ck = kids(c);
      if (depth < 4 && ck.length >= 2 && r.h > pageH * 0.45 && !contentish(c) && stacked(ck, r.w)) out.push(...flatten(c, depth + 1));
      else out.push(c);
    }
    return out;
  };
  let sectionEls = contentish(root) ? [root] : flatten(root, 0);
  if (!sectionEls.length) sectionEls = [root];
  sectionEls = sectionEls.sort((a, b) => rectOf(a).y - rectOf(b).y).slice(0, 40);

  const LANDMARK = { HEADER: "header", NAV: "nav", MAIN: "main", FOOTER: "footer", ASIDE: "aside", FORM: "form", SECTION: "section", ARTICLE: "article" };
  const mediaRole = (el, r, sectionIndex) => {
    const hint = ((el.getAttribute("alt") || "") + " " + (el.getAttribute("class") || "") + " " + (el.id || "")).toLowerCase();
    if (/logo|brand/.test(hint) || (sectionIndex === 0 && r.y < 160 && r.w <= 320 && r.h <= 120 && el.closest("header,nav,a"))) return "logo";
    if (r.w <= 48 && r.h <= 48) return "icon";
    if (Math.abs(r.w - r.h) < 4 && r.w <= 128 && parseFloat(cs(el).borderTopLeftRadius) >= r.w / 2 - 1) return "avatar";
    if (r.w >= pageW * 0.5) return "hero";
    return "image";
  };
  const sections = sectionEls.map((sec, index) => {
    const sr = rectOf(sec);
    const s = cs(sec);
    const inner = [...sec.querySelectorAll("*")].slice(0, 3000).filter(visible);
    const headings = inner.filter((e) => /^H[1-6]$/.test(e.tagName)).slice(0, 12).map((h) => {
      const hs = cs(h);
      const t = textOf(h);
      return { level: +h.tagName[1], chars: t.length, words: words(t), size: hs.fontSize, weight: hs.fontWeight, align: hs.textAlign, transform: hs.textTransform };
    });
    const paragraphs = inner.filter((e) => e.tagName === "P").map((p) => textOf(p).length).filter((n) => n > 0);
    const listItems = inner.filter((e) => e.tagName === "LI").length;
    const navLinks = inner.filter((e) => e.tagName === "A" && e.closest("nav")).map((a) => textOf(a).length);
    const buttons = inner
      .filter((e) => e.tagName === "BUTTON" || e.getAttribute("role") === "button" || (e.tagName === "A" && (color(cs(e).backgroundColor) || parseFloat(cs(e).borderTopWidth) > 0) && cs(e).display !== "inline"))
      .slice(0, 12)
      .map((b) => {
        const bs = cs(b);
        return { chars: textOf(b).length, background: color(bs.backgroundColor), color: color(bs.color), radius: bs.borderTopLeftRadius, border: parseFloat(bs.borderTopWidth) > 0 };
      });
    const links = inner.filter((e) => e.tagName === "A").length;
    const inputs = inner.filter((e) => /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName)).length;
    const media = [];
    for (const e of [sec, ...inner]) {
      let kind = null;
      if (e.tagName === "IMG" || e.tagName === "PICTURE") kind = e.tagName === "IMG" ? "img" : null;
      else if (e.tagName === "svg" || e.tagName === "SVG") kind = e.closest("svg") === e ? "svg" : null;
      else if (e.tagName === "VIDEO" || e.tagName === "CANVAS" || e.tagName === "IFRAME") kind = e.tagName.toLowerCase();
      else if (/url\(/.test(cs(e).backgroundImage)) kind = "background-image";
      if (!kind) continue;
      const r = rectOf(e);
      if (r.w < 4 || r.h < 4) continue;
      media.push({ kind, role: kind === "background-image" && r.w >= pageW * 0.5 ? "background" : mediaRole(e, r, index), w: Math.round(r.w), h: Math.round(r.h) });
    }
    // Columns: the widest row of side-by-side blocks inside the section.
    let columns = 1, columnWidths = [Math.round(sr.w)];
    for (const e of [sec, ...inner].slice(0, 1500)) {
      const row = kids(e).map(rectOf).filter((r) => r.w >= 100 && r.h >= 32);
      if (row.length < 2) continue;
      const top = row[0].y;
      const same = row.filter((r) => Math.abs(r.y - top) < 12).sort((a, b) => a.x - b.x);
      let ok = same.length >= 2;
      for (let i = 1; i < same.length && ok; i++) if (same[i].x < same[i - 1].x + same[i - 1].w - 2) ok = false;
      if (ok && same.length > columns) {
        columns = same.length;
        const total = same.reduce((n, r) => n + r.w, 0);
        columnWidths = same.map((r) => Math.round((r.w / total) * 100));
      }
    }
    // Content box: the extent of text and media inside the section.
    let minX = Infinity, maxX = -Infinity;
    for (const e of inner) {
      if (!ownText(e).length && !/^(IMG|svg|SVG|VIDEO|BUTTON|INPUT)$/.test(e.tagName)) continue;
      const r = rectOf(e);
      minX = Math.min(minX, r.x);
      maxX = Math.max(maxX, r.x + r.w);
    }
    const contentW = isFinite(minX) ? Math.round(maxX - minX) : Math.round(sr.w);
    const centered = isFinite(minX) && Math.abs(minX - (pageW - maxX)) < Math.max(24, pageW * 0.03);
    const aligns = new Map(), inks = new Map();
    for (const e of inner) {
      const n = ownText(e).length;
      if (!n) continue;
      tally(aligns, cs(e).textAlign.replace("start", "left").replace("end", "right"), n);
      tally(inks, color(cs(e).color), n);
    }
    const ink = ranked(inks, 1)[0];
    const align = ranked(aligns, 1)[0];
    const display = s.display === "grid" || s.display === "flex" ? s.display : null;
    return {
      tag: sec.tagName.toLowerCase(),
      landmark: LANDMARK[sec.tagName] || sec.getAttribute("role") || null,
      sticky: s.position === "fixed" || s.position === "sticky",
      y: Math.round(sr.y),
      height: Math.round(sr.h),
      width: Math.round(sr.w),
      background: color(s.backgroundColor),
      text: ink ? ink[0] : null,
      backgroundImage: /gradient\(/.test(s.backgroundImage) ? "gradient" : /url\(/.test(s.backgroundImage) ? "image" : null,
      paddingY: [Math.round(parseFloat(s.paddingTop)), Math.round(parseFloat(s.paddingBottom))],
      display,
      contentWidth: contentW,
      centered,
      align: align ? align[0] : "left",
      columns,
      columnWidths,
      headings,
      paragraphs,
      listItems,
      navLinks,
      buttons,
      links,
      inputs,
      media: media.slice(0, 16),
      mediaTotal: media.length,
    };
  });

  return {
    page: { width: pageW, height: pageH, titleChars: (document.title || "").length, lang: doc.lang || null },
    pageBackground: pageBg,
    colors: { text: ranked(textColors), textOnPage: ranked(textOnPage), background: ranked(bgColors), border: ranked(borderColors), accent: ranked(accents) },
    fonts: { body: ranked(bodyFonts, 6), heading: ranked(headingFonts, 6), mono: ranked(monoFonts, 4) },
    typeScale: [...sizes.values()].map((e) => ({
      size: e.size,
      chars: e.chars,
      count: e.count,
      weights: ranked(e.weights, 4),
      lineHeights: ranked(e.lineHeights, 3),
      letterSpacing: ranked(e.letterSpacing, 2),
      tags: ranked(e.tags, 4).map(([t]) => t),
    })),
    spacing: ranked(spacing, 40),
    radii: ranked(radii, 16),
    shadows: ranked(shadows, 8),
    breakpoints: ranked(breakpoints, 12),
    sections,
  };
})()
