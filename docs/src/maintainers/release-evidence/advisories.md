# Security Advisory Dispositions

**Status: standing document (F56/M4-C4, 2026-08-13).** Lives at
`release-evidence/advisories.md`, not inside a per-cut directory — the
dispositions below are tied to dependency versions and code paths, not to
a release number, so they don't change per release the way per-cut results
do. **Source commit:** see the relevant cut's `release-evidence/<tag>/README.md`
/ `artifacts.md` for which commit's `Cargo.lock` these dispositions apply
to at release time; re-verify (not necessarily re-write) each disposition
against the actual cut commit's dependency graph before Gate D.
**Review date:** 2026-08-11 (original dispositions below); layout amended
2026-08-13; re-verified 2026-12-06, handoff 139 round 2 (F252), against the
tree at `c737efe3`; re-verified again 2026-12-07, handoff 143 (F258), against
the tree after the chrono → jiff migration; **re-verified again 2026-12-21,
handoff 143 round 2 (F271), after `serde_json` 1.0.150 → 1.0.157** — see
"Re-verification, 2026-12-21" below for what moved.
**Reviewer:** implementer (M4-C1 handoff, 2026-08-11); dev team (2026-12-06,
2026-12-07 and 2026-12-21 re-verifications), pending owner/architect
sign-off.

`cargo audit` currently exits 0 while reporting **5 warnings** — 3
`unmaintained`, 2 `unsound` — plus 2 further advisories suppressed outright in
`.cargo/audit.toml`. (At the 2026-08-11 review this was 14 — 12
`unmaintained`, 2 `unsound`; at the 2026-12-06 review this was 9 — 4
`unmaintained`, 4 `unsound`, 1 `yanked`; see the re-verifications below for
exactly what changed and why.) Per Gate C: *"`cargo audit` exit success is
not sufficient by itself. Every unsoundness advisory must have a
reachability statement, owner, review date, and upgrade trigger in the
release evidence."* Per advisory N5: *"keep policy-pass distinct from a
clean advisory set."* This document is that distinction, made explicit. A
green `cargo audit` here means *reviewed and accepted*, not *clean*.

## Re-verification, 2026-12-21 (handoff 143 round 2, F271)

The daily `audit.yml` scheduled workflow had been red since 2026-11-22 with nobody tying it to a
finding (F271, process note below). `audit.yml` scans two lockfiles — the root's and
`xtask/Cargo.lock`, `xtask`'s own separate workspace — and this re-verification's first pass
(2026-12-21) covered only the root one. `cargo audit` against `main`'s root lockfile on
2026-12-21 reported **3 vulnerabilities**, all `serde_json` 1.0.150:

- **RUSTSEC-2026-0649**, "Deserializing RawValue from Map skips JSON validation" — published
  2026-12-07, fixed in 1.0.157.
- **RUSTSEC-2026-0650**, "Parsing Value from untrusted input can overflow stack" — published
  2026-12-07, fixed in 1.0.157.
- **RUSTSEC-2026-0659**, "Deserialization of `bool` in a map key can produce non-UTF-8 error
  message" — published 2026-12-08, fixed in 1.0.156.

2026-12-07's own re-verification (above) ran the day after -0649/-0650 were published and didn't
catch them.

**Reachability, read against the vendored `serde_json` 1.0.157 source, not just each advisory's
title:**

- **-0649 and -0650 both require the `raw_value` Cargo feature.** Both center on
  `"$serde_json::private::RawValue"`, the magic field name `raw_value`'s `RawValue` type uses
  internally; -0649's trigger is deserializing a `RawValue` *from* a `Map<String, Value>`
  already holding untrusted data, and -0650's is the same token bypassing the 128-deep nesting
  guard while parsing into `Value`. In the vendored source
  (`~/.cargo/registry/.../serde_json-1.0.157/src/de.rs`), `deserialize_raw_value` and
  `ignore_raw_value` are `#[cfg(feature = "raw_value")]`, and so is the `deserialize_newtype_struct`
  dispatch that recognizes the token and calls them (lines ~1281, ~1293, ~1844-1847, ~2412-2415).
  `cargo tree -i serde_json -e features` shows no crate in this workspace reaching `raw_value`
  (or `arbitrary_precision`/`preserve_order`) — the code these two advisories describe is not
  compiled into our binary at all, regardless of what any caller parses.
- **-0659 is not feature-gated** (`MapKey::deserialize_bool` in `de.rs` is unconditional), but it
  needs a direct JSON-text deserialize into a Rust map with a `bool` key type
  (`HashMap<bool, _>`/`BTreeMap<bool, _>`), with an object key starting non-ASCII.
  `grep -rn "HashMap<bool\|BTreeMap<bool\|Map<bool" crates/` finds nothing anywhere in this
  workspace — there is no such type to deserialize into.
