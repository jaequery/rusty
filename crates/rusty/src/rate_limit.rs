//! `rusty::rate_limit`: Cloudflare's rate limiting bindings.
//!
//! Declare the limit in `wrangler.jsonc` (`period` is 10 or 60 seconds; at most 10 bindings on
//! Fredrin hosting), then check it in an action, a route handler or the middleware:
//!
//! ```jsonc
//! "ratelimits": [
//!   { "name": "RATE_LIMITER", "namespace_id": "1001", "simple": { "limit": 20, "period": 60 } }
//! ]
//! ```
//!
//! ```ignore
//! pub async fn post(req: &Request) -> Result<Response> {
//!     rusty::rate_limit::per_visitor(req, "RATE_LIMITER").await?; // 429 over the limit
//!     // ...
//! }
//! ```
//!
//! Counts are kept per Cloudflare location and are approximate: use them against abuse, not
//! as exact quotas. The native server has no such binding, so everything is allowed there.

use crate::error::{Error, Result};
use crate::http::Request;

/// Counts one request against `key` and says whether it is within the limit of `binding`.
/// Always `true` on the native server. A missing binding on Workers is an error
/// (`RUSTY-E177`), never "allowed".
pub async fn allow(binding: &str, key: &str) -> Result<bool> {
    #[cfg(target_arch = "wasm32")]
    {
        limit(binding, key).await.map_err(|e| {
            Error::internal(format!(
                "[RUSTY-E177] the rate limiter `{}` is unavailable: {e}",
                binding.escape_debug()
            ))
        })
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (binding, key);
        Ok(true)
    }
}

/// [`allow`] keyed on the visitor's address (`cf-connecting-ip`, which Cloudflare sets and the
/// client cannot choose): `Err` with status `429` over the limit. The address is not stored.
pub async fn per_visitor(req: &Request, binding: &str) -> Result<()> {
    // Untracked: the address decides whether the request is served, not what a page shows.
    let key = req.header_untracked("cf-connecting-ip").unwrap_or("local");
    if allow(binding, key).await? {
        Ok(())
    } else {
        Err(Error::new(429, "Too many requests. Try again in a minute."))
    }
}

#[cfg(target_arch = "wasm32")]
async fn limit(binding: &str, key: &str) -> std::result::Result<bool, String> {
    use worker::wasm_bindgen::{JsCast, JsValue};
    let env = crate::workers::env().ok_or("no request is running")?;
    // Not `env.rate_limiter()`: it checks the constructor's name, which differs between
    // `wrangler dev` and the deployed runtime.
    let value = worker::js_sys::Reflect::get(env.as_ref(), &JsValue::from_str(binding))
        .ok()
        .filter(|v| v.is_object())
        .ok_or("no such binding under `ratelimits` in wrangler.jsonc")?;
    worker::RateLimiter::unchecked_from_js(value)
        .limit(key.to_string())
        .await
        .map(|outcome| outcome.success)
        .map_err(|e| e.to_string())
}
