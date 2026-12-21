//! Forms and Server Actions.
//!
//! * **Parsing.** [`Request::form`](crate::Request::form) deserializes an
//!   `application/x-www-form-urlencoded` or `multipart/form-data` body (or the query of a
//!   `GET`) into any `serde` type: repeated keys fill a `Vec`, a checkbox is a `bool`
//!   (`#[serde(default)]`, since an unchecked box sends nothing), an empty field is `None`
//!   for an `Option`. [`Request::multipart`](crate::Request::multipart) also gives the
//!   uploaded files as [`FilePart`]s.
//! * **Limits.** The whole body: `RUSTY_MAX_BODY` (default 10 MiB), enforced by [`App`](crate::App)
//!   and by the native and Workers adapters while they read it (`413`, `RUSTY-E014`). Each
//!   uploaded file: `RUSTY_MAX_FILE_SIZE` (default 5 MiB, `413`, `RUSTY-E016`). A body that is
//!   not a well-formed form is `400` (`RUSTY-E015`).
//! * **Server Actions.** `page.rs` may export `pub async fn action(req: &Request) -> ActionResult`
//!   (a plain `POST` to the page) and named actions marked `#[action]` (`POST ?/name`, or a
//!   `_action=name` field). See [`ActionResult`] for what an action may answer, and
//!   [`ActionData`] for what the re-rendered page reads.
//! * **Validation.** Collect problems in [`FieldErrors`], return
//!   [`ActionResult::invalid`], and render them with [`field_error`], [`value`] and
//!   [`invalid`] next to each input.
//!
//! Actions reject cross-site posts by default (see `crate::csrf`): `#[action(csrf = false)]`
//! turns that off for one action (webhooks); `route.rs` handlers are never checked.

use std::fmt;

use serde::de::{self, DeserializeOwned, IntoDeserializer, Visitor};
use serde::Serialize;

use crate::error::{Error, Result};
use crate::http::{Request, Response};
use crate::view::View;

/// The default `RUSTY_MAX_BODY`: 10 MiB.
pub const DEFAULT_MAX_BODY: usize = 10 * 1024 * 1024;
/// The default `RUSTY_MAX_FILE_SIZE`: 5 MiB.
pub const DEFAULT_MAX_FILE_SIZE: usize = 5 * 1024 * 1024;
/// The most fields (or multipart parts) a form may have.
pub const MAX_FIELDS: usize = 1000;
/// The hidden field that names a [named action](ActionResult): `_action=create`.
pub const ACTION_FIELD: &str = "_action";

/// The largest request body the app accepts, in bytes (`RUSTY_MAX_BODY`).
pub fn max_body() -> usize {
    crate::config::size_var("RUSTY_MAX_BODY", DEFAULT_MAX_BODY)
}

/// The largest uploaded file accepted, in bytes (`RUSTY_MAX_FILE_SIZE`).
pub fn max_file_size() -> usize {
    crate::config::size_var("RUSTY_MAX_FILE_SIZE", DEFAULT_MAX_FILE_SIZE)
}

/// The `413` answered for a body over [`max_body`] (`RUSTY-E014`).
pub fn body_too_large(limit: usize) -> Response {
    Response::text(format!(
        "[RUSTY-E014] Payload Too Large: the request body is over the {limit}-byte limit (RUSTY_MAX_BODY)"
    ))
    .status(413)
}

fn malformed(why: impl fmt::Display) -> Error {
    Error::bad_request(format!("[RUSTY-E015] the form could not be read: {why}"))
}

// ------------------------------------------------------------------ content types

/// What kind of form body a request carries.
pub(crate) enum Kind {
    Urlencoded,
    Multipart(String),
}

/// The form kind from `Content-Type` (`None`: no type, read as urlencoded if the body is empty).
pub(crate) fn kind(content_type: Option<&str>, body_empty: bool) -> Result<Kind> {
    let Some(ct) = content_type else {
        return if body_empty {
            Ok(Kind::Urlencoded)
        } else {
            Err(unsupported("none"))
        };
    };
    let mut parts = ct.split(';');
    let media = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    match media.as_str() {
        "application/x-www-form-urlencoded" => Ok(Kind::Urlencoded),
        "multipart/form-data" => {
            let boundary = parts
                .filter_map(|p| p.split_once('='))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("boundary"))
                .map(|(_, v)| v.trim().trim_matches('"').to_string())
                .ok_or_else(|| malformed("multipart/form-data without a boundary"))?;
            if boundary.is_empty() || boundary.len() > 70 {
                return Err(malformed(
                    "the multipart boundary must be 1 to 70 characters",
                ));
            }
            Ok(Kind::Multipart(boundary))
        }
        _ => Err(unsupported(&media)),
    }
}