- **Every one of our own `serde_json::from_str`/`from_slice` call sites** —
  `forskscope-commands/src/mcp/jsonrpc.rs` (the MCP client's JSON-RPC, into `Value`),
  `update_check.rs` (GitHub's response, into a one-field `LatestRelease { tag_name: String }`,
  never `Value`), and `forskscope-desktop`'s `persist/schema/{settings,session,repository}.rs`
  (local files the user owns, into `Value`) — never touch `RawValue` and never deserialize into
  a bool-keyed map. None of the three advisories had a reachable path in this codebase before
  the bump either; it closes `cargo audit` and removes code none of our callers could have
  triggered regardless.

**The fix (root lockfile):** `cargo update -p serde_json --precise 1.0.157`. Nothing else moved
(`cargo update`'s own output: `Updating serde_json v1.0.150 -> v1.0.157`, "212 unchanged
dependencies behind latest"). `cargo xtask third-party-licenses` regenerated clean — same MIT
license text, only the version string in the file's own crate list changed.

`cargo audit --file Cargo.lock` after the bump: **EXIT=0**, 0 vulnerabilities. The same 5
warnings as 2026-12-07's re-verification (3 `unmaintained`, 2 `unsound` — `fxhash`, `paste`,
`proc-macro-error`, `glib`, `rand`), same versions, same paths, unchanged by this bump.

**xtask's own lockfile, round 3 (2026-12-22):** the scheduled `audit.yml` run on `8323c42b`
(2026-12-21) failed on its second scan — `xtask/Cargo.lock` still had `serde_json` 1.0.154, with
the same three advisories, since round 2 only bumped the root lockfile and neither the dev team
nor I ran `cargo audit` against xtask's own. **Reachability:** xtask is build tooling and never
ships; it parses JSON only from local subprocess output and local files it writes itself —
`cargo-about`'s report (`third_party_licenses.rs`), `cargo metadata`'s schema and output
(`json_schema.rs`), and `niri msg`'s own IPC plus its own `layout-check` evidence `.jsonl`
(`layout_check.rs`) — never a `Value` from outside the repo. Its `serde_json` has the same
`default`/`std`-only feature set as the root's (`cargo tree -e features -i serde_json` inside
`xtask/`), so -0649/-0650 are equally not compiled in, and the same `grep` for a `bool`-keyed map
finds nothing under `xtask/src/` either — -0659 was never reachable there regardless. Fixed the
same way: `cargo update --manifest-path xtask/Cargo.toml -p serde_json --precise 1.0.157`
(`Updating serde_json v1.0.154 -> v1.0.157`, "20 unchanged dependencies behind latest"; nothing
else moved). `cargo audit --file xtask/Cargo.lock` after: **EXIT=0**, 0 vulnerabilities — 3
`yanked` warnings remain (`serde`/`serde_core`/`serde_derive` 1.0.229), pre-existing and
untouched by this bump, out of this round's scope.

**Process, for the record (F271):** a failing scheduled workflow (`audit.yml`) went unnoticed
for a month because nobody checked its run history outside the days someone happened to run
`cargo audit` locally. From now on, check `audit.yml`'s last run at any review that touches
dependencies, and at release prep.

## Re-verification, 2026-12-07 (handoff 143, F258)

