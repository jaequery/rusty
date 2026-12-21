//! `/`: every row of `items`, and a form that adds one through a Server Action
//! (`action` below): errors show next to the field, success redirects back here.
//! It works without JavaScript; with it, the form submits without a page reload.

use crate::components::{Feature, FeatureGrid, Hero};
use rusty::form::{field_error, invalid, value};
use rusty::prelude::*;

/// `POST /` from the form: validates the title, adds the row, redirects back (303).
pub async fn action(req: &Request) -> Result<ActionResult> {
    let input: crate::items::ItemInput = req.form()?;
    let title = input.title.as_deref().map(str::trim).unwrap_or("");
    let mut errors = FieldErrors::new();
    errors.check("title", !title.is_empty(), "Give the item a title.");
    errors.check(
        "title",
        title.chars().count() <= 200,
        "Keep it under 200 characters.",
    );
    if !errors.is_empty() {
        return Ok(ActionResult::invalid(errors));
    }
    crate::items::create(input).await?;
    Ok(ActionResult::redirect("/"))
}

pub async fn page(req: &Request) -> Result<View> {
    let data = req.action_data();
    let items = crate::items::list().await?;
    let count = format!("{} rows in items", items.len());
    let endpoints = vec![
        Feature::new("GET /api/items", "Every item as JSON, newest first."),
        Feature::new(
            "POST /api/items",
            "Create one: {\"title\": \"...\"}. Answers 201 with the new row.",
        ),
        Feature::new("GET /api/items/:id", "One item, or 404."),
        Feature::new(
            "PUT /api/items/:id",
            "Change title and/or done: {\"done\": true}.",
        ),
        Feature::new("DELETE /api/items/:id", "Remove it. Answers 204, or 404."),
        Feature::new(
            "POST / (the form)",
            "A Server Action in app/page.rs: field errors inline, 303 back on success, CSRF-checked.",
        ),
        Feature::new(
            "migrations/0001_init.sql",
            "The schema. Add 0002_*.sql to change it; it is applied on the next start.",
        ),
    ];
    Ok(view! {
        <main>
            <Hero eyebrow={count} title="Rows in. JSON out." lead="A CRUD API over SQLite with rusty::db. The same code runs on Cloudflare Workers with D1.">
                <form method="post" class="w-full max-w-[34rem] data-[pending]:opacity-60">
                    <div class="flex gap-3">
                        <input name="title" maxlength="200" placeholder="A new item" aria-label="Title"
                            value={value(data, "title")} aria-invalid={invalid(data, "title")} aria-describedby="title-error"
                            class="min-w-0 flex-1 rounded-card border border-line bg-panel px-4 py-3 text-paper placeholder:text-faint focus:border-accent focus:outline-none aria-[invalid=true]:border-accent" />
                        <button type="submit" class="rounded-card bg-accent px-5 py-3 font-mono text-xs tracking-[0.12em] text-ink uppercase hover:bg-paper">"Add"</button>
                    </div>
                    <div class="mt-2 font-mono text-xs text-accent">{field_error(data, "title")}</div>
                </form>
            </Hero>
            <section class="mx-auto max-w-[1200px] px-6 desk:px-9">
                <div class="overflow-hidden rounded-card border border-line">
                    <table class="w-full text-left text-[15px]">
                        <thead class="bg-panel font-mono text-[11px] tracking-[0.14em] text-faint uppercase">
                            <tr>
                                <th class="px-5 py-3 font-normal">"id"</th>
                                <th class="px-5 py-3 font-normal">"title"</th>
                                <th class="px-5 py-3 font-normal">"done"</th>
                                <th class="hidden px-5 py-3 font-normal sm:table-cell">"created_at"</th>
                            </tr>
                        </thead>
                        <tbody>
                            for item in items.iter() {
                                <tr class="border-t border-line">
                                    <td class="px-5 py-3 font-mono text-accent">
                                        <a href={crate::routes::api::items::id(item.id)} class="hover:text-paper">{item.id}</a>
                                    </td>
                                    <td class="px-5 py-3 text-paper">{&item.title}</td>
                                    <td class="px-5 py-3 font-mono text-muted">{if item.done { "yes" } else { "no" }}</td>
                                    <td class="hidden px-5 py-3 font-mono text-[13px] text-faint sm:table-cell">{&item.created_at}</td>
                                </tr>
                            }
                            if items.is_empty() {
                                <tr class="border-t border-line"><td colspan="4" class="px-5 py-6 text-muted">"No rows yet. Add one above."</td></tr>
                            }
                        </tbody>
                    </table>
                </div>
            </section>
            <FeatureGrid title="The API" features={endpoints} />
        </main>
    })
}
