use rusty::prelude::*;

fn main() {
    let name = "Ann";
    let title: String = t!("home.title");
    let greeting = t!("home.greeting", name = name);
    let shorthand = t!("home.greeting", name);
    let items = t!("home.items", count = 3usize);
    // Outside a request: the default locale.
    assert_eq!(title, "Hello");
    assert_eq!(greeting, "Welcome, Ann!");
    assert_eq!(shorthand, greeting);
    assert_eq!(items, "3 items");
    let _ = view! { <p>{t!("home.greeting", name = "<b>")}</p> };
}
