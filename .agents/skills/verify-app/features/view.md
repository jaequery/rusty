# `view!` macro

Code: `crates/rusty-macros/src/view.rs`, `crates/rusty-macros/src/component.rs`, `crates/rusty/src/view.rs`.
Tests: `crates/rusty/tests/view.rs` (`cargo test -p rusty --test view`).

| Action | Expected state |
|---|---|
| `cargo test -p rusty --test view` | all pass: elements, attributes, escaping, `raw()`, `if`/`for`, iterators, components, children |
| In `$APP/app/page.rs` write `<p>hello</p>` (unquoted text) and save | overlay + `dev.log`: `[RUSTY-V002] unexpected \`hello\`` pointing at that token |
| Write `<p>"x"</span>` and save | `[RUSTY-V005] mismatched closing tag: expected \`</p>\`, found \`</span>\`` at the `</span>` span |
| Write `{some_struct}` where the type has no `IntoView` | rustc error `IntoView is not implemented` underlining the expression |
| Render `{"<script>"}` | served HTML contains `&lt;script&gt;` |

Restore the file afterwards. The page returns 200 again after the next reload.