fn unsupported(media: &str) -> Error {
    Error::new(
        415,
        format!(
            "[RUSTY-E015] the form could not be read: expected application/x-www-form-urlencoded or multipart/form-data, got `{}`",
            media.escape_debug()
        ),
    )
}

// ------------------------------------------------------------------ urlencoded

/// The pairs of an `application/x-www-form-urlencoded` body or query string, decoded.
/// Fails (`RUSTY-E015`) on text that is not UTF-8 or more than [`MAX_FIELDS`] pairs.
pub fn parse_urlencoded(body: &[u8]) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for pair in body.split(|&b| b == b'&') {
        if pair.is_empty() {
            continue;
        }
        if out.len() == MAX_FIELDS {
            return Err(malformed(format!("more than {MAX_FIELDS} fields")));
        }
        let (k, v) = match pair.iter().position(|&b| b == b'=') {
            Some(i) => (&pair[..i], &pair[i + 1..]),
            None => (pair, &[][..]),
        };
        out.push((decode_component(k)?, decode_component(v)?));
    }
    Ok(out)
}

/// Decodes `%XX` and `+`; the result must be UTF-8.
fn decode_component(s: &[u8]) -> Result<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < s.len() => match (hex(s[i + 1]), hex(s[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h << 4 | l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).map_err(|_| malformed("a field is not UTF-8"))
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ------------------------------------------------------------------ multipart

/// A parsed `multipart/form-data` body: text fields and uploaded files, in order.
#[derive(Clone, Debug, Default)]
pub struct Multipart {
    fields: Vec<(String, String)>,
    files: Vec<FilePart>,
}

impl Multipart {
    /// The text fields, in order (a name may repeat).
    pub fn fields(&self) -> &[(String, String)] {
        &self.fields
    }

    /// The first text field called `name`.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// The uploaded files, in order. A file input left empty sends no file.
    pub fn files(&self) -> &[FilePart] {
        &self.files
    }

    /// The first file uploaded with the field `name`.
    pub fn file(&self, name: &str) -> Option<&FilePart> {
        self.files.iter().find(|f| f.name == name)
    }

    /// Every file uploaded with the field `name` (`<input type="file" multiple>`).
    pub fn files_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a FilePart> + 'a {
        self.files.iter().filter(move |f| f.name == name)
    }

    /// The text fields deserialized like [`Request::form`](crate::Request::form).
    pub fn form<T: DeserializeOwned>(&self) -> Result<T> {
        from_pairs(&self.fields)
    }

    /// The files, owned.
    pub fn into_files(self) -> Vec<FilePart> {
        self.files
    }
}

/// One uploaded file.
///
/// The field name, file name and content type come from the client: never use the file
/// name as a path (pick your own, e.g. a random ID plus [`FilePart::extension`]) and check
/// the type with [`FilePart::detected_type`] (from the file's first bytes), not
/// [`FilePart::content_type`].
#[derive(Clone)]
pub struct FilePart {
    name: String,
    filename: String,
    content_type: String,
    bytes: Vec<u8>,
}

impl fmt::Debug for FilePart {
    // The bytes are never printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilePart")
            .field("name", &self.name)
            .field("filename", &self.filename)
            .field("content_type", &self.content_type)
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl FilePart {
    /// The form field it was uploaded with: `avatar` for `<input type="file" name="avatar">`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The client's file name, reduced to its last path component with control
    /// characters removed (`file` when nothing is left). Still client-chosen: do not
    /// use it as a path.
    pub fn filename(&self) -> &str {
        &self.filename
    }

    /// The content type the client declared (`application/octet-stream` when none).
    /// Not checked: use [`FilePart::detected_type`] to decide what the file is.
    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    /// The type recognized from the file's first bytes, for common formats: `image/png`,
    /// `image/jpeg`, `image/gif`, `image/webp`, `image/avif`, `application/pdf`,
    /// `application/zip`. `None` for anything else (including SVG and text).
    pub fn detected_type(&self) -> Option<&'static str> {
        sniff(&self.bytes)
    }

    /// The usual extension of [`FilePart::detected_type`]: `png`, `jpg`, `gif`, `webp`,
    /// `avif`, `pdf`, `zip`.
    pub fn extension(&self) -> Option<&'static str> {
        Some(match self.detected_type()? {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/gif" => "gif",
            "image/webp" => "webp",
            "image/avif" => "avif",
            "application/pdf" => "pdf",
            "application/zip" => "zip",
            _ => return None,
        })
    }

    /// The contents.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The contents, owned.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// The size in bytes.
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Whether the file is empty.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.len() >= 12 && &b[4..8] == b"ftyp" && (&b[8..12] == b"avif" || &b[8..12] == b"avis")
    {
        Some("image/avif")
    } else if b.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else if b.starts_with(b"PK\x03\x04") {
        Some("application/zip")
    } else {
        None
    }
}

