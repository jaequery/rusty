//! `RUSTY_SECRET`: the keys behind signed and encrypted cookies and sessions
//! (feature `sessions`).
//!
//! `RUSTY_SECRET` is a comma-separated list of secrets, each at least 32 bytes
//! (`openssl rand -base64 48`). The first one signs and encrypts; every one in the
//! list verifies and decrypts, so a key is rotated by putting the new secret first
//! and dropping the old one once its cookies have expired. Each secret is expanded
//! into a signing key and an encryption key with HMAC-SHA256, so the two never share
//! a key.
//!
//! Natively it is read from the environment; on Cloudflare Workers from the Worker's
//! secrets or vars (`wrangler secret put RUSTY_SECRET`). Without one, signing and
//! sessions fail with `RUSTY-E095`, except under `rusty dev`, which uses a random
//! secret for the life of the process (sessions do not survive a restart).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::XChaCha20Poly1305;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

type HmacSha256 = Hmac<Sha256>;

/// The shortest secret accepted, in bytes.
pub const MIN_SECRET_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 32;

struct KeyPair {
    sign: [u8; 32],
    encrypt: [u8; 32],
}

/// Signing and encryption keys derived from one or more secrets (newest first).
///
/// [`Keys::from_env`] reads `RUSTY_SECRET`; [`Keys::new`] takes the secrets directly
/// (tests, or secrets from elsewhere). `Debug` never prints key material.
pub struct Keys {
    keys: Vec<KeyPair>,
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Keys({} key(s), redacted)", self.keys.len())
    }
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

impl Keys {
    /// Keys from `secrets`, newest first. Fails with `RUSTY-E096` when the list is
    /// empty or a secret is shorter than 32 bytes.
    pub fn new<S: AsRef<str>>(secrets: &[S]) -> Result<Keys> {
        if secrets.is_empty() {
            return Err(Error::internal(
                "[RUSTY-E096] RUSTY_SECRET is invalid: it lists no secret",
            ));
        }
        let mut keys = Vec::with_capacity(secrets.len());
        for (i, secret) in secrets.iter().enumerate() {
            let secret = secret.as_ref().as_bytes();
            if secret.len() < MIN_SECRET_LEN {
                return Err(Error::internal(format!(
                    "[RUSTY-E096] RUSTY_SECRET is invalid: secret #{} is {} bytes, it needs at least {MIN_SECRET_LEN}",
                    i + 1,
                    secret.len()
                )));
            }
            keys.push(KeyPair {
                sign: hmac(secret, &[b"rusty/cookie-sign/v1"]),
                encrypt: hmac(secret, &[b"rusty/cookie-encrypt/v1"]),
            });
        }
        Ok(Keys { keys })
    }

    /// Keys from `RUSTY_SECRET` (comma-separated, newest first). Under `rusty dev`
    /// without one, a random secret kept for the life of the process.
    ///
    /// Fails with `RUSTY-E095` when it is not set (outside `rusty dev`) and
    /// `RUSTY-E096` when it is malformed.
    pub fn from_env() -> Result<Keys> {
        match config_var("RUSTY_SECRET") {
            Some(list) => {
                let secrets: Vec<&str> = list
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                Keys::new(&secrets)
            }
            None if crate::dev::is_dev() => Keys::new(&[dev_secret()]),
            None => Err(Error::internal(
                "[RUSTY-E095] RUSTY_SECRET is not set: signed and encrypted cookies and sessions need it",
            )),
        }
    }

    /// `value` plus a signature bound to the cookie `name`: `value.MAC` (base64url).
    pub fn sign(&self, name: &str, value: &str) -> String {
        let mac = hmac(
            &self.keys[0].sign,
            &[name.as_bytes(), b"=", value.as_bytes()],
        );
        format!("{value}.{}", URL_SAFE_NO_PAD.encode(mac))
    }

    /// The value of a cookie made by [`Keys::sign`], if its signature matches `name`
    /// under any of the keys (compared in constant time).
    pub fn verify(&self, name: &str, signed: &str) -> Option<String> {
        let (value, mac) = signed.rsplit_once('.')?;
        let mac = URL_SAFE_NO_PAD.decode(mac).ok()?;
        if mac.len() != TAG_LEN {
            return None;
        }
        let mut ok = false;
        for key in &self.keys {
            let mut check = HmacSha256::new_from_slice(&key.sign).ok()?;
            check.update(name.as_bytes());
            check.update(b"=");
            check.update(value.as_bytes());
            // `verify_slice` compares in constant time; try every key so the time
            // does not depend on which one matched.
            ok |= check.verify_slice(&mac).is_ok();
        }
        ok.then(|| value.to_string())
    }

    /// Encrypts `plaintext` for the cookie `name` (XChaCha20-Poly1305, random nonce,
    /// the name as associated data): base64url of nonce plus ciphertext.
    pub fn encrypt(&self, name: &str, plaintext: &[u8]) -> String {
        let cipher = XChaCha20Poly1305::new(&self.keys[0].encrypt.into());
        let nonce: [u8; NONCE_LEN] = random_bytes();
        let sealed = cipher
            .encrypt(
                &nonce.into(),
                Payload {
                    msg: plaintext,
                    aad: name.as_bytes(),
                },
            )
            .expect("XChaCha20-Poly1305 encrypts any cookie-sized message");
        let mut out = Vec::with_capacity(NONCE_LEN + sealed.len());
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        URL_SAFE_NO_PAD.encode(out)
    }

