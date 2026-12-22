use rusty::form::value;
use rusty::prelude::*;

pub fn page(req: &Request) -> View {
    let data = req.action_data();
    view! {
        <main>
            <h1>"Welcome"</h1>
            <form method="post">
                if let Some(message) = data.and_then(|d| d.message.clone()) {
                    <p role="alert">{message}</p>
                }
                <input name="email" type="email" aria-label="Email" value={value(data, "email")} />
                <input name="password" type="password" aria-label="Password" />
                <button>"Sign in"</button>
            </form>
        </main>
    }
}

pub async fn action(req: &Request) -> Result<ActionResult> {
    let fields = req.form_fields()?;
    let sent = |name: &str| {
        fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    };
    if sent("email") != Some("ada@example.com") || sent("password") != Some("correct-horse-battery")
    {
        return Ok(ActionResult::fail(401, FieldErrors::new()).message("Invalid email or password"));
    }
    let session = req.session().await?;
    session.regenerate_id()?;
    session.insert("email", &"ada@example.com")?;
    Ok(ActionResult::redirect("/dashboard"))
}
