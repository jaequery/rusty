//! `rusty capture <url>`: save a site's look as a reference pack in `design/refs/<domain>/`.
//!
//! The pack holds full-page screenshots (desktop and mobile), `layout.md` (a section outline with
//! length-matched placeholder text), `tokens.json` (colours, fonts, type scale, spacing, radii,
//! shadows, breakpoints), `theme.css` (a Tailwind v4 `@theme` block) and `README.md`.
//!
//! Content is never copied: the in-page script returns only lengths, sizes, roles and computed
//! styles, and no image, logo or font is downloaded.

mod browser;
mod robots;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::Result;

const EXTRACT_JS: &str = include_str!("extract.js");

/// Waits for lazy content: scrolls through the page, then waits for images and web fonts.
const SETTLE_JS: &str = r#"(async () => {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const h = () => Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0);
  for (let y = 0; y < Math.min(h(), 16000); y += innerHeight * 0.8) { scrollTo(0, y); await sleep(120); }
  scrollTo(0, 0);
  const pending = [...document.images].filter((i) => !i.complete).map((i) => new Promise((r) => {
    i.addEventListener("load", r, { once: true });
    i.addEventListener("error", r, { once: true });
  }));
  await Promise.race([Promise.all(pending), sleep(5000)]);
  if (document.fonts) await Promise.race([document.fonts.ready, sleep(3000)]);
  await sleep(500);
  scrollTo(0, 0);
  return h();
})()"#;

/// Full-page screenshots stop at this height.
const MAX_HEIGHT: f64 = 16000.0;

/// The files every pack contains, in the order they are listed.
const FILES: [&str; 6] = [
    "README.md",
    "desktop.png",
    "mobile.png",
    "layout.md",
    "tokens.json",
    "theme.css",
];

/// Options for `rusty capture`.
pub struct Options {
    pub url: String,
    pub json: bool,
    pub respect_robots: bool,
}

/// Runs `rusty capture` and reports the outcome as text or (with `--json`) one JSON object.
pub fn main(opts: Options) -> ExitCode {
    let json = opts.json;
    let log = |msg: &str| {
        if !json {
            eprintln!("rusty capture: {msg}");
        }
    };
    match run(&opts, &log) {
        Ok(done) => {
            if json {
                println!("{}", done.to_json());
            } else {
                println!(
                    "Saved {} ({} sections) to {}:",
                    done.url,
                    done.sections.0,
                    done.dir.display()
                );
                for f in FILES {
                    println!("  {f}");
                }
                println!(
                    "Next: read {} and follow it.",
                    done.dir.join("README.md").display()
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            if json {
                let (code, message) = split_code(&e);
                println!(
                    "{}",
                    json!({ "ok": false, "error": { "code": code, "message": message } })
                );
            } else {
                eprintln!("rusty: error: {e}");
            }
            ExitCode::FAILURE
        }
    }
}

/// `"[RUSTY-E060] msg"` → `("RUSTY-E060", "msg")`.
fn split_code(e: &str) -> (Option<&str>, &str) {
    if let Some(rest) = e.strip_prefix('[') {
        if let Some((code, msg)) = rest.split_once("] ") {
            return (Some(code), msg);
        }
    }
    (None, e)
}

struct Done {
    url: String,
    dir: PathBuf,
    robots: &'static str,
    sections: (usize, usize),
}

impl Done {
    fn to_json(&self) -> Value {
        json!({
            "ok": true,
            "url": self.url,
            "dir": self.dir.display().to_string(),
            "files": FILES.iter().map(|f| self.dir.join(f).display().to_string()).collect::<Vec<_>>(),
            "robots": self.robots,
            "sections": { "desktop": self.sections.0, "mobile": self.sections.1 },
        })
    }
}

/// A parsed `http(s)` URL.
struct Target {
    url: String,
    origin: String,
    host: String,
    port: Option<u16>,
    path: String,
}

fn parse_url(input: &str) -> Result<Target> {
    let bad = |why: &str| {
        format!("[RUSTY-E064] `{input}` is not a page URL ({why}). Example: rusty capture https://example.com")
    };
    let input = input.trim();
    let with_scheme = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let (scheme, rest) = with_scheme
        .split_once("://")
        .ok_or_else(|| bad("no scheme"))?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(bad("only http and https are supported"));
    }
    let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(split);
    if authority.contains('@') {
        return Err(bad("credentials in URLs are not sent"));
    }
    // `host`, `host:port`, `[v6]` or `[v6]:port`.
    let (host, port) = match authority.rfind(':') {
        Some(at)
            if !authority[at..].contains(']') && authority[..at].matches(':').count() == 0
                || authority.starts_with('[') && authority[..at].ends_with(']') =>
        {
            let port = authority[at + 1..]
                .parse::<u16>()
                .map_err(|_| bad("invalid port"))?;
            (authority[..at].to_string(), Some(port))
        }
        _ => (authority.to_string(), None),
    };
    let host = host.to_ascii_lowercase();
    let ipv6 = host.starts_with('[') && host.ends_with(']');
    if host.is_empty()
        || !host.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '.' | '-')
                || ipv6 && matches!(c, '[' | ']' | ':')
        })
    {
        return Err(bad("invalid host"));
    }
    let path = path.split('#').next().unwrap_or("");
    let path = if path.is_empty() || path.starts_with('?') {
        format!("/{path}")
    } else {
        path.to_string()
    };
    let origin = match port {
        Some(p) => format!("{scheme}://{host}:{p}"),
        None => format!("{scheme}://{host}"),
    };
    Ok(Target {
        url: format!("{origin}{path}"),
        origin,
        host,
        port,
        path,
    })
}

impl Target {
    /// The pack's folder name: the host, plus `-<port>` when one was given.
    fn dir_name(&self) -> String {
        let mut name: String = self
            .host
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        if let Some(p) = self.port {
            let _ = write!(name, "-{p}");
        }
        name
    }
}

