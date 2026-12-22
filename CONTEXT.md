# Rusty glossary

The words this project uses, and the ones to avoid. How the parts work is in the [overview](.fredrin/memory/concepts/code/overview.md) and the entries it links.

**Adapter**:
The thin layer that connects `App` to a platform: one for the native server, one for Cloudflare Workers.
_Avoid_: driver, server backend

**Bundle** (deploy bundle):
The compiled Worker and its static files, committed in an app's `deploy/` folder. See [hosting bundle](.fredrin/memory/concepts/code/hosting-bundle.md). For browser JavaScript, say "JS bundle".
_Avoid_: artifact, dist

**Stale**:
Of a deploy bundle: built from sources that have since changed, so hosting refuses it. Of a cached page: past its revalidation window, still served while a fresh one renders.
_Avoid_: outdated

**Island**:
A Rust component that renders on the server and becomes interactive in the browser through WebAssembly. The rest of the page stays plain HTML.
_Avoid_: client component, widget

**JS island**:
An element rendered on the server that a JavaScript module from the app's `js/` folder takes over in the browser. Not an island written in JavaScript: it shares no code with islands.
_Avoid_: JS component

**Client navigation**:
Following a same-site link by swapping the part of the page that changed, without a full reload.
_Avoid_: SPA mode, client-side routing

**Server Action**:
A function in a page's file that handles a form post to that page.
_Avoid_: form handler, mutation

**Page cache**:
The store of rendered pages, each reused until its time window passes or its path or tag is revalidated.
_Avoid_: ISR cache

**Hot patch**:
A markup-only edit that `rusty dev` applies to the running app without compiling. Any other edit is a rebuild.
_Avoid_: hot reload, HMR

**Template** (starter template):
A project `rusty new` can create, such as `minimal` or `blog`. The hot-patch code also calls the static strings of one `view!` call a template; say "markup template" for that.
_Avoid_: boilerplate, scaffold

**Coded error**:
An error that starts with a stable `RUSTY-` code listed in the error index. A code is never renumbered or reused.
_Avoid_: error number
