//! `[i18n]` in `rusty.toml` and the message catalogs in `messages/{locale}.toml`: read by
//! the build script (checked, baked into `app()`) and by the `t!` and `href!` macros.
//!
//! ```toml
//! # rusty.toml
//! [i18n]
//! locales = ["en", "fr"]
//! default_locale = "en"     # optional: the first locale
//! prefix_default = false    # optional: true puts the default locale under /en/ too
//! base_url = "https://example.com"  # optional: absolute hreflang URLs
//! ```
//!
//! ```toml
//! # messages/en.toml
//! [home]
//! title = "Hello, {name}!"
//! items = { one = "{count} item", other = "{count} items" }
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::{err, BuildError};

/// The config file, at the crate root.
pub const CONFIG_FILE: &str = "rusty.toml";
/// The message catalogs folder, next to the config file.
pub const MESSAGES_DIR: &str = "messages";
/// The CLDR plural categories a plural message may define.
pub const PLURAL_CATEGORIES: &[&str] = &["zero", "one", "two", "few", "many", "other"];

/// `[i18n]` from `rusty.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// The folder holding `rusty.toml` and `messages/`.
    pub root: PathBuf,
    /// Every locale, in file order.
    pub locales: Vec<String>,
    /// The default locale (one of `locales`).
    pub default_locale: String,
    /// Whether the default locale is prefixed too.
    pub prefix_default: bool,
    /// The site's origin, for absolute `hreflang` URLs.
    pub base_url: Option<String>,
}

impl Config {
    /// The `I18n` value the generated `app()` passes to `App::with_i18n`.
    pub fn codegen(&self) -> String {
        let locales: Vec<String> = self.locales.iter().map(|l| format!("{l:?}")).collect();
        let mut out = format!(
            "::rusty::I18n::new(&[{}], {:?})",
            locales.join(", "),
            self.default_locale
        );
        if self.prefix_default {
            out.push_str(".prefix_default(true)");
        }
        if let Some(url) = &self.base_url {
            out.push_str(&format!(".base_url({url:?})"));
        }
        out
    }
}

/// Whether `tag` looks like a BCP 47 language tag: `en`, `fr-CA`, `pt-BR`, `zh-Hant`.
pub fn valid_tag(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let lang = parts.next().unwrap_or("");
    (2..=3).contains(&lang.len())
        && lang.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// 1-based line of byte `offset` in `text`.
fn line_of(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].matches('\n').count() + 1
}

fn toml_error(code: &'static str, file: &str, text: &str, e: &toml::de::Error) -> BuildError {
    let line = e.span().map_or(0, |s| line_of(text, s.start));
    err(code, file, line, format!("invalid TOML: {}", e.message()))
}