/// The last path component of a client file name, without control characters.
fn sanitize_filename(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut clean: String = last.chars().filter(|c| !c.is_control()).collect();
    clean = clean.trim().to_string();
    if clean.len() > 255 {
        let mut end = 255;
        while !clean.is_char_boundary(end) {
            end -= 1;
        }
        clean.truncate(end);
    }
    if clean.is_empty() || clean.chars().all(|c| c == '.') {
        "file".to_string()
    } else {
        clean
    }
}

/// Parses a `multipart/form-data` body with `boundary`. Files over `max_file` bytes fail
/// with `413` (`RUSTY-E016`); a malformed body with `400` (`RUSTY-E015`).
pub(crate) fn parse_multipart(body: &[u8], boundary: &str, max_file: usize) -> Result<Multipart> {
    let delim = format!("--{boundary}");
    let delim = delim.as_bytes();
    // The first delimiter: at the very start, or after a preamble line.
    let mut pos = if body.starts_with(delim) {
        delim.len()
    } else {
        let mut needle = b"\r\n".to_vec();
        needle.extend_from_slice(delim);
        find(body, &needle, 0).ok_or_else(|| malformed("no multipart boundary in the body"))?
            + needle.len()
    };
    let mut next_delim = b"\r\n".to_vec();
    next_delim.extend_from_slice(delim);
    let mut out = Multipart::default();
    let mut parts = 0usize;
    loop {
        // After a delimiter: `--` ends the body, CRLF starts a part.
        let rest = &body[pos..];
        if rest.starts_with(b"--") {
            return Ok(out);
        }
        // Transport padding (spaces, tabs) may follow a delimiter.
        let pad = rest
            .iter()
            .take_while(|&&b| b == b' ' || b == b'\t')
            .count();
        if !rest[pad..].starts_with(b"\r\n") {
            return Err(malformed("the multipart body is cut off or malformed"));
        }
        pos += pad + 2;
        parts += 1;
        if parts > MAX_FIELDS {
            return Err(malformed(format!("more than {MAX_FIELDS} parts")));
        }
        let head_end = find(body, b"\r\n\r\n", pos)
            .filter(|&end| end - pos <= 16 * 1024)
            .ok_or_else(|| malformed("a multipart part has no end of headers"))?;
        let head = std::str::from_utf8(&body[pos..head_end])
            .map_err(|_| malformed("multipart part headers are not UTF-8"))?;
        let content_start = head_end + 4;
        let content_end = find(body, &next_delim, content_start)
            .ok_or_else(|| malformed("the multipart body is cut off (no closing boundary)"))?;
        let content = &body[content_start..content_end];
        pos = content_end + next_delim.len();

        let mut name = None;
        let mut filename: Option<String> = None;
        let mut content_type = None;
        for line in head.split("\r\n") {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            if key.trim().eq_ignore_ascii_case("content-disposition") {
                let params = header_params(value);
                name = params
                    .iter()
                    .find(|(k, _)| k == "name")
                    .map(|(_, v)| v.clone());
                filename = params
                    .iter()
                    .find(|(k, _)| k == "filename*")
                    .and_then(|(_, v)| ext_value(v))
                    .or_else(|| {
                        params
                            .iter()
                            .find(|(k, _)| k == "filename")
                            .map(|(_, v)| v.clone())
                    });
            } else if key.trim().eq_ignore_ascii_case("content-type") {
                content_type = Some(value.trim().to_string());
            }
        }
        let name = name.ok_or_else(|| malformed("a multipart part has no field name"))?;
        match filename {
            Some(filename) => {
                // An empty file input: browsers send an empty part with an empty name.
                if filename.is_empty() && content.is_empty() {
                    continue;
                }
                if content.len() > max_file {
                    return Err(Error::new(
                        413,
                        format!(
                            "[RUSTY-E016] the uploaded file in `{}` is over the {max_file}-byte limit (RUSTY_MAX_FILE_SIZE)",
                            name.escape_debug()
                        ),
                    ));
                }
                out.files.push(FilePart {
                    name,
                    filename: sanitize_filename(&filename),
                    content_type: content_type
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| "application/octet-stream".into()),
                    bytes: content.to_vec(),
                });
            }
            None => {
                let text = String::from_utf8(content.to_vec()).map_err(|_| {
                    malformed(format!("field `{}` is not UTF-8", name.escape_debug()))
                })?;
                out.fields.push((name, text));
            }
        }
    }
}

