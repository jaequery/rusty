//! Server Actions: a default action with validation, named actions (`?/name` or
//! `_action`), an upload, and a webhook that opts out of CSRF checks.
use rusty::form::{field_error, invalid, value};
use rusty::prelude::*;

#[derive(serde::Deserialize)]
struct NewItem {
    title: String,
    #[serde(default)]
    urgent: bool,
    #[serde(default)]
    tags: Vec<String>,
}

pub fn page(req: &Request) -> View {
    let data = req.action_data();
    let message = data.and_then(|d| d.message.clone()).unwrap_or_default();
    view! {
        <main>
            <h1>"Items"</h1>
            <p class="message">{message}</p>
            <form method="post">
                <input name="title" value={value(data, "title")} aria-invalid={invalid(data, "title")} />
                {field_error(data, "title")}
                <input type="checkbox" name="urgent" />
                <button>"Add"</button>
            </form>
            <form method="post" action="?/upload" enctype="multipart/form-data">
                <input type="file" name="pic" />
            </form>
            <form method="get" action="/actions"><input name="q" /></form>
            <form method="post" action="https://elsewhere.example/collect"><input name="x" /></form>
        </main>
    }
}

/// `POST /actions`: validates, then redirects.
pub async fn action(req: &Request) -> Result<ActionResult> {
    let item: NewItem = req.form()?;
    let mut errors = FieldErrors::new();
    errors.check("title", !item.title.trim().is_empty(), "Give it a title");
    if !errors.is_empty() {
        return Ok(ActionResult::invalid(errors));
    }
    if item.title == "boom" {
        return Err(Error::internal("the action failed"));
    }
    let _ = (item.urgent, item.tags);
    Ok(ActionResult::redirect("/actions?created=1"))
}

/// `POST /actions?/saved`: re-renders with a message.
#[action]
pub fn saved() -> ActionResult {
    ActionResult::ok().message("Saved!")
}

/// `POST /actions?/away`: a redirect to another origin (`next`, as a careless app
/// might pass it on).
#[action]
pub fn away(req: &Request) -> ActionResult {
    let next = req
        .form_fields()
        .unwrap_or_default()
        .into_iter()
        .find(|(k, _)| k == "next")
        .map(|(_, v)| v)
        .unwrap_or_else(|| "https://pay.example/checkout".into());
    ActionResult::redirect(next)
}

/// `POST /actions?/upload`: echoes what it received.
#[action]
pub async fn upload(req: &Request) -> Result<ActionResult> {
    let form = req.multipart()?;
    let files: Vec<rusty::serde_json::Value> = form
        .files()
        .iter()
        .map(|f| {
            json!({
                "name": f.name(),
                "filename": f.filename(),
                "content_type": f.content_type(),
                "detected": f.detected_type(),
                "len": f.len(),
            })
        })
        .collect();
    Ok(ActionResult::json(&json!({ "caption": form.field("caption"), "files": files })))
}

/// `POST /actions?/hook`: a webhook (no CSRF checks).
#[action(csrf = false)]
pub async fn hook(req: &Request) -> ActionResult {
    ActionResult::json(&json!({ "received": req.body().len() }))
}
