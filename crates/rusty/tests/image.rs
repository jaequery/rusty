//! `<Image>`: srcset/sizes, intrinsic sizes, lazy/priority loading, blurred previews and the
//! `<picture>` of build-time variants.

use rusty::image::{Format, ImageInfo, Variant};
use rusty::prelude::*;

static TABLE: [ImageInfo; 2] = [
    ImageInfo {
        src: "/built.jpg",
        width: 800,
        height: 400,
        blur: "data:image/png;base64,AAAA",
        hash: "1122334455667788",
        variants: &[
            Variant {
                width: 640,
                format: Format::Avif,
                url: "/_rusty/images/built.11223344.640.avif",
            },
            Variant {
                width: 800,
                format: Format::Avif,
                url: "/_rusty/images/built.11223344.800.avif",
            },
            Variant {
                width: 640,
                format: Format::Webp,
                url: "/_rusty/images/built.11223344.640.webp",
            },
            Variant {
                width: 800,
                format: Format::Webp,
                url: "/_rusty/images/built.11223344.800.webp",
            },
            Variant {
                width: 640,
                format: Format::Jpeg,
                url: "/_rusty/images/built.11223344.640.jpg",
            },
            Variant {
                width: 800,
                format: Format::Jpeg,
                url: "/_rusty/images/built.11223344.800.jpg",
            },
        ],
    },
    ImageInfo {
        src: "/hero.jpg",
        width: 2000,
        height: 1000,
        blur: "data:image/png;base64,iVBORw0KGgo",
        hash: "abcdef0123456789",
        variants: &[],
    },
];

fn register() {
    let _ = rusty::App::new(&rusty::Manifest::EMPTY, Vec::new()).with_images(&TABLE);
}

#[test]
fn width_without_sizes_lists_1x_and_2x() {
    let html =
        view! { <Image src="/photo.jpg" alt="A \"photo\"" width=300 height=200 /> }.into_string();
    assert_eq!(
        html,
        "<img src=\"/_rusty/image?url=/photo.jpg&amp;w=640&amp;q=75\" \
         srcset=\"/_rusty/image?url=/photo.jpg&amp;w=384&amp;q=75 1x, /_rusty/image?url=/photo.jpg&amp;w=640&amp;q=75 2x\" \
         alt=\"A &quot;photo&quot;\" width=\"300\" height=\"200\" loading=\"lazy\" decoding=\"async\">"
    );
}

#[test]
fn sizes_lists_every_allowed_width() {
    let html = view! {
        <Image src="/photo.jpg" alt="" width=1200 height=600 sizes="(max-width: 768px) 100vw, 50vw" priority />
    }
    .into_string();
    assert!(html.contains("&amp;w=16&amp;q=75 16w, "), "{html}");
    assert!(html.contains("&amp;w=3840&amp;q=75 3840w\""), "{html}");
    assert!(
        html.contains(" sizes=\"(max-width: 768px) 100vw, 50vw\""),
        "{html}"
    );
    assert!(
        html.contains(" fetchpriority=\"high\" loading=\"eager\""),
        "{html}"
    );
    assert!(!html.contains("lazy"), "{html}");
}

#[test]
fn public_images_get_their_size_blur_and_version() {
    register();
    let html = view! { <Image src="/hero.jpg" alt="Hero" width=600 quality=80 class="rounded" /> }
        .into_string();
    // Height from the intrinsic aspect ratio, `v` from the content hash.
    assert!(html.contains(" width=\"600\" height=\"300\""), "{html}");
    assert!(
        html.contains("/_rusty/image?url=/hero.jpg&amp;w=640&amp;q=80&amp;v=abcdef01 1x"),
        "{html}"
    );
    assert!(html.contains(" class=\"rounded\""), "{html}");
    assert!(
        html.contains(" style=\"color:transparent;background-size:cover;"),
        "{html}"
    );
    assert!(
        html.contains("href=&#39;data:image/png;base64,iVBORw0KGgo&#39;"),
        "{html}"
    );
    let html = view! { <Image src="/hero.jpg" alt="Hero" placeholder=false /> }.into_string();
    assert!(html.contains(" width=\"2000\" height=\"1000\""), "{html}");
    assert!(!html.contains("style="), "{html}");
}

#[test]
fn build_variants_render_a_picture_of_static_files() {
    register();
    let html = view! { <Image src="/built.jpg" alt="Built" width=400 /> }.into_string();
    assert!(html.starts_with("<picture><source type=\"image/avif\" srcset=\"/_rusty/images/built.11223344.640.avif 640w, /_rusty/images/built.11223344.800.avif 800w\" sizes=\"400px\">"), "{html}");
    assert!(
        html.contains(
            "<source type=\"image/webp\" srcset=\"/_rusty/images/built.11223344.640.webp 640w, "
        ),
        "{html}"
    );
    assert!(html.contains("<img src=\"/_rusty/images/built.11223344.800.jpg\" srcset=\"/_rusty/images/built.11223344.640.jpg 640w, /_rusty/images/built.11223344.800.jpg 800w\" sizes=\"400px\" alt=\"Built\" width=\"400\" height=\"200\""), "{html}");
    assert!(html.ends_with("></picture>"), "{html}");
    assert!(!html.contains("/_rusty/image?"), "{html}");
    // Another quality than the variants': resized on request.
    let html = view! { <Image src="/built.jpg" alt="Built" width=400 quality=90 /> }.into_string();
    assert!(
        html.starts_with("<img src=\"/_rusty/image?url=/built.jpg"),
        "{html}"
    );
}

#[test]
fn svg_and_remote_images() {
    let html = view! { <Image src="/logo.svg" alt="Logo" width=40 height=40 /> }.into_string();
    assert_eq!(html, "<img src=\"/logo.svg\" alt=\"Logo\" width=\"40\" height=\"40\" loading=\"lazy\" decoding=\"async\">");
    let html = Image::new("https://cdn.test/a b.jpg", "Remote")
        .width(100)
        .render()
        .into_string();
    assert!(
        html.contains("/_rusty/image?url=https%3A//cdn.test/a%20b.jpg&amp;w=128&amp;q=75 1x"),
        "{html}"
    );
}