/// `form-data; name="a"; filename="b.png"` → `[("name","a"), ("filename","b.png")]`
/// (keys lower-cased, quoted strings unescaped).
fn header_params(value: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = value.as_bytes();
    let mut i = 0;
    // Skip the disposition type.
    while i < bytes.len() && bytes[i] != b';' {
        i += 1;
    }
    while i < bytes.len() {
        i += 1; // the `;`
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b';' {
            i += 1;
        }
        let key = value[start..i].trim().to_ascii_lowercase();
        if i >= bytes.len() || bytes[i] == b';' {
            continue;
        }
        i += 1; // the `=`
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        let mut val = Vec::new();
        if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                }
                val.push(bytes[i]);
                i += 1;
            }
            i += 1; // the closing quote
            while i < bytes.len() && bytes[i] != b';' {
                i += 1;
            }
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b';' {
                i += 1;
            }
            val.extend_from_slice(value[start..i].trim().as_bytes());
        }
        out.push((key, String::from_utf8_lossy(&val).into_owned()));
    }
    out
}

/// An RFC 5987 value: `UTF-8''na%C3%AFve.txt`.
fn ext_value(v: &str) -> Option<String> {
    let (charset, rest) = v.split_once('\'')?;
    let (_, encoded) = rest.split_once('\'')?;
    if !charset.eq_ignore_ascii_case("utf-8") {
        return None;
    }
    let mut out = Vec::new();
    let b = encoded.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// The first index at or after `from` where `needle` starts.
fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > haystack.len() {
        return None;
    }
    let first = needle[0];
    let mut i = from;
    while i + needle.len() <= haystack.len() {
        let off = haystack[i..haystack.len() - needle.len() + 1]
            .iter()
            .position(|&b| b == first)?;
        i += off;
        if &haystack[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

// ------------------------------------------------------------------ serde

/// Deserializes form pairs into `T` (see [`Request::form`](crate::Request::form)).
pub fn from_pairs<T: DeserializeOwned>(pairs: &[(String, String)]) -> Result<T> {
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for (k, v) in pairs {
        match grouped.iter_mut().find(|(name, _)| name == k) {
            Some((_, values)) => values.push(v.clone()),
            None => grouped.push((k.clone(), vec![v.clone()])),
        }
    }
    T::deserialize(FormDe(grouped))
        .map_err(|e| Error::bad_request(format!("[RUSTY-E015] the form does not match: {e}")))
}

type DeError = de::value::Error;

struct FormDe(Vec<(String, Vec<String>)>);

impl<'de> de::Deserializer<'de> for FormDe {
    type Error = DeError;

    fn deserialize_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        visitor.visit_map(FormMap {
            iter: self.0.into_iter(),
            value: None,
        })
    }

    fn deserialize_unit<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        visitor.visit_unit()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

struct FormMap {
    iter: std::vec::IntoIter<(String, Vec<String>)>,
    value: Option<(String, Vec<String>)>,
}

impl<'de> de::MapAccess<'de> for FormMap {
    type Error = DeError;

    fn next_key_seed<K: de::DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> std::result::Result<Option<K::Value>, DeError> {
        match self.iter.next() {
            Some((k, v)) => {
                let key = seed.deserialize(k.clone().into_deserializer())?;
                self.value = Some((k, v));
                Ok(Some(key))
            }
            None => Ok(None),
        }
    }

    fn next_value_seed<V: de::DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> std::result::Result<V::Value, DeError> {
        let (name, values) = self
            .value
            .take()
            .ok_or_else(|| <DeError as de::Error>::custom("value without a key"))?;
        seed.deserialize(Values(values))
            .map_err(|e| <DeError as de::Error>::custom(format!("field `{name}`: {e}")))
    }
}

/// The values of one field (one or more, when the name repeats).
struct Values(Vec<String>);

impl Values {
    fn first(&self) -> &str {
        self.0.first().map(String::as_str).unwrap_or("")
    }

    fn parse<T: std::str::FromStr>(&self, what: &str) -> std::result::Result<T, DeError> {
        let s = self.first().trim();
        s.parse().map_err(|_| {
            <DeError as de::Error>::custom(format!("expected {what}, got `{}`", s.escape_debug()))
        })
    }
}

macro_rules! parse_num {
    ($($method:ident => $visit:ident, $what:literal;)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, DeError> {
            visitor.$visit(self.parse($what)?)
        }
    )*};
}

impl<'de> de::Deserializer<'de> for Values {
    type Error = DeError;

    fn deserialize_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        if self.0.len() > 1 {
            self.deserialize_seq(visitor)
        } else {
            visitor.visit_string(self.0.into_iter().next().unwrap_or_default())
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        // A checkbox sends `on` (or its `value`) when checked and nothing when not.
        match self.first().trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "1" | "yes" => visitor.visit_bool(true),
            "" | "off" | "false" | "0" | "no" => visitor.visit_bool(false),
            other => Err(<DeError as de::Error>::custom(format!(
                "expected a checkbox (on/off, true/false), got `{}`",
                other.escape_debug()
            ))),
        }
    }

    parse_num! {
        deserialize_i8 => visit_i8, "a whole number";
        deserialize_i16 => visit_i16, "a whole number";
        deserialize_i32 => visit_i32, "a whole number";
        deserialize_i64 => visit_i64, "a whole number";
        deserialize_i128 => visit_i128, "a whole number";
        deserialize_u8 => visit_u8, "a positive whole number";
        deserialize_u16 => visit_u16, "a positive whole number";
        deserialize_u32 => visit_u32, "a positive whole number";
        deserialize_u64 => visit_u64, "a positive whole number";
        deserialize_u128 => visit_u128, "a positive whole number";
        deserialize_f32 => visit_f32, "a number";
        deserialize_f64 => visit_f64, "a number";
        deserialize_char => visit_char, "one character";
    }

    fn deserialize_str<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        self.deserialize_string(visitor)
    }

    fn deserialize_string<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        // A repeated name read as one string: the first value (like `FormData.get`).
        visitor.visit_string(self.0.into_iter().next().unwrap_or_default())
    }

    fn deserialize_option<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        if self.0.iter().all(|v| v.is_empty()) {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_seq<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        visitor.visit_seq(de::value::SeqDeserializer::new(
            self.0.into_iter().map(|v| Values(vec![v])),
        ))
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        self.deserialize_seq(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        let value: de::value::StringDeserializer<DeError> = self
            .0
            .into_iter()
            .next()
            .unwrap_or_default()
            .into_deserializer();
        value.deserialize_enum(_name, _variants, visitor)
    }

    fn deserialize_unit<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        visitor.visit_unit()
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, DeError> {
        visitor.visit_unit()
    }

    serde::forward_to_deserialize_any! {
        bytes byte_buf unit_struct tuple_struct map struct identifier
    }
}