/// Reads `[i18n]` from `root/rusty.toml`. `Ok(None)`: no file, or no `[i18n]` table.
pub fn load_config(root: &Path) -> Result<Option<Config>, BuildError> {
    let path = root.join(CONFIG_FILE);
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| err("RUSTY-E150", CONFIG_FILE, 0, format!("cannot read: {e}")))?;
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| toml_error("RUSTY-E150", CONFIG_FILE, &text, &e))?;
    let Some(i18n) = table.get("i18n") else {
        return Ok(None);
    };
    let bad = |msg: String| err("RUSTY-E150", CONFIG_FILE, 0, msg);
    let toml::Value::Table(i18n) = i18n else {
        return Err(bad("`i18n` must be a table: write `[i18n]`".into()));
    };
    for key in i18n.keys() {
        if !matches!(
            key.as_str(),
            "locales" | "default_locale" | "prefix_default" | "base_url"
        ) {
            return Err(bad(format!(
                "unknown key `{key}` in [i18n]: it takes `locales`, `default_locale`, `prefix_default` and `base_url`"
            )));
        }
    }
    let Some(toml::Value::Array(list)) = i18n.get("locales") else {
        return Err(bad(
            "[i18n] needs `locales = [\"en\", \"fr\"]` (a list of language tags)".into(),
        ));
    };
    let mut locales: Vec<String> = Vec::new();
    for v in list {
        let Some(tag) = v.as_str() else {
            return Err(bad(format!(
                "`locales` holds `{v}`: write language tags as strings"
            )));
        };
        if !valid_tag(tag) {
            return Err(bad(format!(
                "`{tag}` is not a language tag: use `en`, `fr`, `pt-BR`, `zh-Hant`"
            )));
        }
        if locales.iter().any(|l| l == tag) {
            return Err(bad(format!("`{tag}` is listed twice in `locales`")));
        }
        locales.push(tag.to_string());
    }
    if locales.is_empty() {
        return Err(bad(
            "`locales` is empty: list at least one language tag".into()
        ));
    }
    let default_locale = match i18n.get("default_locale") {
        None => locales[0].clone(),
        Some(toml::Value::String(d)) if locales.contains(d) => d.clone(),
        Some(toml::Value::String(d)) => {
            return Err(bad(format!(
                "default_locale `{d}` is not in `locales` ({})",
                locales.join(", ")
            )))
        }
        Some(v) => return Err(bad(format!("default_locale must be a string, not `{v}`"))),
    };
    let prefix_default = match i18n.get("prefix_default") {
        None => false,
        Some(toml::Value::Boolean(b)) => *b,
        Some(v) => {
            return Err(bad(format!(
                "prefix_default must be true or false, not `{v}`"
            )))
        }
    };
    let base_url = match i18n.get("base_url") {
        None => None,
        Some(toml::Value::String(u)) if u.starts_with("https://") || u.starts_with("http://") => {
            Some(u.trim_end_matches('/').to_string())
        }
        Some(v) => {
            return Err(bad(format!(
                "base_url must be an http(s) origin like \"https://example.com\", not `{v}`"
            )))
        }
    };
    Ok(Some(Config {
        root: root.to_path_buf(),
        locales,
        default_locale,
        prefix_default,
        base_url,
    }))
}

/// Finds `rusty.toml` with an `[i18n]` table: `RUSTY_I18N_ROOT` (a folder) if set, else
/// `start` and its parents (the islands crate lives in `.rusty/islands-crate/` below the app).
pub fn find_config(start: &Path) -> Result<Option<Config>, BuildError> {
    if let Ok(root) = std::env::var("RUSTY_I18N_ROOT") {
        if !root.is_empty() {
            return load_config(Path::new(&root));
        }
    }
    let mut dir = Some(start);
    while let Some(d) = dir {
        if d.join(CONFIG_FILE).is_file() {
            if let Some(config) = load_config(d)? {
                return Ok(Some(config));
            }
        }
        dir = d.parent();
    }
    Ok(None)
}

/// A piece of a message: literal text or a `{placeholder}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Literal text (`{{`/`}}` already unescaped).
    Text(String),
    /// `{name}`
    Arg(String),
}

/// Splits a message into pieces. `{{` and `}}` are literal braces.
pub fn pieces(text: &str) -> Result<Vec<Piece>, String> {
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                lit.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                lit.push('}');
            }
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => name.push(c),
                        None => return Err("a `{` is never closed (write `{{` for a brace)".into()),
                    }
                }
                let name = name.trim().to_string();
                let ok = name
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !ok {
                    return Err(format!(
                        "`{{{name}}}` is not a placeholder: use `{{name}}` with an identifier (write `{{{{` for a brace)"
                    ));
                }
                if !lit.is_empty() {
                    out.push(Piece::Text(std::mem::take(&mut lit)));
                }
                out.push(Piece::Arg(name));
            }
            '}' => return Err("a lone `}` (write `}}` for a brace)".into()),
            c => lit.push(c),
        }
    }
    if !lit.is_empty() {
        out.push(Piece::Text(lit));
    }
    Ok(out)
}

/// One message of a catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A plain message.
    Text(Vec<Piece>),
    /// A plural message: category (`one`, `other`, ...) → text. Always has `other`.
    Plural(BTreeMap<String, Vec<Piece>>),
}

impl Message {
    /// Every placeholder the message uses (in any plural form).
    pub fn args(&self) -> BTreeSet<String> {
        let names = |p: &[Piece]| -> Vec<String> {
            p.iter()
                .filter_map(|p| match p {
                    Piece::Arg(a) => Some(a.clone()),
                    Piece::Text(_) => None,
                })
                .collect()
        };
        match self {
            Message::Text(p) => names(p).into_iter().collect(),
            Message::Plural(forms) => forms.values().flat_map(|p| names(p)).collect(),
        }
    }
}