    /// Decrypts a value made by [`Keys::encrypt`] for `name`, trying every key.
    /// `None` when it was changed, made for another cookie, or no key opens it.
    pub fn decrypt(&self, name: &str, sealed: &str) -> Option<Vec<u8>> {
        let bytes = URL_SAFE_NO_PAD.decode(sealed).ok()?;
        if bytes.len() < NONCE_LEN + 16 {
            return None;
        }
        let (nonce, body) = bytes.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().ok()?;
        self.keys.iter().find_map(|key| {
            XChaCha20Poly1305::new(&key.encrypt.into())
                .decrypt(
                    &nonce.into(),
                    Payload {
                        msg: body,
                        aad: name.as_bytes(),
                    },
                )
                .ok()
        })
    }
}

/// `N` bytes from the operating system's (or the Workers runtime's) CSPRNG.
pub(crate) fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).expect("rusty: the system random number generator failed");
    out
}

/// A random 256-bit token, base64url (43 characters).
pub(crate) fn random_token() -> String {
    URL_SAFE_NO_PAD.encode(random_bytes::<32>())
}

/// SHA-256 of `input`, lower-case hex.
pub(crate) fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// The random secret `rusty dev` uses when `RUSTY_SECRET` is not set.
fn dev_secret() -> String {
    static SECRET: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SECRET
        .get_or_init(|| {
            eprintln!(
                "rusty: [RUSTY-E095] RUSTY_SECRET is not set; using a random secret until this process exits (set RUSTY_SECRET to keep sessions across restarts)"
            );
            URL_SAFE_NO_PAD.encode(random_bytes::<48>())
        })
        .clone()
}

/// A configuration value: the environment natively, the Worker's secrets and vars
/// on Cloudflare Workers. Empty values count as unset.
pub(crate) fn config_var(name: &str) -> Option<String> {
    #[cfg(all(target_arch = "wasm32", feature = "workers"))]
    let value = crate::workers::env().and_then(|env| {
        env.secret(name)
            .map(|s| s.to_string())
            .or_else(|_| env.var(name).map(|v| v.to_string()))
            .ok()
    });
    #[cfg(not(all(target_arch = "wasm32", feature = "workers")))]
    let value = std::env::var(name).ok();
    value.filter(|v| !v.trim().is_empty())
}

/// Checks `RUSTY_SECRET` when the server starts: a malformed secret is fatal
/// (`RUSTY-E096`); a missing one is reported (`RUSTY-E095`) and every signed cookie
/// or session then fails closed.
#[cfg(all(feature = "native", not(target_arch = "wasm32")))]
pub(crate) fn check_at_startup() -> std::result::Result<(), String> {
    if config_var("RUSTY_SECRET").is_none() {
        if !crate::dev::is_dev() {
            eprintln!(
                "rusty: [RUSTY-E095] RUSTY_SECRET is not set: signed and encrypted cookies and sessions will fail until it is (generate one with `openssl rand -base64 48`)"
            );
        }
        return Ok(());
    }
    Keys::from_env()
        .map(drop)
        .map_err(|e| e.message().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "a-test-secret-that-is-long-enough-0001";
    const B: &str = "b-test-secret-that-is-long-enough-0002";

    #[test]
    fn signs_and_rejects_tampering() {
        let keys = Keys::new(&[A]).unwrap();
        let signed = keys.sign("user", "42");
        assert_eq!(keys.verify("user", &signed).as_deref(), Some("42"));
        assert_eq!(keys.verify("user", &signed.replacen("42", "43", 1)), None);
        assert_eq!(keys.verify("admin", &signed), None, "bound to the name");
        assert_eq!(keys.verify("user", "42"), None);
        assert_eq!(keys.verify("user", "42."), None);
        assert_eq!(Keys::new(&[B]).unwrap().verify("user", &signed), None);
    }

    #[test]
    fn rotates_keys() {
        let old = Keys::new(&[A]).unwrap();
        let rotated = Keys::new(&[B, A]).unwrap();
        let signed = old.sign("n", "v");
        let sealed = old.encrypt("n", b"v");
        assert_eq!(rotated.verify("n", &signed).as_deref(), Some("v"));
        assert_eq!(rotated.decrypt("n", &sealed).as_deref(), Some(&b"v"[..]));
        let fresh = rotated.sign("n", "v");
        assert_eq!(old.verify("n", &fresh), None, "new cookies use the new key");
        assert_eq!(Keys::new(&[B]).unwrap().verify("n", &signed), None);
    }

    #[test]
    fn encrypts_bound_to_the_name() {
        let keys = Keys::new(&[A]).unwrap();
        let sealed = keys.encrypt("cart", b"{\"items\":3}");
        assert!(!sealed.contains("items"));
        assert_eq!(keys.decrypt("cart", &sealed).unwrap(), b"{\"items\":3}");
        assert_eq!(keys.decrypt("other", &sealed), None);
        let mut bytes = URL_SAFE_NO_PAD.decode(&sealed).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        assert_eq!(keys.decrypt("cart", &URL_SAFE_NO_PAD.encode(bytes)), None);
        assert_ne!(keys.encrypt("cart", b"x"), keys.encrypt("cart", b"x"));
    }

    #[test]
    fn rejects_short_secrets() {
        let err = Keys::new(&["short"]).unwrap_err();
        assert!(err.message().contains("RUSTY-E096"));
        assert!(!err.message().contains("short"), "never echoes the secret");
        assert!(Keys::new::<&str>(&[]).is_err());
        assert!(!format!("{:?}", Keys::new(&[A]).unwrap()).contains(A));
    }
}