impl<'de> IntoDeserializer<'de, DeError> for Values {
    type Deserializer = Values;
    fn into_deserializer(self) -> Values {
        self
    }
}

// ------------------------------------------------------------------ actions

/// Field-level validation errors: field name → message, in the order they were added.
///
/// ```
/// use rusty::FieldErrors;
/// let mut errors = FieldErrors::new();
/// errors.check("title", false, "Give it a title");
/// assert_eq!(errors.get("title"), Some("Give it a title"));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct FieldErrors(Vec<(String, String)>);

impl FieldErrors {
    /// No errors.
    pub fn new() -> Self {
        FieldErrors::default()
    }

    /// Adds `message` for `field` (the first message per field is the one shown).
    pub fn add(&mut self, field: impl Into<String>, message: impl Into<String>) -> &mut Self {
        self.0.push((field.into(), message.into()));
        self
    }

    /// Adds `message` for `field` unless `ok`.
    pub fn check(&mut self, field: &str, ok: bool, message: &str) -> &mut Self {
        if !ok {
            self.add(field, message);
        }
        self
    }

    /// The first message for `field`.
    pub fn get(&self, field: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == field)
            .map(|(_, v)| v.as_str())
    }

    /// Every `(field, message)`, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The number of messages.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// What an action hands to the page it re-renders: read it with