/// `messages/{locale}.toml`, flattened to dotted keys.
#[derive(Clone, Debug)]
pub struct Catalog {
    /// The locale.
    pub locale: String,
    /// `messages/fr.toml`
    pub file: String,
    /// The absolute path (`t!` tracks it so edits rebuild).
    pub abs: PathBuf,
    /// `home.title` → message.
    pub messages: BTreeMap<String, Message>,
    /// Keys that are groups of messages (`home`).
    pub groups: BTreeSet<String>,
    /// The line of each key, for errors.
    pub lines: BTreeMap<String, usize>,
}

/// Reads every locale's catalog. A missing `messages/` folder is no catalogs at all; once
/// it exists, every locale needs its file (`RUSTY-E151`).
pub fn load_catalogs(config: &Config) -> Result<Vec<Catalog>, BuildError> {
    let dir = config.root.join(MESSAGES_DIR);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    config
        .locales
        .iter()
        .map(|locale| load_catalog(config, locale))
        .collect()
}

fn load_catalog(config: &Config, locale: &str) -> Result<Catalog, BuildError> {
    let file = format!("{MESSAGES_DIR}/{locale}.toml");
    let abs = config.root.join(&file);
    if !abs.is_file() {
        return Err(err(
            "RUSTY-E151",
            &file,
            0,
            format!("locale `{locale}` has no messages file: create {file}"),
        ));
    }
    let text = std::fs::read_to_string(&abs)
        .map_err(|e| err("RUSTY-E151", &file, 0, format!("cannot read: {e}")))?;
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| toml_error("RUSTY-E151", &file, &text, &e))?;
    let mut catalog = Catalog {
        locale: locale.to_string(),
        file: file.clone(),
        abs,
        messages: BTreeMap::new(),
        groups: BTreeSet::new(),
        lines: BTreeMap::new(),
    };
    flatten(&table, "", &text, &mut catalog)?;
    Ok(catalog)
}

/// The line where `key` (its last part) is defined, best effort.
fn key_line(text: &str, key: &str) -> usize {
    let last = key.rsplit('.').next().unwrap_or(key);
    text.lines()
        .position(|l| {
            let t = l.trim_start();
            t.strip_prefix(last)
                .or_else(|| t.strip_prefix(&format!("\"{last}\"")))
                .is_some_and(|r| r.trim_start().starts_with('='))
                || t.starts_with(&format!("[{key}]"))
        })
        .map_or(0, |i| i + 1)
}

fn flatten(
    table: &toml::Table,
    prefix: &str,
    text: &str,
    out: &mut Catalog,
) -> Result<(), BuildError> {
    for (k, v) in table {
        let key = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        let line = key_line(text, &key);
        out.lines.insert(key.clone(), line);
        let bad = |msg: String| err("RUSTY-E151", &out.file, line, msg);
        match v {
            toml::Value::String(s) => {
                let p = pieces(s).map_err(|m| bad(format!("`{key}`: {m}")))?;
                out.messages.insert(key, Message::Text(p));
            }
            toml::Value::Table(t) if !t.is_empty() && t.keys().all(|k| PLURAL_CATEGORIES.contains(&k.as_str())) => {
                if !t.contains_key("other") {
                    return Err(bad(format!(
                        "plural message `{key}` has no `other` form: every plural message needs `other = \"…\"`"
                    )));
                }
                let mut forms = BTreeMap::new();
                for (cat, text) in t {
                    let Some(s) = text.as_str() else {
                        return Err(bad(format!("`{key}.{cat}` must be a string")));
                    };
                    let p = pieces(s).map_err(|m| bad(format!("`{key}.{cat}`: {m}")))?;
                    forms.insert(cat.clone(), p);
                }
                out.messages.insert(key, Message::Plural(forms));
            }
            toml::Value::Table(t) => {
                out.groups.insert(key.clone());
                flatten(t, &key, text, out)?;
            }
            other => {
                return Err(bad(format!(
                    "`{key}` is `{other}`: a message is a string, or a table of plural forms (`one`, `other`, ...)"
                )))
            }
        }
    }
    Ok(())
}