Re-verified against `cargo audit` after this handoff's own dependency work:
`chrono` → `jiff` (F258's own purpose), plus the three precise lockfile
patches the handoff named (`tokio` → 1.53.3, `rustix` → 1.1.6,
`pin-project-lite` → 0.2.19). **What moved since 2026-12-06:**

- **Gone — the vulnerable/unmaintained crate is no longer in the dependency
  graph at all:** `chrono` 0.4.45 / `RUSTSEC-2026-0543` (§2's own flagged
  exception, below) — replaced outright by `jiff`, which carries no
  advisory. `cargo tree -i chrono --target all` now finds no package.
- **Gone — fixed by the exact version the advisory itself names:** `tokio`
  1.52.3 → 1.53.3 / `RUSTSEC-2026-0386` (§1) — the advisory's own "Fixed in"
  list names 1.53.3; `rustix` 1.1.4 → 1.1.6 / `RUSTSEC-2026-0486` (§1) — the
  advisory's own text names 1.1.6. Both were previously accepted here as
  *not reachable*; they are now not even present in the unfixed version, a
  stronger disposition than reachability ever was.
- **Gone — yanked version replaced:** `pin-project-lite` 0.2.17 → 0.2.19
  (§2a) — the owner/architect's own "whenever convenient" note in that
  section's prior text; done as part of this handoff's named patch set.
- **Unchanged, re-confirmed:** `glib` 0.18.5 / `RUSTSEC-2024-0429` and `rand`
  0.7.3 / `RUSTSEC-2026-0097` (§1); `fxhash`, `paste`, `proc-macro-error`
  (§2); the two suppressed `quick-xml` 0.39.4 advisories (§3) — same
  versions, same paths, same reachability as 2026-12-06.
- **`.cargo/audit.toml` is unchanged** by this re-verification, per this
  handoff's own non-change-scope.

## Re-verification, 2026-12-06 (handoff 139 round 2, F252)

This document's own header requires re-verifying every disposition against
the cut commit's dependency graph before Gate D — done here against
`cargo audit` on the tree at `c737efe3` (571 crate dependencies scanned).
**What moved since 2026-08-11:**

- **Gone — withdrawn upstream, not fixed by a version bump:** all nine
  gtk-rs 0.18 GTK3-binding advisories in §2's table (`atk`, `atk-sys`, `gdk`,
  `gdk-sys`, `gdkwayland-sys`, `gdkx11-sys`, `gtk`, `gtk-sys`,
  `gtk3-macros`). Each advisory's own file now carries `withdrawn =
  "2026-08-14"` — gtk-rs's "Development was picked up again" update (its
  own advisory text, "Update" section) un-archived the repository, so
  RustSec withdrew the "no longer maintained" notice for the whole family
  at once, the same day across all nine. The crates themselves are
  unchanged, still exactly `0.18.2` in `Cargo.lock` — nothing here was
  upgraded or removed. Kept below, marked gone, not deleted.
- **New — four warnings this document never carried a disposition for:**
  `chrono` (`RUSTSEC-2026-0543`, unmaintained — §2), `tokio`
  (`RUSTSEC-2026-0386`, unsound — §1), `rustix` (`RUSTSEC-2026-0486`,
  unsound — §1), and `pin-project-lite` 0.2.17 (yanked, no RUSTSEC id — new
  §2a). Each gets a full disposition below, in this page's existing format.
- **Unchanged, re-confirmed:** `glib` 0.18.5 / `RUSTSEC-2024-0429` and `rand`
  0.7.3 / `RUSTSEC-2026-0097` (§1); `fxhash`, `paste`, `proc-macro-error`
  (§2); the two suppressed `quick-xml` 0.39.4 advisories (§3) — same
  versions, same paths, same reachability as 2026-08-11.
- **`.cargo/audit.toml` is unchanged** by this re-verification, per the
  handoff's own non-change-scope.

---

## 1. Unsoundness advisories — full disposition

### RUSTSEC-2024-0429 — `glib` 0.18.5

**Title:** Unsoundness in `Iterator`/`DoubleEndedIterator` impls for
`glib::VariantStrIter`

**What the advisory says:** `VariantStrIter::impl_get` (the internal method
backing `next`/`nth`/`last`/`next_back`/`nth_back`) passes an immutable
reference to a raw pointer into a C function that mutates it in place as an
out-argument. Under optimization, the write is disregarded, and every call
violates `CStr::from_ptr`'s safety requirement of pointing at a valid C
string — producing crashes from NULL-pointer dereferences. Fixed in `glib`
0.20.0 by passing the pointer as `&mut` instead of `&`.

**Dependency path.** `glib` is transitive through the Linux GTK/WebKitGTK
desktop backend, reached via `dioxus-desktop` → (`tao`, `wry`, `muda`,
`tray-icon`) → `gtk`/`gdk`/`webkit2gtk` → `glib`. None of ForskScope's own
crates (`forskscope-compare`, `forskscope-report`, `forskscope-edit`,
`forskscope-desktop`, `forskscope-ui-logic`, `forskscope` - the package
RFC-093's amendment renamed from `forskscope-ui`) ever depends on `glib`
directly — confirmed by `grep -rn "glib::\|use glib" crates/` finding no
matches.

**Reachability — not reachable, established two ways.** `VariantStrIter::new`
(`glib-0.18.5/src/variant_iter.rs:108-109`) is `pub(crate)` — **the type has
no external constructor at all**, a compiler-enforced fact checked by
reading one visibility modifier, not by searching for absence of a call
site. The only route in from outside `glib` is
`glib::Variant::array_iter_str(&self) -> Result<VariantStrIter, ...>`
(`glib-0.18.5/src/variant.rs:843`), which wraps `new` for library-internal
use. Stating the disposition as "no external construction path exists"
(review 056) is both stronger and cheaper to re-verify than "nothing
currently calls the one public constructor": the `pub(crate)` check is a
one-line grep the compiler itself already enforces for every external
crate, with no risk of a macro-expanded or otherwise-obscured call site
being missed the way a text search always risks. The full-source grep below
is the second, independent confirmation — that nothing calls
`array_iter_str` either, so even the crate-internal path glib itself
provides goes unused by anything downstream. Searched every locally cached
version of every crate in the dependency chain that could reach `glib`
(`atk`, `atk-sys`, `cairo-rs`, `gdk`, `gdk-pixbuf`, `gdk-sys`, `gio`,
`glib-macros`, `gtk`, `gtk-sys`, `gtk3-macros`, `muda`, `tao`, `tray-icon`,
`webkit2gtk`, `webkit2gtk-sys`, `wry`) for any call to `.array_iter_str(`:

```text
$ grep -rln "array_iter_str" ~/.cargo/registry/src/*/*/src
glib-0.18.5/src/variant.rs        # the definition itself
glib-0.18.5/src/variant_iter.rs   # the Iterator/DoubleEndedIterator impls
```

No other crate's source — including every crate actually in this project's
resolved dependency chain to `glib` — calls it. `glib::Variant`'s
string-array iteration API exists to support GVariant/D-Bus interop (menu
definitions, application actions with string-list parameters); nothing in
ForskScope's window-toolkit usage (a single top-level application window, no
D-Bus service, no GMenu/GAction string-array construction) exercises that
surface.

**Owner:** nabbisen.

**Review date:** 2026-08-11.

**Upgrade trigger:** `atk`/`gdk`/`gtk`/`webkit2gtk` (the gtk-rs 0.18 family)
publish a release depending on `glib >= 0.20`, or `dioxus-desktop`/`tao`/
`wry`/`muda`/`tray-icon` bump their own gtk-rs dependency past that line —
whichever lands first pulls a fixed `glib` in automatically. Revisit
immediately if any future ForskScope code (or a dependency bump) begins
constructing/iterating `glib::Variant` string arrays, which would change this
disposition's premise regardless of the trigger above.

**Release decision:** Accept. Not reachable; no ForskScope code path, and no
code in the resolved dependency graph, exercises the unsound API.

---

### RUSTSEC-2026-0097 — `rand` 0.7.3

**Title:** Rand is unsound with a custom logger using `rand::rng()`

**What the advisory says:** unsound only when *all* of: the `log` and
`thread_rng` features are enabled, a custom `log::Log` implementation is
installed as the global logger, that logger itself calls `RngCore` methods on
`ThreadRng`, `ThreadRng` reseeds while inside that logger call (every ~64kB
of generated data), and trace-level logging is active (or warn-level with
`getrandom` failing). None of these are inherent to merely depending on
`rand` 0.7.3 — the unsound path requires an application to wire a custom
logger into `rand`'s internals.

**Dependency path — established via `cargo tree -i rand@0.7.3 --target all`.**
`--target all` is required: `cargo tree -i rand@0.7.3 -p forskscope`
(the obvious command a future reviewer would reach for first) prints
*"nothing to print"* and suggests `--target all` itself, because the whole
path is `[build-dependencies]`-only and `cargo tree` filters those out of
the default host-target view. **A future reviewer running the shorter
command without `--target all` will see no output and could conclude the
advisory has lapsed — it has not; the dependency is still present, just
invisible to that command.** Noted here so re-verification doesn't require
rediscovering this (review 056).

```text
rand v0.7.3
└── phf_generator v0.8.0
    └── phf_codegen v0.8.0
        [build-dependencies]
        └── selectors v0.24.0
            └── kuchikiki v0.8.8-speedreader
                └── wry v0.53.5
                    └── dioxus-desktop v0.7.9
                        └── forskscope-ui v0.166.1
```

**Reachability — not reachable, on two independent grounds.**

1. **It is a build-time-only dependency.** The entire path to `rand` passes
   through a `[build-dependencies]` edge (`phf_codegen`, used by `selectors`'
   own build script to generate a perfect-hash-function lookup table at
   compile time). `rand` 0.7.3 is never a runtime dependency of the shipped
   `forskscope` binary (built from the package of the same name,
   `forskscope-ui` until RFC-093's amendment) — it does not link into the artifact
   users run, only into the build process that produces it. This also
   answers the handoff's specific question of *why* a `rand` 0.7 is still in
   the graph at all: it's an old, stable, unmaintained-but-inert build tool
   nobody has had reason to touch, not a live runtime choice.
2. **Even within that build-time context, the unsound preconditions aren't
   met.** `phf_generator`'s own source (a small, self-contained codegen
   crate) defines no custom `log::Log` implementation, and nothing in
   ForskScope's own build (`build.rs`, `xtask`, or the workspace `Cargo.toml`)
   installs a global logger during compilation. Absent a custom logger
   calling back into `ThreadRng` during a reseed, the specific aliasing bug
   cannot occur.

**Owner:** nabbisen.

**Review date:** 2026-08-11.

**Upgrade trigger:** `kuchikiki`, `selectors`, or `phf_codegen` publish a
release moving off `rand` 0.7, or `wry` moves off `kuchikiki`/`selectors`
entirely (both are plausible independent of any advisory pressure — this is
old, likely-legacy tooling in that dependency's own build chain). Revisit if
any future build script in this workspace installs a custom global logger,
which is not expected but would change this disposition's second ground.

**Release decision:** Accept. Not reachable at runtime (build-dependency
only), and the unsound preconditions are not met even during the build
itself.

---

### RUSTSEC-2026-0386 — `tokio` 1.52.3 (gone, 2026-12-07)

**Gone as of 2026-12-07 (handoff 143, F258's own named lockfile patch):**
`cargo update -p tokio --precise 1.53.3` moved the resolved version past the
advisory's own "Fixed in" list (1.51.6, 1.53.3, 1.54.0). `cargo audit` no
longer reports this advisory at all. The reachability analysis below is kept
for history — it was the disposition while 1.52.3 was still resolved — but
the release decision no longer depends on it.

**Title:** `AsyncFd::new` and related constructors violate I/O safety.

**What the advisory says:** `tokio::io::unix::AsyncFd`'s safe constructors
(`new`, `with_interest`, `try_new`, `try_with_interest`) accept any
`T: AsRawFd` without requiring proof the file descriptor is owned and valid.
Closing/replacing the underlying fd while the `AsyncFd` is alive, combined
with fd-number reuse by the OS, can free an internal allocation still
registered with `epoll`/`kqueue`, a use-after-free when a readiness event
later fires. Fixed (constructors deprecated in favor of `unsafe` `register`/
`register_with_interest`) in 1.51.6, 1.53.3, and 1.54.0.

**Dependency path.** `tokio` is a direct, workspace-declared dependency
(`forskscope-ui/Cargo.toml`, workspace `Cargo.toml`) with only the `rt`,
`rt-multi-thread`, `sync`, and `time` features enabled — confirmed by `grep
-n "tokio\s*=" Cargo.toml crates/*/Cargo.toml` finding no other crate adding
further features. `dioxus-asset-resolver`/`dioxus-desktop` also depend on
`tokio` (pulling in its empty `default` feature set, which enables nothing —
`tokio`'s own `Cargo.toml` has `default = []`), and `dioxus-desktop`'s
`tokio_runtime` feature additionally turns on `io-util`.

**Reachability — not reachable, by a compiler feature gate, not a text
search.** `tokio::io::unix::AsyncFd` lives behind `cfg_net_unix!`
(`tokio-1.52.3/src/io/mod.rs:255`), which expands only when the `net`
feature is enabled. `cargo tree -p tokio -e features -i tokio` shows the
full resolved feature set across every dependent in this graph — `rt`,
`rt-multi-thread`, `sync`, `time`, `bytes`, `io-util`, and tokio's own empty
`default` — with no `net` anywhere in it. `AsyncFd`'s module is therefore
never compiled into any binary ForskScope ships, the same class of guarantee
as `glib::VariantStrIter::new`'s `pub(crate)` above: not "nothing calls it",
but "the code implementing it isn't even present." Confirmed independently:
`grep -rn "AsyncFd" crates/` and the same search over
`dioxus-asset-resolver`'s and `dioxus-desktop`'s cached source both find no
matches either.

**Owner:** nabbisen.

**Review date:** 2026-12-06.

**Upgrade trigger:** any future feature addition to tokio's workspace
declaration, or to any dependent's own `tokio` features, that turns on
`net`. Revisit immediately if that happens — it would change this
disposition's premise regardless of whether `AsyncFd` is then actually
called.

**Release decision:** Accept. Not reachable: the unsound module is not
compiled in under this project's resolved feature set.

---

### RUSTSEC-2026-0486 — `rustix` 1.1.4 (gone, 2026-12-07)

**Gone as of 2026-12-07 (handoff 143, F258's own named lockfile patch):**
`cargo update -p rustix --precise 1.1.6` moved the resolved version to the
advisory's own stated fix version. `cargo audit` no longer reports this
advisory at all. The reachability analysis below is kept for history — it
was the disposition while 1.1.4 was still resolved — but the release
decision no longer depends on it.

**Title:** xattr functions mark unwritten bytes as initialized when given a
zero-length buffer.

**What the advisory says:** `rustix::fs::{getxattr, lgetxattr, fgetxattr,
listxattr, llistxattr, flistxattr}` write into a `Buffer` and mark as many
bytes initialized as the syscall reported — but a zero-length buffer makes
the OS treat the call as a size query (it writes nothing, only returns a
size), and rustix still marked that many bytes initialized. A `Vec` whose
length equals its capacity, passed through `spare_capacity`, produces such a
zero-length buffer, and the vector's length is then set past memory that was
never written — undefined behavior reachable from safe code. (An empty
`&mut [MaybeUninit<u8>]` panics instead of triggering the bug.) Fixed in
1.1.6; affects `>= 1.0.0, < 1.1.6` — the resolved 1.1.4 is inside that range.

**Dependency path.** Both a direct dependency (`rustix = { version = "1",
default-features = false, features = ["fs"] }`, workspace `Cargo.toml`) and
transitive via `gethostname` → `x11rb` → `global-hotkey` →
`dioxus-desktop`; `memfd` → `subsecond`/`dioxus-core` → `dioxus`; `tempfile`;
`wayland-backend`/`wayland-client` → `rfd`/`wayland-protocols`; and `x11rb`
directly (`cargo tree -i rustix --target all`).

**Reachability — not reachable, verified at the one real call site plus a
source search of every other path.** `grep -rn "getxattr\|rustix::fs"
crates/` finds exactly one call: `forskscope-desktop/src/platform.rs:252`,
`document_portal_host_path` (RFC-095 §4.4, reading the Flatpak document
portal's `user.document-portal.host-path` attribute):

```rust
let mut buf = [0u8; 4096];
let len = rustix::fs::getxattr(path, DOCUMENT_PORTAL_HOST_PATH_ATTR, &mut buf[..]).ok()?;
```

`buf` is a fixed `[0u8; 4096]` array; `&mut buf[..]` is always a 4096-byte
slice, never zero-length — the advisory's defect requires a zero-length
buffer specifically, which this call can never pass. The other five named
functions (`lgetxattr`, `fgetxattr`, `listxattr`, `llistxattr`,
`flistxattr`) are not called anywhere in ForskScope's own code at all. For
the transitive paths: `grep -rl "getxattr\|listxattr"` over the cached
source of every crate on those paths (`gethostname`, `memfd`, `tempfile`,
`wayland-backend`, `x11rb`, `native-tls`, `tungstenite`) finds no match in
any of them — none of these crates use rustix's xattr API at all.

**Owner:** nabbisen.

**Review date:** 2026-12-06.

**Upgrade trigger:** `rustix` publishes `>= 1.1.6` and some dependent in this
graph picks it up (routine churn, not advisory-driven, since none of the
affected functions are reachable here). Revisit immediately if
`forskscope-desktop/src/platform.rs`'s `document_portal_host_path` is ever
changed to use a caller-sized or zero-length buffer, which would change this
disposition's premise.

**Release decision:** Accept. Not reachable: the one real call site never
passes a zero-length buffer, and no other path in the graph calls any of the
six affected functions.

---

## 2. Unmaintained advisories — policy statement

**Policy.** An `unmaintained` RustSec advisory means the crate's authors have
stated they will not publish further updates — it is a statement about
*future support*, not a report of a specific defect in the code as it
exists today. For this project's risk posture:

- An unmaintained crate is accepted to remain in the dependency graph when
  (a) it has no separately-reported vulnerability of its own, and (b) it is
  reached through a version-pinned, actively-maintained parent crate that
  controls when and whether to move off it.
- **A pass under this policy is explicitly not the same as a clean advisory
  set.** `cargo audit`'s exit-0 with warnings is a passive default, not an
  evaluated decision (N5) — this section is that decision, recorded once
  rather than re-litigated per advisory.
- An unmaintained crate becomes a blocker — requiring an upgrade path or a
  documented mitigation before the next release — the moment RustSec (or any
  other source) attaches an actual vulnerability advisory to it, or the
  parent crate that pulls it in stops updating in turn.

**Currently live, by dependent family:**

| Crate | Version | Advisory | Pulled in via |
|---|---|---|---|
| `fxhash` | 0.2.1 | RUSTSEC-2025-0057 | transitive, hashing utility |
| `paste` | 1.0.15 | RUSTSEC-2024-0436 | transitive, proc-macro token-pasting helper |
| `proc-macro-error` | 1.0.4 | RUSTSEC-2024-0370 | transitive, proc-macro error-reporting helper |

`fxhash`, `paste`, and `proc-macro-error` are unrelated small utility crates
pulled in transitively; each is a leaf dependency of some other actively
maintained crate in the graph, not a direct ForskScope dependency.

**`chrono` / `RUSTSEC-2026-0543` is gone, 2026-12-07 (handoff 143, F258).**
This was previously a flagged exception here, not a routine entry — the
policy's condition (b) above ("reached through a version-pinned,
actively-maintained parent crate that controls when and whether to move off
it") never held for `chrono`, since it was declared directly by
`forskscope`/`forskscope-commands`/`forskscope-compare` themselves, and the
advisory's own text named `jiff` as an alternative. F258 did exactly that
migration: `chrono` and its transitive dependencies
(`iana-time-zone`, `iana-time-zone-haiku`, `android_system_properties`,
`windows-core`, `windows-result`, `windows-strings`) are no longer in
`Cargo.lock` at all (`cargo tree -i chrono --target all` finds no package),
replaced by `jiff` 1.1.0 and its own sub-crates, none of which carry an
advisory. Nothing left for the owner/architect to flag on this one.

**Gone — withdrawn upstream, not fixed by a version bump, 2026-12-06:**

| Crate | Version | Advisory | Status |
|---|---|---|---|
| `atk` | 0.18.2 | RUSTSEC-2024-0413 | withdrawn 2026-08-14 |
| `atk-sys` | 0.18.2 | RUSTSEC-2024-0416 | withdrawn 2026-08-14 |
| `gdk` | 0.18.2 | RUSTSEC-2024-0412 | withdrawn 2026-08-14 |
| `gdk-sys` | 0.18.2 | RUSTSEC-2024-0418 | withdrawn 2026-08-14 |
| `gdkwayland-sys` | 0.18.2 | RUSTSEC-2024-0411 | withdrawn 2026-08-14 |
| `gdkx11-sys` | 0.18.2 | RUSTSEC-2024-0414 | withdrawn 2026-08-14 |
| `gtk` | 0.18.2 | RUSTSEC-2024-0415 | withdrawn 2026-08-14 |
| `gtk-sys` | 0.18.2 | RUSTSEC-2024-0420 | withdrawn 2026-08-14 |
| `gtk3-macros` | 0.18.2 | RUSTSEC-2024-0419 | withdrawn 2026-08-14 |

This was the gtk-rs 0.18 GTK3-binding family (the same family the
`unsound`-advisory `glib` 0.18.5 belongs to, above) — all nine advisories
carry `withdrawn = "2026-08-14"` in the RustSec advisory-db, matching the
"Update" note on each: gtk-rs's repository was un-archived and development
resumed, so RustSec withdrew the "no longer maintained" notice for the whole
family the same day. **The crates themselves did not change** — still
`0.18.2` in `Cargo.lock`, same as the 2026-08-11 review; nothing here was
upgraded, downgraded, or removed. No longer live in `cargo audit`'s output,
so no longer a §2 policy entry, but kept here rather than deleted, per this
document's own re-verification standard.

---

## 2a. Yanked crate — policy statement

**Policy.** A `yanked` warning means the crate's own version was pulled from
crates.io by its publisher — a packaging signal, not a vulnerability report;
`cargo audit` reports it with no RUSTSEC id and no advisory text, since none
exists for it. It is accepted when the yanked version still builds and
functions as published (yanking does not remove it from already-downloaded
registry caches or already-published `Cargo.lock` files, only from future
dependency resolution), and nothing else known indicates a defect behind the
yank.

### `pin-project-lite` 0.2.17 — yanked, no RUSTSEC id (gone, 2026-12-07)

**Gone as of 2026-12-07 (handoff 143, F258's own named lockfile patch):**
`cargo update -p pin-project-lite --precise 0.2.19` moved the resolved
version to the unyanked release named in this section's own "Reachability"
note below. `cargo audit` no longer reports this warning at all. The rest
of this section is kept for history.

**Dependency path.** Direct dependency of `futures-util`, in turn a direct
dependency of `dioxus-core` (native, not WebAssembly-gated — compiled on
every platform ForskScope ships) and of `futures-executor` (via `glib`'s own
GLib main-loop integration). Also reachable via `js-sys` → `getrandom`/`zip`
→ `calamine`'s WebAssembly-only support, which is inert on every target
this project actually builds (`deny.toml`'s `[graph] targets` lists only
`x86_64-unknown-linux-gnu`, the two Windows triples, and
`aarch64-apple-darwin` — no `wasm32-*` target) — but the `dioxus-core`/
`futures-executor` path above means `pin-project-lite` is a real, compiled
dependency on every platform regardless, not merely a wasm-only artifact of
how `cargo` resolves one lockfile for every target.

**Reachability:** not applicable in the usual sense — this isn't an advisory
naming an unsound function to search for; it's a yank with no stated reason
visible in the local advisory-db or registry index cache. `pin-project-lite`
0.2.19 exists on crates.io and is not yanked.

**Owner:** nabbisen.

**Review date:** 2026-12-06.

**Upgrade trigger:** none required before this is a problem — `cargo update
-p pin-project-lite` to 0.2.19 would clear this warning outright and is a
lockfile-only change (no manifest edit, since no crate in this graph pins
`pin-project-lite` itself). Left to the owner/architect to do whenever
convenient; out of this slice's scope (handoff 139 round 2 names only the
dependency moves already described, and this isn't one of them).

**Release decision:** Accept. No stated defect behind the yank; trivially
clearable later at the owner/architect's discretion.

---

## 3. Suppressed advisories — restated from `.cargo/audit.toml`

`.cargo/audit.toml` carries this rationale as a code comment:

> quick-xml 0.39 remains only through wayland-scanner, a proc-macro/codegen
> dependency in the GTK/Dioxus Wayland stack. The runtime XLSX parser path
> through sheets-diff/calamine has been removed, so user-supplied workbook
> XML no longer reaches this vulnerable quick-xml version. `cargo xtask
> audit-deps` enforces that this exception remains limited to the reviewed
> path.

That rationale is accurate, verified independently below, and restated here
in the same four-field form as the unsoundness advisories — a comment in a
config file is not release evidence.

### RUSTSEC-2026-0194 — `quick-xml` 0.39.4 — quadratic duplicate-attribute check

**What it is:** `BytesStart::attributes()`'s default duplicate-name check is
`O(N²)` in the number of attributes on one start tag — a crafted tag with a
large, unbounded attribute count can pin a CPU core parsing untrusted XML.
Fixed in `quick-xml` 0.41.0.

**Dependency path — `cargo tree -i quick-xml --target all`:**
```text
quick-xml v0.39.4
└── wayland-scanner v0.31.10 (proc-macro)
    └── wayland-client / wayland-protocols → rfd → dioxus-desktop → forskscope-ui
```

**Reachability:** not reachable. `wayland-scanner` is a `proc-macro`,
build-time-only crate that parses the Wayland protocol's own bundled XML
specification files (fixed, project-controlled inputs shipped inside the
`wayland-protocols`/`wayland-client` crate sources) to generate Rust bindings
at compile time. It never parses attacker-supplied or user-supplied XML at
runtime — ForskScope's own XLSX/XML-adjacent code path (`sheets-diff`/
`calamine`) has been removed entirely (security-disabled per an earlier
decision), so there is no runtime XML-parsing surface in this project at all
that this advisory's DoS could reach.

**Owner:** nabbisen. **Review date:** 2026-08-11. **Upgrade trigger:**
`wayland-scanner` publishes a release depending on `quick-xml >= 0.41`, or
this project's Wayland dependency chain changes. **Enforcement:** `cargo
xtask audit-deps`'s `assert_quick_xml_path_is_reviewed` fails the gate if
`quick-xml`'s only immediate dependent stops being `wayland-scanner` —
i.e., if this exception's premise ever stops holding, the build breaks
before a silent scope-widening could happen.

**Release decision:** Accept, suppressed via `.cargo/audit.toml`, enforced
by `cargo xtask audit-deps`.

### RUSTSEC-2026-0195 — `quick-xml` 0.39.4 — unbounded namespace-declaration allocation

**What it is:** `NsReader` allocates an internal `NamespaceBinding` per
`xmlns`/`xmlns:*` attribute on every start tag, with no upper bound, before
the caller ever sees the event — a crafted tag can force large heap
allocations independent of any input-size limit the caller enforces. Fixed
in `quick-xml` 0.41.0 (configurable cap, default 256).

**Dependency path:** identical to RUSTSEC-2026-0194 above —
`wayland-scanner`'s build-time-only use of `quick-xml`.

**Reachability:** not reachable, for the same reason as RUSTSEC-2026-0194:
`wayland-scanner` parses fixed, non-adversarial protocol XML at build time
only; there is no runtime XML-parsing surface in this project reachable by
an attacker.

**Owner:** nabbisen. **Review date:** 2026-08-11. **Upgrade trigger:** same
as RUSTSEC-2026-0194. **Enforcement:** same — `cargo xtask audit-deps`.

**Release decision:** Accept, suppressed via `.cargo/audit.toml`, enforced
by `cargo xtask audit-deps`.

---

## 4. Summary table

| ID | Crate | Class | Reachable? | Decision |
|---|---|---|---|---|
| RUSTSEC-2024-0429 | glib 0.18.5 | unsound | No — no call site to the only constructor anywhere in the resolved dependency source | Accept |
| RUSTSEC-2026-0097 | rand 0.7.3 | unsound | No — build-dependency only, never linked into the shipped binary; unsound preconditions also unmet at build time | Accept |
| RUSTSEC-2026-0386 | tokio 1.52.3 | unsound | — | **Gone 2026-12-07** — `cargo update -p tokio --precise 1.53.3`, the advisory's own named fix version; no longer in `cargo audit`'s output |
| RUSTSEC-2026-0486 | rustix 1.1.4 | unsound | — | **Gone 2026-12-07** — `cargo update -p rustix --precise 1.1.6`, the advisory's own named fix version; no longer in `cargo audit`'s output |
| RUSTSEC-2025-0057, 2024-0436, 2024-0370 (×3) | fxhash, paste, proc-macro-error | unmaintained | N/A (informational; policy-governed, not a specific defect) | Accept under §2 policy |
| RUSTSEC-2026-0543 | chrono 0.4.45 | unmaintained | — | **Gone 2026-12-07** — F258 migrated off `chrono` to `jiff`; `cargo tree -i chrono --target all` finds no package |
| RUSTSEC-2024-0411, -0412, -0413, -0414, -0415, -0416, -0418, -0419, -0420 (×9) | atk, atk-sys, gdk, gdk-sys, gdkwayland-sys, gdkx11-sys, gtk, gtk-sys, gtk3-macros | unmaintained | N/A | **Gone** — each advisory withdrawn upstream 2026-08-14; no longer in `cargo audit`'s output |
| (no RUSTSEC id) | pin-project-lite 0.2.17 | yanked | — | **Gone 2026-12-07** — `cargo update -p pin-project-lite --precise 0.2.19`, the unyanked release; no longer in `cargo audit`'s output |
| RUSTSEC-2026-0194 | quick-xml 0.39.4 | DoS (informational, suppressed) | No — build-time-only, non-adversarial input | Accept, suppressed |
| RUSTSEC-2026-0195 | quick-xml 0.39.4 | DoS (informational, suppressed) | No — same | Accept, suppressed |

`cargo audit` on the tree after this handoff's dependency work reports 5
live warnings (3 unmaintained, 2 unsound) plus the 2 suppressed `quick-xml`
advisories — matching the count in this document's header. `chrono`,
`tokio`, `rustix`, and `pin-project-lite` moved exactly as handoff 143 (F258)
named: one migration (`jiff`) and three precise version patches, nothing
else by hand; `.cargo/audit.toml` is unchanged.