/// [`Request::action_data`](crate::Request::action_data).
#[derive(Clone, Debug, Default, Serialize)]
pub struct ActionData {
    /// The submitted text fields (not files, not the CSRF token or `_action`).
    pub values: Vec<(String, String)>,
    /// Field errors from [`ActionResult::invalid`].
    pub errors: FieldErrors,
    /// A message for the whole form ([`ActionResult::message`]).
    pub message: Option<String>,
    /// Whether the action succeeded (`ActionResult::ok`) rather than failed.
    pub ok: bool,
    /// Extra data for the page ([`ActionResult::data`]).
    pub data: serde_json::Value,
}

impl ActionData {
    /// The submitted value of `field` (`""` when none), to fill an input back in.
    pub fn value(&self, field: &str) -> &str {
        self.values
            .iter()
            .find(|(k, _)| k == field)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }

    /// Every submitted value of `field` (checkbox groups, multi-selects).
    pub fn values_of<'a>(&'a self, field: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.values
            .iter()
            .filter(move |(k, _)| k == field)
            .map(|(_, v)| v.as_str())
    }

    /// The error message for `field`.
    pub fn error(&self, field: &str) -> Option<&str> {
        self.errors.get(field)
    }
}

/// What an action answers. Build one with the constructors:
///
/// * [`ActionResult::redirect`]: `303 See Other` to a page (Post/Redirect/Get). With
///   JavaScript on, the client follows it as a soft navigation.
/// * [`ActionResult::invalid`]: re-renders the page with `422`, the field errors and the
///   submitted values ([`Request::action_data`](crate::Request::action_data)).
/// * [`ActionResult::ok`]: re-renders the page with `200` and `ActionData { ok: true }`.
/// * [`ActionResult::json`] / [`ActionResult::response`]: answers as is (API-style).
///
/// An action may also return `Result<ActionResult, E>`: an `Err` renders the nearest
/// `error.rs`, like a failed page.
#[derive(Debug)]
#[non_exhaustive]
pub enum ActionResult {
    /// `303 See Other` to this location.
    Redirect(String),
    /// Re-render the page with this status and data.
    Render {
        /// The response status.
        status: u16,
        /// What the page reads with `req.action_data()`.
        data: ActionData,
    },
    /// Answer with this response.
    Response(Response),
}

impl ActionResult {
    /// `303 See Other` to `location` (a path on this site, usually). Never pass an
    /// unchecked URL from the request here: that is an open redirect.
    pub fn redirect(location: impl Into<String>) -> Self {
        ActionResult::Redirect(location.into())
    }

    /// Re-renders the page with `422 Unprocessable Content`, `errors` and the submitted values.
    pub fn invalid(errors: FieldErrors) -> Self {
        ActionResult::Render {
            status: 422,
            data: ActionData {
                errors,
                ..ActionData::default()
            },
        }
    }

    /// Re-renders the page with `status` (a 4xx) and `errors`.
    pub fn fail(status: u16, errors: FieldErrors) -> Self {
        ActionResult::Render {
            status,
            data: ActionData {
                errors,
                ..ActionData::default()
            },
        }
    }

    /// Re-renders the page with `200` and `ActionData { ok: true }` (the form is not filled back in).
    pub fn ok() -> Self {
        ActionResult::Render {
            status: 200,
            data: ActionData {
                ok: true,
                ..ActionData::default()
            },
        }
    }

    /// `200 application/json` with `value`.
    pub fn json<T: Serialize + ?Sized>(value: &T) -> Self {
        ActionResult::Response(Response::json(value))
    }