/// `RUSTY-E156`: a top-level folder of `app/` named like a locale would be hidden by it.
pub fn check_routes(config: &Config, routes: &[crate::Route]) -> Result<(), BuildError> {
    for r in routes {
        let first = r
            .path
            .trim_start_matches('/')
            .split('/')
            .next()
            .unwrap_or("");
        if let Some(l) = config.locales.iter().find(|l| l.as_str() == first) {
            return Err(err(
                "RUSTY-E156",
                &r.file,
                0,
                format!(
                    "`{}` starts with `/{l}`, which is a locale in rusty.toml: `/{l}/…` URLs serve every page in that locale, so this route is unreachable; rename the folder",
                    r.path
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pieces() {
        assert_eq!(
            pieces("Hi {name}, {{x}}!").unwrap(),
            vec![
                Piece::Text("Hi ".into()),
                Piece::Arg("name".into()),
                Piece::Text(", {x}!".into())
            ]
        );
        assert!(pieces("{oops").is_err());
        assert!(pieces("a } b").is_err());
        assert!(pieces("{1x}").is_err());
    }

    #[test]
    fn tags() {
        assert!(valid_tag("en"));
        assert!(valid_tag("pt-BR"));
        assert!(valid_tag("zh-Hant"));
        assert!(!valid_tag("english"));
        assert!(!valid_tag("e"));
        assert!(!valid_tag("en_US"));
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rusty-i18n-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("messages")).unwrap();
        dir
    }

    #[test]
    fn loads_config_and_catalogs() {
        let dir = temp("ok");
        std::fs::write(
            dir.join("rusty.toml"),
            "[i18n]\nlocales = [\"en\", \"fr\"]\nprefix_default = true\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("messages/en.toml"),
            "[home]\ntitle = \"Hi {name}\"\nitems = { one = \"{count} item\", other = \"{count} items\" }\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("messages/fr.toml"),
            "[home]\ntitle = \"Salut {name}\"\n",
        )
        .unwrap();
        let config = load_config(&dir).unwrap().unwrap();
        assert_eq!(config.default_locale, "en");
        assert!(config.prefix_default);
        assert_eq!(
            config.codegen(),
            "::rusty::I18n::new(&[\"en\", \"fr\"], \"en\").prefix_default(true)"
        );
        let cats = load_catalogs(&config).unwrap();
        assert_eq!(cats.len(), 2);
        assert!(cats[0].groups.contains("home"));
        assert!(matches!(cats[0].messages["home.items"], Message::Plural(_)));
        assert_eq!(cats[0].lines["home.title"], 2);
        assert_eq!(
            cats[0].messages["home.items"]
                .args()
                .into_iter()
                .collect::<Vec<_>>(),
            ["count"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_config_and_catalogs() {
        let dir = temp("bad");
        let cfg = |body: &str| {
            std::fs::write(dir.join("rusty.toml"), body).unwrap();
            load_config(&dir)
        };
        assert_eq!(
            cfg("[i18n]\nlocales = []\n").unwrap_err().code,
            "RUSTY-E150"
        );
        assert_eq!(
            cfg("[i18n]\nlocales = [\"english\"]\n").unwrap_err().code,
            "RUSTY-E150"
        );
        assert_eq!(
            cfg("[i18n]\nlocales = [\"en\"]\ndefault_locale = \"fr\"\n")
                .unwrap_err()
                .code,
            "RUSTY-E150"
        );
        assert_eq!(
            cfg("[i18n]\nlocales = [\"en\"]\nlocale = 1\n")
                .unwrap_err()
                .code,
            "RUSTY-E150"
        );
        assert!(cfg("[other]\nx = 1\n").unwrap().is_none());
        let config = cfg("[i18n]\nlocales = [\"en\", \"fr\"]\n")
            .unwrap()
            .unwrap();
        std::fs::write(dir.join("messages/en.toml"), "a = \"x\"\n").unwrap();
        let e = load_catalogs(&config).unwrap_err();
        assert_eq!(
            (e.code, e.file.as_str()),
            ("RUSTY-E151", "messages/fr.toml")
        );
        std::fs::write(dir.join("messages/fr.toml"), "a = { one = \"x\" }\n").unwrap();
        let e = load_catalogs(&config).unwrap_err();
        assert!(e.message.contains("no `other` form"), "{e}");
        std::fs::write(dir.join("messages/fr.toml"), "\n\na = \"{x\"\n").unwrap();
        let e = load_catalogs(&config).unwrap_err();
        assert_eq!(e.line, 3, "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
