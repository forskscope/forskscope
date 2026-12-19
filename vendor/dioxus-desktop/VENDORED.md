# `dioxus-desktop` — F270

**Why it exists.** Neither `dioxus-desktop` 0.7.12 nor its `main` branch
exposes wry's own `WebViewBuilder::with_incognito`. Handoff 153's own
measurement (round 7, review 357) closed the `--disable-features` route:
neither four nor 29 OneAuth/WAM feature names stopped the web view from
writing Windows' own account-token cache
(`%LOCALAPPDATA%\Microsoft\TokenBroker\Cache\*.tbres`), and the 29-name set
also moved the web view outside `forskscope.exe`'s own process tree. The
next experiment is WebView2's own InPrivate mode, which `dioxus-desktop`
does not let a caller reach at all.

**Provenance.** Copied from `dioxus-desktop` **0.7.9** exactly as published
on crates.io — the version already pinned in our `Cargo.lock` — verified
against that lockfile's checksum:

```
sha256 662cd78c73ca3f17346adbf2d64757df40dd0ce20536c05123097fd31828d2bd
```

Only `Cargo.toml` (the published, normalized manifest), `build.rs`, and the
whole of `src/` are copied — everything the library build needs, and
nothing else (`headless_tests/`, the top-level `README.md`, `Cargo.lock`,
`Cargo.toml.orig`, `architecure/`, `.vscode/`, `tsconfig.json` are not
needed to build the crate as a dependency). Every `include_str!`/
`include_bytes!` in `src/` points at a file already inside `src/`
(`src/readme.md`, `src/js/native_eval.js`, `src/assets/*`), so nothing
outside `src/` is pulled in. `build.rs`'s own TypeScript bundling step
(`lazy-js-bundle`) hashes `src/ts/`/`src/js/` and skips regenerating
anything when the hash in `src/js/hash.txt` already matches — unaffected,
since neither of those directories is touched by this patch.

`LICENSE-MIT` and `LICENSE-APACHE` are added from
[DioxusLabs/dioxus](https://github.com/DioxusLabs/dioxus) at tag `v0.7.9` —
the crate tarball ships neither, and MIT requires the notice.

**The diff** (nothing else changes):

- `src/config.rs`: one new field, `pub(crate) incognito: bool` (default
  `false`), and one new public method, `with_incognito(bool)`, mirroring
  `wry::WebViewBuilder::with_incognito`'s own name and the existing
  `with_windows_browser_args`'s style.
- `src/webview.rs`: one `.with_incognito(cfg.incognito)` call added to the
  `WebViewBuilder` chain, right after `.with_transparent(...)` — an
  inherent method on `wry::WebViewBuilder`, not behind a platform
  extension trait, so no new `use` is needed.

**Why it's safe.** Read from wry 0.53.5's own source
(`~/.cargo/registry/.../wry-0.53.5/src/webview2/mod.rs`): the WebView2
environment's data directory comes from `attributes.context`
(`create_environment`, around line 282) — entirely separate from
`incognito`, which only reaches `controller_opts.SetIsInPrivateModeEnabled`
on the controller options (`create_controller`, line 403). So Portable,
`--data-dir` and `--private` all keep their own folders exactly as
configured; incognito changes nothing about where data is written, only
whether WebView2 persists it at all. ForskScope uses no web storage of its
own, so nothing the product relies on is lost either way.

**Wired in** via `[patch.crates-io] dioxus-desktop = { path =
"vendor/dioxus-desktop" }` in the workspace `Cargo.toml`, which also
`exclude`s this directory from the workspace. ForskScope calls
`.with_incognito(true)` on Windows only (`cfg(windows)`), naming F270 in a
comment at the call site.

**Condition for deleting it.** Once `dioxus-desktop` (or wry, through it)
exposes an incognito/InPrivate switch upstream, this patch is no longer
needed: delete `vendor/dioxus-desktop/` and the `[patch.crates-io]` entry.
Also delete it if handoff 153's InPrivate measurement itself fails and the
experiment is reverted — whichever comes first.