fn run(opts: &Options, log: &dyn Fn(&str)) -> Result<Done> {
    let target = parse_url(&opts.url)?;
    let robots = if opts.respect_robots {
        log(&format!("checking {}/robots.txt", target.origin));
        match robots::check(&target.origin, &target.path)? {
            robots::Verdict::Allowed => "allowed",
            robots::Verdict::Disallowed(rule) => {
                return Err(format!(
                    "[RUSTY-E063] {}/robots.txt does not allow {} for {} or `*` ({rule}). Capture a page you may crawl, or pass --respect-robots=false only if the site owner allows it",
                    target.origin,
                    target.path,
                    robots::AGENT
                ))
            }
        }
    } else {
        "skipped"
    };

    let binary = browser::find()?;
    log(&format!("starting {}", binary.display()));
    let mut b = browser::Browser::launch(&binary)?;
    let agent_suffix = format!("{}/{}", robots::AGENT, env!("CARGO_PKG_VERSION"));
    let base_ua = b
        .eval("navigator.userAgent")?
        .as_str()
        .unwrap_or_default()
        .to_string();
    let chrome_token = base_ua
        .split_whitespace()
        .find(|t| t.contains("Chrome/"))
        .unwrap_or("Chrome/120.0.0.0")
        .replace("HeadlessChrome", "Chrome");

    let viewports = [
        Viewport {
            name: "desktop",
            width: 1440,
            height: 900,
            mobile: false,
            user_agent: format!("{base_ua} {agent_suffix}"),
        },
        Viewport {
            name: "mobile",
            width: 390,
            height: 844,
            mobile: true,
            user_agent: format!(
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) {chrome_token} Mobile Safari/537.36 {agent_suffix}"
            ),
        },
    ];
    let mut shots: Vec<(Vec<u8>, Extract)> = Vec::new();
    for vp in &viewports {
        log(&format!(
            "loading {} at {} px ({})",
            target.url, vp.width, vp.name
        ));
        shots.push(capture_viewport(&mut b, &target.url, vp)?);
    }
    drop(b);

    let root = crate::project::root()
        .ok()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = root.join("design").join("refs").join(target.dir_name());
    let (mobile_png, mobile) = shots.pop().expect("mobile capture");
    let (desktop_png, desktop) = shots.pop().expect("desktop capture");
    let theme = Theme::derive(&desktop);
    let captured_at = now_utc();
    let ctx = Pack {
        target: &target,
        captured_at: &captured_at,
        desktop: &desktop,
        mobile: &mobile,
        theme: &theme,
        dir_name: target.dir_name(),
    };
    let files: [(&str, Vec<u8>); 6] = [
        ("README.md", ctx.readme().into_bytes()),
        ("desktop.png", desktop_png),
        ("mobile.png", mobile_png),
        ("layout.md", ctx.layout_md().into_bytes()),
        (
            "tokens.json",
            (serde_json::to_string_pretty(&ctx.tokens_json()).unwrap_or_default() + "\n")
                .into_bytes(),
        ),
        ("theme.css", ctx.theme_css().into_bytes()),
    ];
    write_pack(&dir, &files)?;
    Ok(Done {
        url: target.url.clone(),
        dir,
        robots,
        sections: (desktop.sections.len(), mobile.sections.len()),
    })
}

fn write_pack(dir: &Path, files: &[(&str, Vec<u8>)]) -> Result {
    let fail =
        |p: &Path, e: std::io::Error| format!("[RUSTY-E066] cannot write {}: {e}", p.display());
    std::fs::create_dir_all(dir).map_err(|e| fail(dir, e))?;
    for (name, bytes) in files {
        let path = dir.join(name);
        std::fs::write(&path, bytes).map_err(|e| fail(&path, e))?;
    }
    Ok(())
}

struct Viewport {
    name: &'static str,
    width: u32,
    height: u32,
    mobile: bool,
    user_agent: String,
}

