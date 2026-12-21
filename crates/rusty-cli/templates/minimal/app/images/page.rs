//! `<Image>`: a responsive, lazily loaded image with a blurred preview. `rusty dev` resizes
//! public/images/hero.jpg on request (`/_rusty/image`); `rusty build` writes AVIF, WebP and
//! JPEG copies to .rusty/images/ ahead of time.

use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Images")
}

pub fn page() -> View {
    view! {
        <main class="mx-auto flex min-h-screen max-w-2xl flex-col justify-center gap-8 px-6 py-24">
            <a href="/" class="font-mono text-sm text-muted hover:text-accent">"← back"</a>
            <h1 class="text-4xl font-semibold tracking-tight">"Images"</h1>
            <p class="text-muted">
                "The photo below is a 1600 px JPEG in public/. "
                <code class="font-mono text-paper">"<Image>"</code>
                " sends each browser a copy sized for its screen, as AVIF or WebP when it can \
                 read them, reserves its space so nothing jumps, and shows a blurred preview \
                 while it loads."
            </p>
            <Image
                src="/images/hero.jpg"
                alt="Dark mountains under a red evening sky and a pale moon"
                width=1600
                height=1000
                sizes="(max-width: 720px) 100vw, 672px"
                priority
                class="h-auto w-full rounded-lg border border-line"
            />
            <p class="text-muted">
                "This app's link previews come from app/opengraph_image.rs: SVG written with "
                <code class="font-mono text-paper">"view!"</code>
                ", rendered to a PNG at "
                <a href="/opengraph-image" class="text-paper underline hover:text-accent">"/opengraph-image"</a>
                "."
            </p>
            <p class="font-mono text-xs text-faint">"public/images/hero.jpg · app/images/page.rs · app/opengraph_image.rs"</p>
        </main>
    }
}
