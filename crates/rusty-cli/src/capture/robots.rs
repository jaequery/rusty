//! `robots.txt` (RFC 9309): fetch it and decide whether a path may be captured.

use crate::Result;

/// The product token `rusty capture` identifies as, in its User-Agent and in `robots.txt` groups.
pub const AGENT: &str = "RustyCapture";

/// What `robots.txt` says about one URL.
pub enum Verdict {
    Allowed,
    /// Disallowed by this rule (as written in the file).
    Disallowed(String),
}

/// Fetches `<origin>/robots.txt` and checks `path` (path plus query) against it.
///
/// A missing file (any 4xx) allows everything. A server error or an unreachable host is treated as
/// "disallow everything", as RFC 9309 requires.
pub fn check(origin: &str, path: &str) -> Result<Verdict> {
    let url = format!("{origin}/robots.txt");
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(20)))
        .build()
        .new_agent();
    let mut resp = agent
        .get(&url)
        .header(
            "User-Agent",
            &format!("{AGENT}/{} (rusty capture)", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|e| {
            format!(
                "[RUSTY-E062] cannot read {url} ({e}), so capturing is not allowed. Pass --respect-robots=false only if you have permission"
            )
        })?;
    let status = resp.status().as_u16();
    if (400..500).contains(&status) {
        return Ok(Verdict::Allowed);
    }
    if status >= 500 {
        return Err(format!(
            "[RUSTY-E062] {url} answered {status}, so capturing is not allowed. Pass --respect-robots=false only if you have permission"
        ));
    }
    let body = resp
        .body_mut()
        .with_config()
        .limit(512 * 1024)
        .read_to_string()
        .unwrap_or_default();
    Ok(evaluate(&body, AGENT, path))
}

/// Applies `robots.txt` rules to `path`: the groups naming `agent` (or `*` when none do), then the
/// longest matching rule wins, and `Allow` wins a tie.
pub fn evaluate(robots: &str, agent: &str, path: &str) -> Verdict {
    struct Group {
        agents: Vec<String>,
        rules: Vec<(bool, String)>,
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut in_agents = false;
    for line in robots.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        match key.as_str() {
            "user-agent" => {
                if !in_agents {
                    groups.push(Group {
                        agents: Vec::new(),
                        rules: Vec::new(),
                    });
                }
                in_agents = true;
                if let Some(g) = groups.last_mut() {
                    g.agents.push(value.to_ascii_lowercase());
                }
            }
            "allow" | "disallow" => {
                in_agents = false;
                if let Some(g) = groups.last_mut() {
                    if !value.is_empty() {
                        g.rules.push((key == "allow", value));
                    }
                }
            }
            _ => {}
        }
    }
    let me = agent.to_ascii_lowercase();
    let named: Vec<&Group> = groups
        .iter()
        .filter(|g| {
            g.agents
                .iter()
                .any(|a| a != "*" && me.starts_with(a.as_str()))
        })
        .collect();
    let chosen: Vec<&Group> = if named.is_empty() {
        groups
            .iter()
            .filter(|g| g.agents.iter().any(|a| a == "*"))
            .collect()
    } else {
        named
    };
    let mut best: Option<(usize, bool, &str)> = None;
    for (allow, pattern) in chosen.iter().flat_map(|g| g.rules.iter()) {
        if !matches(pattern, path) {
            continue;
        }
        let len = pattern.len();
        let better = match best {
            None => true,
            Some((best_len, best_allow, _)) => {
                len > best_len || (len == best_len && *allow && !best_allow)
            }
        };
        if better {
            best = Some((len, *allow, pattern));
        }
    }
    match best {
        Some((_, false, pattern)) => Verdict::Disallowed(format!("Disallow: {pattern}")),
        _ => Verdict::Allowed,
    }
}

/// Matches a robots.txt path pattern (`*` = any run of characters, trailing `$` = end of path).
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    let p: Vec<char> = pattern.chars().collect();
    let s: Vec<char> = path.chars().collect();
    // reach[j]: the pattern prefix matched so far can end at s[..j].
    let mut reach = vec![false; s.len() + 1];
    reach[0] = true;
    for &c in &p {
        let mut next = vec![false; s.len() + 1];
        if c == '*' {
            let mut on = false;
            for j in 0..=s.len() {
                on |= reach[j];
                next[j] = on;
            }
        } else {
            for j in 0..s.len() {
                if reach[j] && s[j] == c {
                    next[j + 1] = true;
                }
            }
        }
        reach = next;
    }
    if anchored {
        reach[s.len()]
    } else {
        reach.iter().any(|&r| r)
    }
}
