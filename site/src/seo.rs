//! Per-page `<head>` tags: title, description, canonical URL, Open Graph and Twitter
//! cards with a static image from `public/og/`.

use rusty::prelude::*;

pub const SITE_NAME: &str = "Rusty";

/// The site's origin, from the request: `https://<host>` (plain `http` on localhost),
/// so canonical and `og:image` URLs are absolute on whatever address serves the site.
pub fn origin(req: &Request) -> String {
    let host = req.header("host").unwrap_or("localhost:3000");
    let local = host.starts_with("localhost") || host.starts_with("127.0.0.1");
    format!("{}://{host}", if local { "http" } else { "https" })
}

/// Metadata for one page. `title` goes through the root layout's template
/// ("Routing · Rusty"); `image` is a file under `public/og/`.
pub fn page_metadata(req: &Request, title: &str, description: &str, image: &str) -> Metadata {
    let origin = origin(req);
    let url = format!("{origin}{}", req.path());
    let image = format!("{origin}/og/{image}");
    let full_title = format!("{title} · {SITE_NAME}");
    Metadata::new()
        .title(title)
        .description(description)
        .canonical(url.clone())
        .open_graph(OpenGraph {
            title: Some(full_title.clone()),
            description: Some(description.to_string()),
            url: Some(url),
            site_name: Some(SITE_NAME.into()),
            kind: Some("website".into()),
            locale: Some("en_US".into()),
            images: vec![image.clone()],
        })
        .twitter(Twitter {
            card: Some("summary_large_image".into()),
            title: Some(full_title),
            description: Some(description.to_string()),
            images: vec![image],
            ..Default::default()
        })
}
