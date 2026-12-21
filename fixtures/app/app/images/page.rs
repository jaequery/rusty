//! `<Image>` (tests/images.rs): resized through `/_rusty/image`, and the Open Graph image of
//! this folder in its metadata.
use rusty::prelude::*;

pub fn metadata() -> Metadata {
    Metadata::new().title("Images")
}

pub fn page() -> View {
    view! {
        <h1>"Images"</h1>
        <Image src="/images/photo.jpg" alt="A gradient" width=160 height=80 priority />
        <Image src="/images/logo.png" alt="" width=64 height=64 sizes="64px" />
    }
}