    /// Answers with `response` as is.
    pub fn response(response: Response) -> Self {
        ActionResult::Response(response)
    }

    /// Adds a message for the whole form (re-rendering results only).
    pub fn message(mut self, message: impl Into<String>) -> Self {
        if let ActionResult::Render { data, .. } = &mut self {
            data.message = Some(message.into());
        }
        self
    }

    /// Adds data for the page (re-rendering results only).
    pub fn data<T: Serialize>(mut self, value: &T) -> Self {
        if let ActionResult::Render { data, .. } = &mut self {
            data.data = serde_json::to_value(value).unwrap_or_default();
        }
        self
    }
}

/// What an action function may return.
pub trait IntoActionResult {
    /// Converts into `Result<ActionResult>`.
    fn into_action_result(self) -> Result<ActionResult>;
}

impl IntoActionResult for ActionResult {
    fn into_action_result(self) -> Result<ActionResult> {
        Ok(self)
    }
}

impl IntoActionResult for Response {
    fn into_action_result(self) -> Result<ActionResult> {
        Ok(ActionResult::Response(self))
    }
}

impl<T: IntoActionResult, E: Into<Error>> IntoActionResult for std::result::Result<T, E> {
    fn into_action_result(self) -> Result<ActionResult> {
        self.map_err(Into::into)?.into_action_result()
    }
}

// ------------------------------------------------------------------ view helpers

/// The submitted value of `field` to fill an input back in: `value={form::value(data, "title")}`.
pub fn value(data: Option<&ActionData>, field: &str) -> String {
    data.map(|d| d.value(field).to_string()).unwrap_or_default()
}

/// `"true"` when `field` has an error, for `aria-invalid={form::invalid(data, "title")}`
/// (the client focuses the first `aria-invalid="true"` field after a re-render).
pub fn invalid(data: Option<&ActionData>, field: &str) -> &'static str {
    if data.and_then(|d| d.error(field)).is_some() {
        "true"
    } else {
        "false"
    }
}

/// The error message for `field`, as
/// `<p id="{field}-error" class="field-error" role="alert" data-rusty-error="{field}">…</p>`,
/// or nothing. Point the input at it with `aria-describedby="{field}-error"`.
pub fn field_error(data: Option<&ActionData>, field: &str) -> View {
    match data.and_then(|d| d.error(field)) {
        Some(message) => crate::view! {
            <p id={format!("{field}-error")} class="field-error" role="alert" data-rusty-error={field}>{message}</p>
        },
        None => View::empty(),
    }
}

// ------------------------------------------------------------------ requests

impl Request {
    /// The form fields of this request: the query for `GET`/`HEAD`, else the body
    /// (`application/x-www-form-urlencoded`, or the text fields of `multipart/form-data`).
    /// `400`/`415` (`RUSTY-E015`) when it is not a form; `413` (`RUSTY-E016`) for a file
    /// over `RUSTY_MAX_FILE_SIZE`.
    pub fn form_fields(&self) -> Result<Vec<(String, String)>> {
        if matches!(self.method(), crate::Method::Get | crate::Method::Head) {
            return parse_urlencoded(self.query().as_bytes());
        }
        match kind(
            self.header_untracked("content-type"),
            self.body().is_empty(),
        )? {
            Kind::Urlencoded => parse_urlencoded(self.body()),
            Kind::Multipart(boundary) => {
                Ok(parse_multipart(self.body(), &boundary, max_file_size())?.fields)
            }
        }
    }

    /// The form deserialized into `T` (see [`Request::form_fields`] for where the fields
    /// come from). Repeated names fill a `Vec`, `on`/`off` and `true`/`false` read as
    /// `bool`, an empty field is `None` for an `Option`, and a missing field needs
    /// `#[serde(default)]` (unchecked checkboxes send nothing).
    ///
    /// ```ignore
    /// #[derive(serde::Deserialize)]
    /// struct NewItem { title: String, #[serde(default)] done: bool, tags: Vec<String> }
    /// let item: NewItem = req.form()?;
    /// ```
    pub fn form<T: DeserializeOwned>(&self) -> Result<T> {
        from_pairs(&self.form_fields()?)
    }