fn capture_viewport(
    b: &mut browser::Browser,
    url: &str,
    vp: &Viewport,
) -> Result<(Vec<u8>, Extract)> {
    b.call(
        "Emulation.setUserAgentOverride",
        json!({ "userAgent": vp.user_agent }),
    )?;
    b.call(
        "Emulation.setDeviceMetricsOverride",
        json!({ "width": vp.width, "height": vp.height, "deviceScaleFactor": 1, "mobile": vp.mobile }),
    )?;
    let nav = b
        .call("Page.navigate", json!({ "url": url }))
        .map_err(|e| e.replace("[RUSTY-E061]", "[RUSTY-E065]"))?;
    if let Some(err) = nav["errorText"].as_str().filter(|s| !s.is_empty()) {
        return Err(format!("[RUSTY-E065] cannot load {url}: {err}"));
    }
    // Page.navigate returns once the response starts; wait for the load event.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let state = b.eval("document.readyState")?;
        if state == "complete" {
            break;
        }
        if Instant::now() > deadline {
            if state == "interactive" {
                break;
            }
            return Err(format!(
                "[RUSTY-E065] {url} did not finish loading within 30 s"
            ));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    b.eval(SETTLE_JS)?;
    let data = b.eval(EXTRACT_JS)?;
    let extract: Extract = serde_json::from_value(data)
        .map_err(|e| format!("[RUSTY-E065] unexpected page data from {url}: {e}"))?;
    let height = extract.page.height.clamp(1.0, MAX_HEIGHT);
    let shot = b.call(
        "Page.captureScreenshot",
        json!({
            "format": "png",
            "captureBeyondViewport": true,
            "clip": { "x": 0, "y": 0, "width": vp.width, "height": height, "scale": 1 },
        }),
    )?;
    let png = base64::engine::general_purpose::STANDARD
        .decode(shot["data"].as_str().unwrap_or_default())
        .map_err(|e| format!("[RUSTY-E065] the {} screenshot is not valid: {e}", vp.name))?;
    Ok((png, extract))
}

// ---------------------------------------------------------------------------------------------
// What the in-page script returns (see extract.js).

type Ranked = Vec<(String, f64)>;

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Extract {
    page: PageInfo,
    page_background: String,
    colors: Colors,
    fonts: Fonts,
    type_scale: Vec<SizeUse>,
    spacing: Vec<(f64, f64)>,
    radii: Ranked,
    shadows: Ranked,
    breakpoints: Vec<(f64, f64)>,
    sections: Vec<Section>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PageInfo {
    width: f64,
    height: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
struct Colors {
    text: Ranked,
    /// Text on the page background (not on coloured bands or cards).
    text_on_page: Ranked,
    background: Ranked,
    border: Ranked,
    accent: Ranked,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Fonts {
    body: Ranked,
    heading: Ranked,
    mono: Ranked,
}

#[derive(Deserialize, Default, Clone)]
#[serde(default, rename_all = "camelCase")]
struct SizeUse {
    size: f64,
    chars: f64,
    weights: Ranked,
    line_heights: Ranked,
    letter_spacing: Ranked,
    tags: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Section {
    tag: String,
    landmark: Option<String>,
    sticky: bool,
    y: f64,
    height: f64,
    width: f64,
    background: Option<String>,
    text: Option<String>,
    background_image: Option<String>,
    padding_y: (f64, f64),
    display: Option<String>,
    content_width: f64,
    centered: bool,
    align: String,
    columns: u32,
    column_widths: Vec<f64>,
    headings: Vec<Heading>,
    paragraphs: Vec<f64>,
    list_items: f64,
    nav_links: Vec<f64>,
    buttons: Vec<Button>,
    links: f64,
    inputs: f64,
    media: Vec<Media>,
    media_total: f64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Heading {
    level: u8,
    chars: f64,
    size: String,
    weight: String,
    align: String,
    transform: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Button {
    chars: f64,
    background: Option<String>,
    color: Option<String>,
    radius: String,
    border: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Media {
    kind: String,
    role: String,
    w: f64,
    h: f64,
}

// ---------------------------------------------------------------------------------------------
// Deriving Tailwind theme tokens.

/// One `@theme` variable.
struct Token {
    /// The variable name without `--`, e.g. `color-accent`.
    name: String,
    value: String,
    /// Where it came from, written as a CSS comment.
    note: String,
}

#[derive(Default)]
struct Theme {
    colors: Vec<Token>,
    fonts: Vec<Token>,
    text: Vec<(Token, Vec<Token>, SizeUse, f64)>,
    spacing_base: f64,
    spacing_share: f64,
    spacing_steps: Vec<(f64, f64)>,
    radii: Vec<(Token, f64, f64)>,
    shadows: Vec<(Token, f64)>,
    breakpoints: Vec<(Token, f64, f64)>,
}

/// Tailwind v4's default type scale (px), used to name the captured sizes.
const TEXT_BELOW: [(&str, f64); 2] = [("xs", 12.0), ("sm", 14.0)];
const TEXT_ABOVE: [(&str, f64); 11] = [
    ("lg", 18.0),
    ("xl", 20.0),
    ("2xl", 24.0),
    ("3xl", 30.0),
    ("4xl", 36.0),
    ("5xl", 48.0),
    ("6xl", 60.0),
    ("7xl", 72.0),
    ("8xl", 96.0),
    ("9xl", 128.0),
    ("10xl", 160.0),
];
const RADII: [(&str, f64); 8] = [
    ("xs", 2.0),
    ("sm", 4.0),
    ("md", 6.0),
    ("lg", 8.0),
    ("xl", 12.0),
    ("2xl", 16.0),
    ("3xl", 24.0),
    ("4xl", 32.0),
];
const BREAKPOINTS: [(&str, f64); 5] = [
    ("sm", 640.0),
    ("md", 768.0),
    ("lg", 1024.0),
    ("xl", 1280.0),
    ("2xl", 1536.0),
];
const SHADOWS: [&str; 6] = ["2xs", "xs", "sm", "md", "lg", "xl"];

impl Theme {
    fn derive(x: &Extract) -> Theme {
        let mut t = Theme {
            colors: derive_colors(x),
            ..Theme::default()
        };

        // Fonts.
        let first = |r: &Ranked| r.first().map(|(f, _)| f.clone());
        if let Some(f) = first(&x.fonts.body).or_else(|| first(&x.fonts.heading)) {
            t.fonts.push(Token {
                name: "font-sans".into(),
                value: f,
                note: "body text".into(),
            });
        }
        if let Some(f) = first(&x.fonts.heading) {
            if t.fonts.first().map(|b| &b.value) != Some(&f) {
                t.fonts.push(Token {
                    name: "font-heading".into(),
                    value: f,
                    note: "h1–h3".into(),
                });
            }
        }
        if let Some(f) = first(&x.fonts.mono) {
            t.fonts.push(Token {
                name: "font-mono".into(),
                value: f,
                note: "code".into(),
            });
        }

        // Type scale: body size = `base`; smaller and larger sizes take the nearest default names,
        // in order.
        let total_chars: f64 = x.type_scale.iter().map(|s| s.chars).sum::<f64>().max(1.0);
        let mut sizes: Vec<SizeUse> = Vec::new();
        let mut by_use = x.type_scale.clone();
        by_use.sort_by(|a, b| b.chars.total_cmp(&a.chars));
        for s in by_use.into_iter().filter(|s| s.size > 0.0) {
            if let Some(same) = sizes.iter_mut().find(|e| (e.size - s.size).abs() < 0.75) {
                same.chars += s.chars;
            } else {
                sizes.push(s);
            }
        }
        if let Some(base) = sizes.first().cloned() {
            let mut below: Vec<SizeUse> = sizes
                .iter()
                .filter(|s| s.size < base.size)
                .cloned()
                .collect();
            let mut above: Vec<SizeUse> = sizes
                .iter()
                .filter(|s| s.size > base.size)
                .cloned()
                .collect();
            below.truncate(TEXT_BELOW.len());
            above.truncate(TEXT_ABOVE.len());
            below.sort_by(|a, b| a.size.total_cmp(&b.size));
            above.sort_by(|a, b| a.size.total_cmp(&b.size));
            let mut named: Vec<(&str, SizeUse)> = Vec::new();
            for (name, s) in assign(
                &below.iter().map(|s| s.size).collect::<Vec<_>>(),
                &TEXT_BELOW,
            )
            .into_iter()
            .zip(below)
            {
                named.push((name, s));
            }
            named.push(("base", base));
            for (name, s) in assign(
                &above.iter().map(|s| s.size).collect::<Vec<_>>(),
                &TEXT_ABOVE,
            )
            .into_iter()
            .zip(above)
            {
                named.push((name, s));
            }
            for (name, s) in named {
                let mut extra = Vec::new();
                if let Some(lh) = s.line_heights.first().and_then(|(v, _)| px(v)) {
                    extra.push(Token {
                        name: format!("text-{name}--line-height"),
                        value: num(lh / s.size, 3),
                        note: format!("{}px", num(lh, 1)),
                    });
                }
                if name != "base" && !matches!(name, "xs" | "sm") {
                    if let Some((w, _)) = s.weights.first().filter(|(w, _)| w != "400") {
                        extra.push(Token {
                            name: format!("text-{name}--font-weight"),
                            value: w.clone(),
                            note: String::new(),
                        });
                    }
                }
                if let Some(ls) = s.letter_spacing.first().and_then(|(v, _)| px(v)) {
                    if ls.abs() >= 0.1 {
                        extra.push(Token {
                            name: format!("text-{name}--letter-spacing"),
                            value: format!("{}em", num(ls / s.size, 3)),
                            note: format!("{}px", num(ls, 2)),
                        });
                    }
                }
                let share = s.chars / total_chars;
                let tags = if s.tags.is_empty() {
                    String::new()
                } else {
                    format!(", {}", s.tags.join(" "))
                };
                t.text.push((
                    Token {
                        name: format!("text-{name}"),
                        value: rem(s.size),
                        note: format!("{}px, {:.0}% of text{tags}", num(s.size, 1), share * 100.0),
                    },
                    extra,
                    s,
                    share,
                ));
            }
        }

        // Spacing: the grid unit most values sit on. Tailwind's default is 4px (`p-4` = 16px).
        let total: f64 = x.spacing.iter().map(|(_, n)| n).sum::<f64>().max(1.0);
        let share = |unit: f64| {
            x.spacing
                .iter()
                .filter(|(v, _)| (v / unit).fract().abs() < 1e-6)
                .map(|(_, n)| n)
                .sum::<f64>()
                / total
        };
        // Keep Tailwind's 4px unit unless another one clearly dominates: changing it changes what
        // every `p-*`, `gap-*` and `w-*` means.
        let (mut base, mut best) = (4.0, share(4.0));
        if best < 0.5 {
            for unit in [5.0, 6.0] {
                let s = share(unit);
                if s >= 0.8 && s > best {
                    (base, best) = (unit, s);
                }
            }
        }
        t.spacing_base = base;
        t.spacing_share = if x.spacing.is_empty() { 1.0 } else { best };
        t.spacing_steps = x
            .spacing
            .iter()
            .take(12)
            .map(|(v, n)| (*v, n / total))
            .collect();
        t.spacing_steps.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Radii: `50%` and very large values are `rounded-full`, which Tailwind already has.
        let total: f64 = x.radii.iter().map(|(_, n)| n).sum::<f64>().max(1.0);
        let mut radii: Vec<(f64, f64)> = Vec::new();
        for (v, n) in &x.radii {
            let Some(p) = v.split_whitespace().next().and_then(px) else {
                continue;
            };
            if p >= 999.0 {
                continue;
            }
            let p = p.round();
            match radii.iter_mut().find(|(q, _)| *q == p) {
                Some(e) => e.1 += n,
                None => radii.push((p, *n)),
            }
        }
        radii.sort_by(|a, b| b.1.total_cmp(&a.1));
        radii.truncate(RADII.len());
        radii.sort_by(|a, b| a.0.total_cmp(&b.0));
        let names = assign(&radii.iter().map(|r| r.0).collect::<Vec<_>>(), &RADII);
        for ((p, n), name) in radii.into_iter().zip(names) {
            t.radii.push((
                Token {
                    name: format!("radius-{name}"),
                    value: rem(p),
                    note: format!("{}px", num(p, 1)),
                },
                p,
                n / total,
            ));
        }

        // Shadows: the most used, smallest blur first.
        let mut shadows: Vec<(String, f64, f64)> = x
            .shadows
            .iter()
            .take(SHADOWS.len())
            .map(|(v, n)| (v.clone(), shadow_blur(v), *n))
            .collect();
        let total: f64 = shadows.iter().map(|s| s.2).sum::<f64>().max(1.0);
        shadows.sort_by(|a, b| a.1.total_cmp(&b.1));
        let offset = match shadows.len() {
            0..=2 => 2,
            3..=4 => 1,
            _ => 0,
        };
        for (i, (v, _, n)) in shadows.into_iter().enumerate() {
            let name = SHADOWS[(i + offset).min(SHADOWS.len() - 1)];
            t.shadows.push((
                Token {
                    name: format!("shadow-{name}"),
                    value: v,
                    note: String::new(),
                },
                n / total,
            ));
        }

        // Breakpoints: the five widths media queries use most.
        // `max-width: 480px` and `min-width: 481px` are the same breakpoint: merge values within
        // 8px, keeping the more used one.
        let mut bps: Vec<(f64, f64)> = Vec::new();
        for &(p, n) in &x.breakpoints {
            match bps.iter_mut().find(|(q, _)| (q - p).abs() <= 8.0) {
                Some(e) => e.1 += n,
                None => bps.push((p, n)),
            }
        }
        bps.sort_by(|a, b| b.1.total_cmp(&a.1));
        bps.truncate(BREAKPOINTS.len());
        bps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let names = assign(&bps.iter().map(|b| b.0).collect::<Vec<_>>(), &BREAKPOINTS);
        for ((p, n), name) in bps.into_iter().zip(names) {
            t.breakpoints.push((
                Token {
                    name: format!("breakpoint-{name}"),
                    value: rem(p),
                    note: format!("{}px", num(p, 0)),
                },
                p,
                n,
            ));
        }
        t
    }
}

fn derive_colors(x: &Extract) -> Vec<Token> {
    // Foreground and muted come from text on the page background, so a page made of coloured
    // bands with white text still gets a readable foreground.
    let text = if x.colors.text_on_page.is_empty() {
        &x.colors.text
    } else {
        &x.colors.text_on_page
    };
    let text_total: f64 = text.iter().map(|c| c.1).sum::<f64>().max(1.0);
    let mut out: Vec<Token> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut push = |name: &str, value: &str, note: String, used: &mut Vec<String>| {
        out.push(Token {
            name: format!("color-{name}"),
            value: value.to_string(),
            note,
        });
        used.push(value.to_string());
    };
    let background = x
        .colors
        .background
        .first()
        .map(|c| c.0.clone())
        .unwrap_or_else(|| x.page_background.clone());
    let background = if background.is_empty() {
        "#ffffff".to_string()
    } else {
        background
    };
    push(
        "background",
        &background,
        "page background".into(),
        &mut used,
    );
    if let Some((c, n)) = text.first() {
        push(
            "foreground",
            c,
            format!("{:.0}% of text", n / text_total * 100.0),
            &mut used,
        );
    }
    let saturated =
        |c: &str| rgba(c).is_some_and(|(r, g, b, a)| a > 0.5 && saturation(r, g, b) >= 0.3);
    let accent = x
        .colors
        .accent
        .iter()
        .find(|(c, _)| !used.contains(c) && saturated(c))
        .or_else(|| {
            [&x.colors.background, &x.colors.text, &x.colors.border]
                .into_iter()
                .flatten()
                .find(|(c, _)| !used.contains(c) && saturated(c))
        });
    if let Some((c, _)) = accent {
        push("accent", c, "links and buttons".into(), &mut used);
    }
    // Muted: the next text colour, preferring greys over coloured link text.
    let muted = text
        .iter()
        .filter(|(c, n)| !used.contains(c) && n / text_total >= 0.02)
        .min_by_key(|(c, _)| saturated(c));
    if let Some((c, n)) = muted {
        push(
            "muted",
            c,
            format!("{:.0}% of text", n / text_total * 100.0),
            &mut used,
        );
    }
    if let Some((c, _)) = x.colors.background.iter().find(|(c, _)| !used.contains(c)) {
        push("surface", c, "second background".into(), &mut used);
    }
    if let Some((c, _)) = x.colors.border.iter().find(|(c, _)| !used.contains(c)) {
        push("border", c, "most used border".into(), &mut used);
    }
    let mut palette = 0;
    for (c, _) in [
        &x.colors.text,
        &x.colors.background,
        &x.colors.accent,
        &x.colors.border,
    ]
    .into_iter()
    .flatten()
    {
        if palette >= 8 || used.contains(c) {
            continue;
        }
        palette += 1;
        push(&format!("palette-{palette}"), c, String::new(), &mut used);
    }
    out
}

/// Names sorted `values` with sorted `names`, in order, keeping each close to its default size.
/// `values.len()` must not exceed `names.len()`.
fn assign(values: &[f64], names: &[(&'static str, f64)]) -> Vec<&'static str> {
    let (n, m) = (values.len(), names.len());
    if n == 0 || n > m {
        return names.iter().take(n).map(|(name, _)| *name).collect();
    }
    let cost = |i: usize, j: usize| (values[i].max(0.5) / names[j].1).ln().abs();
    // best[i][j]: the cheapest way to name values[..=i] with values[i] named names[j].
    let mut best = vec![vec![f64::INFINITY; m]; n];
    let mut from = vec![vec![0usize; m]; n];
    for (j, slot) in best[0].iter_mut().enumerate() {
        *slot = cost(0, j);
    }
    for i in 1..n {
        for j in i..m {
            for k in (i - 1)..j {
                let c = best[i - 1][k] + cost(i, j);
                if c < best[i][j] {
                    best[i][j] = c;
                    from[i][j] = k;
                }
            }
        }
    }
    let mut j = (n - 1..m)
        .min_by(|a, b| best[n - 1][*a].total_cmp(&best[n - 1][*b]))
        .unwrap_or(n - 1);
    let mut out = vec![""; n];
    for i in (0..n).rev() {
        out[i] = names[j].0;
        j = from[i][j];
    }
    out
}

fn px(v: &str) -> Option<f64> {
    v.trim().strip_suffix("px")?.parse().ok()
}

fn rem(px: f64) -> String {
    format!("{}rem", num(px / 16.0, 4))
}

/// Formats with at most `digits` decimals, without trailing zeros.
fn num(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// The blur radius of the first shadow in a computed `box-shadow` (`rgba(...) 0px 4px 12px 0px`).
fn shadow_blur(v: &str) -> f64 {
    let without_colors: String = {
        let mut depth = 0;
        v.chars()
            .filter(|c| {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        return false;
                    }
                    _ => {}
                }
                depth == 0
            })
            .collect()
    };
    let lengths: Vec<f64> = without_colors
        .split(',')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .filter_map(px)
        .collect();
    lengths.get(2).copied().unwrap_or(0.0)
}

/// Parses `#rrggbb` or `rgb(r g b / a)` (the two forms extract.js emits).
fn rgba(c: &str) -> Option<(f64, f64, f64, f64)> {
    if let Some(h) = c.strip_prefix('#') {
        if h.len() != 6 {
            return None;
        }
        let ch = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(f64::from);
        return Some((ch(0)?, ch(2)?, ch(4)?, 1.0));
    }
    let inner = c.strip_prefix("rgb(")?.strip_suffix(')')?;
    let nums: Vec<f64> = inner
        .split([' ', '/'])
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    match nums[..] {
        [r, g, b, a] => Some((r, g, b, a)),
        [r, g, b] => Some((r, g, b, 1.0)),
        _ => None,
    }
}

/// HSL saturation, 0–1.
fn saturation(r: f64, g: f64, b: f64) -> f64 {
    let (r, g, b) = (r / 255.0, g / 255.0, b / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if max - min < 1e-9 {
        return 0.0;
    }
    (max - min) / (1.0 - (2.0 * l - 1.0).abs()).max(1e-9)
}

// ---------------------------------------------------------------------------------------------
// The pack's files.

struct Pack<'a> {
    target: &'a Target,
    captured_at: &'a str,
    desktop: &'a Extract,
    mobile: &'a Extract,
    theme: &'a Theme,
    dir_name: String,
}

impl Pack<'_> {
    fn theme_css(&self) -> String {
        let t = self.theme;
        let mut s = String::new();
        let _ = writeln!(
            s,
            "/* Design tokens captured by `rusty capture` from {} on {}.\n   Tokens only: no text, images, logos or fonts were copied.\n   Use it from app/globals.css, on the line after `@import \"tailwindcss\"`:\n     @import \"../design/refs/{}/theme.css\";\n*/\n@theme {{",
            self.target.url, self.captured_at, self.dir_name
        );
        let line = |s: &mut String, tok: &Token| {
            if tok.note.is_empty() {
                let _ = writeln!(s, "  --{}: {};", tok.name, tok.value);
            } else {
                let _ = writeln!(s, "  --{}: {}; /* {} */", tok.name, tok.value, tok.note);
            }
        };
        let _ = writeln!(s, "  /* Colours */");
        t.colors.iter().for_each(|tok| line(&mut s, tok));
        if !t.fonts.is_empty() {
            let _ = writeln!(s, "\n  /* Fonts: not downloaded. Self-host the family in public/fonts/ if its licence allows, or pick a similar open font. */");
            t.fonts.iter().for_each(|tok| line(&mut s, tok));
        }
        if !t.text.is_empty() {
            let _ = writeln!(s, "\n  /* Type scale (text-*) */");
            for (tok, extra, _, _) in &t.text {
                line(&mut s, tok);
                extra.iter().for_each(|e| line(&mut s, e));
            }
        }
        let _ = writeln!(
            s,
            "\n  /* Spacing unit: p-1 = {}px, p-4 = {}px */",
            num(t.spacing_base, 1),
            num(t.spacing_base * 4.0, 1)
        );
        let _ = writeln!(s, "  --spacing: {};", rem(t.spacing_base));
        if !t.radii.is_empty() {
            let _ = writeln!(s, "\n  /* Radii (rounded-*) */");
            t.radii.iter().for_each(|(tok, _, _)| line(&mut s, tok));
        }
        if !t.shadows.is_empty() {
            let _ = writeln!(s, "\n  /* Shadows (shadow-*) */");
            t.shadows.iter().for_each(|(tok, _)| line(&mut s, tok));
        }
        if !t.breakpoints.is_empty() {
            let _ = writeln!(
                s,
                "\n  /* Breakpoints (sm:, md:, ...) from the site's media queries */"
            );
            t.breakpoints
                .iter()
                .for_each(|(tok, _, _)| line(&mut s, tok));
        }
        s.push_str("}\n");
        s
    }

    fn tokens_json(&self) -> Value {
        let t = self.theme;
        let x = self.desktop;
        let shares = |r: &Ranked, key: &str| {
            let total: f64 = r.iter().map(|c| c.1).sum::<f64>().max(1.0);
            r.iter()
                .take(12)
                .map(|(v, n)| json!({ key: v, "share": round(n / total, 3) }))
                .collect::<Vec<_>>()
        };
        json!({
            "source": {
                "url": self.target.url,
                "capturedAt": self.captured_at,
                "tool": format!("rusty capture {}", env!("CARGO_PKG_VERSION")),
                "note": "Design tokens from computed styles. No text, images, logos or fonts were copied.",
            },
            "viewports": {
                "desktop": { "width": 1440, "pageHeight": self.desktop.page.height, "sections": self.desktop.sections.len() },
                "mobile": { "width": 390, "pageHeight": self.mobile.page.height, "sections": self.mobile.sections.len() },
            },
            "colors": {
                "roles": t.colors.iter().map(|tok| (tok.name.trim_start_matches("color-").to_string(), json!(tok.value))).collect::<serde_json::Map<_, _>>(),
                "text": shares(&x.colors.text, "value"),
                "textOnPage": shares(&x.colors.text_on_page, "value"),
                "background": shares(&x.colors.background, "value"),
                "border": shares(&x.colors.border, "value"),
                "accent": shares(&x.colors.accent, "value"),
            },
            "fonts": {
                "body": shares(&x.fonts.body, "family"),
                "heading": shares(&x.fonts.heading, "family"),
                "mono": shares(&x.fonts.mono, "family"),
            },
            "typeScale": t.text.iter().map(|(tok, extra, s, share)| json!({
                "token": tok.name,
                "px": s.size,
                "rem": tok.value,
                "lineHeight": s.line_heights.first().map(|l| l.0.clone()),
                "weights": s.weights.iter().map(|w| w.0.clone()).collect::<Vec<_>>(),
                "letterSpacing": s.letter_spacing.first().map(|l| l.0.clone()),
                "tags": s.tags,
                "share": round(*share, 3),
                "theme": extra.iter().map(|e| (e.name.clone(), json!(e.value))).collect::<serde_json::Map<_, _>>(),
            })).collect::<Vec<_>>(),
            "spacing": {
                "unitPx": t.spacing_base,
                "onGrid": round(t.spacing_share, 3),
                "common": t.spacing_steps.iter().map(|(v, share)| json!({
                    "px": v,
                    "step": num(v / t.spacing_base, 2),
                    "share": round(*share, 3),
                })).collect::<Vec<_>>(),
            },
            "radii": t.radii.iter().map(|(tok, p, share)| json!({ "token": tok.name, "px": p, "share": round(*share, 3) })).collect::<Vec<_>>(),
            "shadows": t.shadows.iter().map(|(tok, share)| json!({ "token": tok.name, "value": tok.value, "share": round(*share, 3) })).collect::<Vec<_>>(),
            "breakpoints": t.breakpoints.iter().map(|(tok, p, rules)| json!({ "token": tok.name, "px": p, "rem": tok.value, "rules": rules })).collect::<Vec<_>>(),
        })
    }

    fn layout_md(&self) -> String {
        let d = self.desktop;
        let mut s = String::new();
        let _ = writeln!(s, "# Layout: {}\n", self.dir_name);
        let _ = writeln!(
            s,
            "Captured from {} on {}. Desktop is 1440 px wide ({} px tall, `desktop.png`); mobile is 390 px wide ({} px tall, `mobile.png`).\n",
            self.target.url,
            self.captured_at,
            num(d.page.height, 0),
            num(self.mobile.page.height, 0)
        );
        let _ = writeln!(
            s,
            "Text below is **placeholder text of the same length** as the original; the site's words were not copied. Images, logos and icons are listed by role and size only. Bring your own content.\n"
        );
        let n = d.sections.len();
        for (i, sec) in d.sections.iter().enumerate() {
            let _ = writeln!(
                s,
                "## {}. {} · `<{}>` · y {} → {} ({} px)\n",
                i + 1,
                section_role(sec, i, n, d.page.height),
                sec.tag,
                num(sec.y, 0),
                num(sec.y + sec.height, 0),
                num(sec.height, 0)
            );
            let mut box_line = format!(
                "- Box: {} px wide, content {} px{}",
                num(sec.width, 0),
                num(sec.content_width, 0),
                if sec.centered { ", centered" } else { "" }
            );
            if sec.padding_y.0 > 0.0 || sec.padding_y.1 > 0.0 {
                let _ = write!(
                    box_line,
                    ", padding {} / {} px",
                    num(sec.padding_y.0, 0),
                    num(sec.padding_y.1, 0)
                );
            }
            if let Some(display) = &sec.display {
                let _ = write!(box_line, ", {display}");
            }
            if sec.sticky {
                box_line.push_str(", fixed/sticky");
            }
            let _ = writeln!(s, "{box_line}");
            let mut bg = sec
                .background
                .clone()
                .map(|c| format!("`{c}`"))
                .unwrap_or_else(|| "page background".into());
            if let Some(img) = &sec.background_image {
                let _ = write!(bg, " + {img}");
            }
            let _ = writeln!(s, "- Background: {bg}");
            if let Some(ink) = &sec.text {
                let _ = writeln!(s, "- Text colour: `{ink}`");
            }
            if sec.columns > 1 {
                let widths: Vec<String> = sec
                    .column_widths
                    .iter()
                    .map(|w| format!("{}%", num(*w, 0)))
                    .collect();
                let _ = writeln!(s, "- Columns: {} ({})", sec.columns, widths.join(" / "));
            } else {
                let _ = writeln!(s, "- Columns: 1");
            }
            let _ = writeln!(s, "- Text alignment: {}", sec.align);
            for h in &sec.headings {
                let mut style = format!("{}/{}", h.size, h.weight);
                if h.transform != "none" && !h.transform.is_empty() {
                    let _ = write!(style, ", {}", h.transform);
                }
                if h.align != sec.align && !h.align.is_empty() {
                    let _ = write!(style, ", {}", h.align.replace("start", "left"));
                }
                let _ = writeln!(
                    s,
                    "- h{} ({style}): \"{}\" ({} chars)",
                    h.level,
                    preview(placeholder(h.chars as usize, true)),
                    num(h.chars, 0)
                );
            }
            if !sec.paragraphs.is_empty() {
                let lens: Vec<String> = sec.paragraphs.iter().take(8).map(|n| num(*n, 0)).collect();
                let more = if sec.paragraphs.len() > 8 {
                    ", ..."
                } else {
                    ""
                };
                let first = sec.paragraphs[0] as usize;
                let _ = writeln!(
                    s,
                    "- Paragraphs: {} (chars: {}{more}), e.g. \"{}\"",
                    sec.paragraphs.len(),
                    lens.join(", "),
                    preview(placeholder(first, true))
                );
            }
            if !sec.nav_links.is_empty() {
                let items: Vec<String> = sec
                    .nav_links
                    .iter()
                    .take(10)
                    .map(|n| match *n as usize {
                        0 => "(icon)".to_string(),
                        n => format!("\"{}\"", placeholder(n, true)),
                    })
                    .collect();
                let _ = writeln!(
                    s,
                    "- Nav: {} links: {}",
                    sec.nav_links.len(),
                    items.join(" · ")
                );
            }
            if !sec.buttons.is_empty() {
                let items: Vec<String> = sec
                    .buttons
                    .iter()
                    .map(|b| {
                        let mut d = format!("\"{}\"", placeholder(b.chars as usize, true));
                        let mut style = Vec::new();
                        if let Some(bg) = &b.background {
                            style.push(format!("bg {bg}"));
                        }
                        if let Some(c) = &b.color {
                            style.push(format!("text {c}"));
                        }
                        if b.border {
                            style.push("border".into());
                        }
                        if b.radius != "0px" && !b.radius.is_empty() {
                            style.push(format!("radius {}", b.radius));
                        }
                        if !style.is_empty() {
                            let _ = write!(d, " ({})", style.join(", "));
                        }
                        d
                    })
                    .collect();
                let _ = writeln!(s, "- Buttons: {}", items.join("; "));
            }
            let mut counts = Vec::new();
            if sec.links > 0.0 {
                counts.push(format!("{} links", num(sec.links, 0)));
            }
            if sec.list_items > 0.0 {
                counts.push(format!("{} list items", num(sec.list_items, 0)));
            }
            if sec.inputs > 0.0 {
                counts.push(format!("{} form fields", num(sec.inputs, 0)));
            }
            if !counts.is_empty() {
                let _ = writeln!(s, "- Also: {}", counts.join(", "));
            }
            if !sec.media.is_empty() {
                let items: Vec<String> = sec
                    .media
                    .iter()
                    .map(|m| format!("{} {}×{} ({})", m.role, num(m.w, 0), num(m.h, 0), m.kind))
                    .collect();
                let more = if sec.media_total > sec.media.len() as f64 {
                    format!(
                        " and {} more",
                        num(sec.media_total - sec.media.len() as f64, 0)
                    )
                } else {
                    String::new()
                };
                let _ = writeln!(s, "- Media (not downloaded): {}{more}", items.join(", "));
            }
            s.push('\n');
        }
        let m = self.mobile;
        let _ = writeln!(s, "## Mobile (390 px)\n");
        let _ = writeln!(s, "| # | Section | Height | Columns | Alignment |");
        let _ = writeln!(s, "|---|---|---|---|---|");
        for (i, sec) in m.sections.iter().enumerate() {
            let _ = writeln!(
                s,
                "| {} | {} `<{}>` | {} px | {} | {} |",
                i + 1,
                section_role(sec, i, m.sections.len(), m.page.height),
                sec.tag,
                num(sec.height, 0),
                sec.columns,
                sec.align
            );
        }
        s
    }

    fn readme(&self) -> String {
        let t = self.theme;
        let mut s = String::new();
        let _ = writeln!(s, "# Design reference: {}\n", self.dir_name);
        let _ = writeln!(
            s,
            "Captured by `rusty capture` from {} on {}. Use it to rebuild this site's **style and structure** with Rusty components and Tailwind, filled with **the person's own content**.\n",
            self.target.url, self.captured_at
        );
        s.push_str(
            "## Never copy content\n\n\
            This pack deliberately holds no text, images, logos, icons or fonts from the site. Do not fetch them\n\
            either. Use the person's own words, images and brand; where they have none yet, write neutral\n\
            placeholder copy and leave image slots with the recorded sizes. Do not reproduce the site's logo or\n\
            trademarks.\n\n\
            ## Files\n\n\
            | File | What it is |\n|---|---|\n\
            | `desktop.png` | full-page screenshot, 1440 px wide: the source of truth for the look |\n\
            | `mobile.png` | full-page screenshot, 390 px wide |\n\
            | `layout.md` | section-by-section outline: order, heights, columns, alignment, headings (placeholder text of the same length), buttons, media sizes |\n\
            | `tokens.json` | colours, fonts, type scale, spacing, radii, shadows and breakpoints from computed styles, with how much each is used |\n\
            | `theme.css` | the tokens as a Tailwind v4 `@theme` block |\n\n\
            ## How to use it\n\n",
        );
        let _ = writeln!(
            s,
            "1. Look at `desktop.png` and `mobile.png` first. Read `layout.md` for the measurements.\n\
2. Import the tokens. In `app/globals.css`, on the line right after `@import \"tailwindcss\" ...;`, add:\n\n   ```css\n   @import \"../design/refs/{}/theme.css\";\n   ```\n\n   A later `@theme` block in `globals.css` wins where names clash (`--font-sans`, `--color-accent`, ...):\n   delete those lines there to use the captured values.\n\
3. Build one `#[component]` per section in `layout.md` (in `src/`), in the same order, with the recorded\n   columns, alignment and spacing. Use the token utilities below, not hard-coded colours.\n\
4. Make it responsive: compare with `mobile.png` and the mobile table at the end of `layout.md`.\n\
5. Fill it with the person's own content, then check it with `rusty dev` and compare screenshots side by side.\n",
            self.dir_name
        );
        let _ = writeln!(s, "## Tokens → utilities\n");
        let _ = writeln!(s, "| Token | Value | Use |\n|---|---|---|");
        for c in &t.colors {
            let name = c.name.trim_start_matches("color-");
            let _ = writeln!(
                s,
                "| `--{}` | `{}` | `bg-{name}`, `text-{name}`, `border-{name}` |",
                c.name, c.value
            );
        }
        for f in &t.fonts {
            let name = f.name.trim_start_matches("font-");
            let _ = writeln!(
                s,
                "| `--{}` | `{}` | `font-{name}` |",
                f.name,
                f.value.replace('|', "\\|")
            );
        }
        for (tok, _, _, _) in &t.text {
            let _ = writeln!(
                s,
                "| `--{}` | {} ({}) | `{}` |",
                tok.name, tok.value, tok.note, tok.name
            );
        }
        let _ = writeln!(
            s,
            "| `--spacing` | {} | `p-4` = {} px, `gap-6` = {} px |",
            rem(t.spacing_base),
            num(t.spacing_base * 4.0, 1),
            num(t.spacing_base * 6.0, 1)
        );
        for (tok, _, _) in &t.radii {
            let name = tok.name.trim_start_matches("radius-");
            let _ = writeln!(
                s,
                "| `--{}` | {} ({}) | `rounded-{name}` |",
                tok.name, tok.value, tok.note
            );
        }
        for (tok, _) in &t.shadows {
            let name = tok.name.trim_start_matches("shadow-");
            let _ = writeln!(s, "| `--{}` | see theme.css | `shadow-{name}` |", tok.name);
        }
        for (tok, _, _) in &t.breakpoints {
            let name = tok.name.trim_start_matches("breakpoint-");
            let _ = writeln!(
                s,
                "| `--{}` | {} ({}) | `{name}:` |",
                tok.name, tok.value, tok.note
            );
        }
        if !t.spacing_steps.is_empty() {
            let common: Vec<String> = t
                .spacing_steps
                .iter()
                .map(|(v, _)| format!("{}px (`{}`)", num(*v, 0), num(v / t.spacing_base, 2)))
                .collect();
            let _ = writeln!(
                s,
                "\nCommon spacing values and their Tailwind steps: {}.",
                common.join(", ")
            );
        }
        s.push_str(
            "\nFonts are named, not included. If a family is not free to use, pick a similar open font and\n\
            self-host it in `public/fonts/`. The screenshots are for reference only; never ship them in the app.\n",
        );
        s
    }
}

fn section_role(sec: &Section, i: usize, n: usize, page_height: f64) -> String {
    if let Some(
        l @ ("header" | "nav" | "footer" | "aside" | "form" | "banner" | "contentinfo"
        | "navigation"),
    ) = sec.landmark.as_deref()
    {
        return l.to_string();
    }
    let guess = if i == 0 && (!sec.nav_links.is_empty() || sec.height < 160.0) && n > 1 {
        "header"
    } else if i + 1 == n
        && n > 1
        && sec.links >= 3.0
        && sec.height < page_height * 0.4
        && sec.headings.iter().all(|h| h.level > 1)
    {
        "footer"
    } else if sec.headings.iter().any(|h| h.level == 1) {
        "hero"
    } else if sec.columns >= 3 {
        "grid"
    } else if sec
        .media
        .iter()
        .any(|m| m.role == "hero" || m.role == "background")
    {
        "media"
    } else if sec.inputs > 0.0 {
        "form"
    } else {
        "content"
    };
    guess.to_string()
}

const LOREM: &str = "lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua ut enim ad minim veniam quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur ";

/// Placeholder text of exactly `chars` characters.
fn placeholder(chars: usize, capitalize: bool) -> String {
    let mut s: String = LOREM.chars().cycle().take(chars).collect();
    if s.ends_with(' ') {
        s.pop();
        s.push('.');
    }
    if capitalize {
        if let Some(first) = s.get(..1) {
            s = first.to_ascii_uppercase() + &s[1..];
        }
    }
    s
}

/// Shortens long placeholder text for the outline.
fn preview(s: String) -> String {
    if s.chars().count() > 80 {
        let cut: String = s.chars().take(77).collect();
        format!("{cut}…")
    } else {
        s
    }
}

fn round(v: f64, digits: i32) -> f64 {
    let f = 10f64.powi(digits);
    (v * f).round() / f
}

/// The current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's days-to-civil algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}
