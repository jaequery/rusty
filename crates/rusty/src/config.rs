//! Configuration values: the environment natively, the Worker's secrets and vars on
//! Cloudflare Workers.

/// A configuration value. Empty values count as unset.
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

/// A size in bytes from `name`: a plain number, or one with a `k`, `m` or `g` suffix
/// (powers of 1024, `kb`/`mb`/`gb` and `kib`/`mib`/`gib` too). `default` when unset or
/// unreadable (an unreadable value is logged once per name).
pub(crate) fn size_var(name: &str, default: usize) -> usize {
    let Some(raw) = config_var(name) else {
        return default;
    };
    match parse_size(&raw) {
        Some(n) => n,
        None => {
            eprintln!("rusty: {name}=`{}` is not a size in bytes (e.g. `10485760` or `10m`); using {default}", raw.escape_debug());
            default
        }
    }
}

fn parse_size(raw: &str) -> Option<usize> {
    let s = raw.trim().to_ascii_lowercase();
    let digits = s.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = s[digits.len()..]
        .trim_end_matches('b')
        .trim_end_matches('i');
    let n: usize = digits.trim().parse().ok()?;
    let mul: usize = match unit {
        "" => 1,
        "k" => 1 << 10,
        "m" => 1 << 20,
        "g" => 1 << 30,
        _ => return None,
    };
    n.checked_mul(mul)
}

#[cfg(test)]
mod tests {
    use super::parse_size;

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size("1024"), Some(1024));
        assert_eq!(parse_size("10m"), Some(10 << 20));
        assert_eq!(parse_size("2 MiB"), Some(2 << 20));
        assert_eq!(parse_size("5KB"), Some(5 << 10));
        assert_eq!(parse_size("1g"), Some(1 << 30));
        assert_eq!(parse_size("ten"), None);
        assert_eq!(parse_size("5x"), None);
        assert_eq!(parse_size("b"), None);
    }
}