    /// The `multipart/form-data` body: text fields and uploaded files. `415` when the
    /// body is not multipart, `400` when it is malformed (`RUSTY-E015`), `413` when a file
    /// is over `RUSTY_MAX_FILE_SIZE` (`RUSTY-E016`).
    pub fn multipart(&self) -> Result<Multipart> {
        match kind(self.header_untracked("content-type"), false)? {
            Kind::Multipart(boundary) => parse_multipart(self.body(), &boundary, max_file_size()),
            Kind::Urlencoded => Err(unsupported("application/x-www-form-urlencoded")),
        }
    }

    /// What the action that answered this request handed to the page (submitted values,
    /// field errors, a message), when the page is re-rendered by an action.
    pub fn action_data(&self) -> Option<&ActionData> {
        self.action.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Deserialize, PartialEq)]
    struct Item {
        title: String,
        #[serde(default)]
        done: bool,
        #[serde(default)]
        tags: Vec<String>,
        count: Option<u32>,
    }

    #[test]
    fn urlencoded_into_struct() {
        let pairs = parse_urlencoded(b"title=Hello+world%21&done=on&tags=a&tags=b&count=").unwrap();
        let item: Item = from_pairs(&pairs).unwrap();
        assert_eq!(
            item,
            Item {
                title: "Hello world!".into(),
                done: true,
                tags: vec!["a".into(), "b".into()],
                count: None
            }
        );
        let item: Item =
            from_pairs(&parse_urlencoded(b"title=x&tags=one&count=3").unwrap()).unwrap();
        assert!(!item.done);
        assert_eq!(item.tags, ["one"]);
        assert_eq!(item.count, Some(3));
        let err = from_pairs::<Item>(&parse_urlencoded(b"title=x&count=abc").unwrap()).unwrap_err();
        assert!(err.message().contains("field `count`"), "{}", err.message());
        assert!(from_pairs::<Item>(&[])
            .unwrap_err()
            .message()
            .contains("title"));
        assert!(parse_urlencoded(b"a=%FF").is_err());
        assert_eq!(parse_urlencoded(b"a=100%&b=%2").unwrap()[0].1, "100%");
    }

    #[test]
    fn multipart_fields_and_files() {
        let body = b"preamble\r\n--XyZ\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nHi \"there\"\r\n--XyZ\r\nContent-Disposition: form-data; name=\"pic\"; filename=\"../../etc/a.png\"\r\nContent-Type: image/png\r\n\r\n\x89PNG\r\n\x1a\n\x00\x01\r\n--XyZ\r\nContent-Disposition: form-data; name=\"empty\"; filename=\"\"\r\nContent-Type: application/octet-stream\r\n\r\n\r\n--XyZ--\r\n";
        let m = parse_multipart(body, "XyZ", 1024).unwrap();
        assert_eq!(m.field("title"), Some("Hi \"there\""));
        assert_eq!(m.files().len(), 1);
        let f = m.file("pic").unwrap();
        assert_eq!(f.filename(), "a.png");
        assert_eq!(f.detected_type(), Some("image/png"));
        assert_eq!(f.extension(), Some("png"));
        assert_eq!(f.len(), 10);
        assert_eq!(parse_multipart(body, "XyZ", 4).unwrap_err().status(), 413);
        assert_eq!(
            parse_multipart(&body[..60], "XyZ", 1024)
                .unwrap_err()
                .status(),
            400
        );
        assert_eq!(
            parse_multipart(b"nothing", "XyZ", 1024)
                .unwrap_err()
                .status(),
            400
        );
    }

    #[test]
    fn sanitizes_filenames() {
        assert_eq!(sanitize_filename("C:\\Users\\me\\photo.jpg"), "photo.jpg");
        assert_eq!(sanitize_filename("a\r\n.txt"), "a.txt");
        assert_eq!(sanitize_filename(".."), "file");
        assert_eq!(sanitize_filename(""), "file");
    }

    #[test]
    fn content_types() {
        assert!(
            matches!(kind(Some("multipart/form-data; boundary=\"ab\""), false), Ok(Kind::Multipart(b)) if b == "ab")
        );
        assert!(matches!(kind(None, true), Ok(Kind::Urlencoded)));
        assert_eq!(
            kind(Some("application/json"), false)
                .err()
                .unwrap()
                .status(),
            415
        );
        assert_eq!(
            kind(Some("multipart/form-data"), false)
                .err()
                .unwrap()
                .status(),
            400
        );
    }
}
