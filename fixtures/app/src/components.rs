use rusty::prelude::*;

#[component]
pub fn Card(title: String, children: View) -> View {
    view! { <section class="card"><h2>{title}</h2>{children}</section> }
}

/// Resolves to `value` after yielding to the executor `n` times (a stand-in for I/O).
pub async fn tick<T>(n: usize, value: T) -> T {
    struct Yield(bool);
    impl std::future::Future for Yield {
        type Output = ();
        fn poll(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<()> {
            if self.0 {
                return std::task::Poll::Ready(());
            }
            self.0 = true;
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        }
    }
    for _ in 0..n {
        Yield(false).await;
    }
    value
}

/// Holds `/session/slow` after it loaded the session, until a test opens it.
pub static SESSION_GATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
