//! `rusty::auth`: password hashing with Argon2id (feature `auth`).
//!
//! Rusty has no login flow: each app writes its own. These two functions are the
//! part that is easy to get wrong.
//!
//! ```ignore
//! let hash = rusty::auth::hash_password(&form.password)?; // store this string
//! if rusty::auth::verify_password(&form.password, &user.password_hash) {
//!     let session = req.session().await?;
//!     session.regenerate_id()?;
//!     session.insert("user_id", &user.id)?;
//! }
//! ```
//!
//! Hashes are PHC strings (`$argon2id$v=19$m=19456,t=2,p=1$…`) with a random salt,
//! using the OWASP-recommended parameters. Hashing takes tens of milliseconds and
//! about 19 MB of memory on purpose; only call it on sign-up, sign-in and password
//! changes.

use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Argon2, PasswordHash};

use crate::error::{Error, Result};

/// Hashes `password` with Argon2id and a random salt; store the returned string.
pub fn hash_password(password: &str) -> Result<String> {
    let salt = crate::secret::random_bytes::<16>();
    Argon2::default()
        .hash_password_with_salt(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|e| Error::internal(format!("password hashing failed: {e}")))
}

/// Whether `password` matches `hash` (from [`hash_password`]). `false` for a wrong
/// password and for a hash that does not parse. The comparison is constant-time.
pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies() {
        let hash = hash_password("correct horse").unwrap();
        assert!(hash.starts_with("$argon2id$"));
        assert!(verify_password("correct horse", &hash));
        assert!(!verify_password("wrong horse", &hash));
        assert!(!verify_password("correct horse", "not a hash"));
        assert_ne!(hash, hash_password("correct horse").unwrap(), "salted");
    }
}
