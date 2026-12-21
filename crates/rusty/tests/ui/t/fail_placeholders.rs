use rusty::prelude::*;

fn main() {
    // `{name}` is not passed.
    let _ = t!("home.greeting");
    // `who` is no placeholder of the message.
    let _ = t!("home.title", who = 1);
}
