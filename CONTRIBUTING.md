# Contributing to ForskScope

Thank you for your interest in contributing. This guide explains how to set up
the project, what the constraints are, and where to start.

---

## Code of conduct

Be respectful, constructive, and patient. Substantive technical disagreements
are welcome; personal attacks are not.

---

## Setting up

**Prerequisites:** Rust ≥ 1.91 via [rustup](https://rustup.rs/).

```sh
git clone https://github.com/forskscope/forskscope
cd forskscope
cargo test -p forskscope-commands -p forskscope-compare -p forskscope-desktop -p forskscope-edit -p forskscope-report -p forskscope-ui-logic
```

Those five crates run without GTK. The UI crate (`forskscope-ui`) requires
GTK3/WebKitGTK on Linux — see
[Local development](docs/src/maintainers/local-dev.md) for the system
package list.

---

## Project layout

```
crates/
  forskscope-compare/     # Read-only comparison engine (load, diff, folder scan); no Dioxus dependency
  forskscope-report/      # Report/patch/checksum building, returns text and bytes, never writes a file
  forskscope-commands/    # forskscope's own compare/mcp subcommands (RFC-096 §2): depends only on compare + report
  forskscope-edit/        # The write path: merge sessions, edit ops, atomic save, batch copy
  forskscope-desktop/     # Settings/session persistence, external tools, Git, file watching
  forskscope-ui-logic/    # Pure view-model layer, built on the four crates above; no GTK dependency
  forskscope-ui/          # Dioxus desktop shell (requires GTK to build)
docs/src/                 # mdBook documentation
rfcs/                     # Design documents (RFC lifecycle: rfcs/done/000-…)
tests/fixtures/           # Diff acceptance test corpus
```

The critical constraint (RFC-093): **only `forskscope-ui` may depend on
Dioxus or GTK.** Every other crate stays testable without a display server.
Within that, each engine crate has its own narrower rule, enforced by
`cargo xtask crate-boundaries`: `forskscope-compare` and `forskscope-report`
never write a file or spawn a process; `forskscope-edit` is the only crate
besides the GUI itself that writes a user's file; `forskscope-desktop`
spawns a process freely, and `forskscope-commands` spawns exactly one
(`show_to_person`'s launch of this program's own executable) and nothing
else.

---

## Before you write code

For any non-trivial change, read the relevant RFC in `rfcs/done/`. The RFC
describes the design contract your change must satisfy. If no RFC covers the
area, open an issue to discuss scope before investing time.

File a bug or feature request in the issue tracker before opening a pull
request for anything beyond a one-line fix.

---

## Making a change

1. **Branch** from `main`.
2. **Write the test first** (or alongside the code). Tests live in
   `crates/<crate>/src/tests/` (unit) or `crates/<crate>/tests/`
   (integration), in whichever of the seven crates owns the module you're
   changing — `docs/src/maintainers/architecture.md` says which.
3. **Run the test suite:**
   ```sh
   cargo test -p forskscope-commands -p forskscope-compare -p forskscope-desktop -p forskscope-edit -p forskscope-report -p forskscope-ui-logic
   cargo clippy -p forskscope-commands -p forskscope-compare -p forskscope-desktop -p forskscope-edit -p forskscope-report -p forskscope-ui-logic -- -D warnings
   ```
   Both must pass with zero failures and zero warnings before opening a PR.
4. **Check file size.** Split files over 300 ELOC where it helps. Over 500
   ELOC it is strongly recommended (`local-dev.md`). It is a soft threshold:
   several existing files are above it, and they are split when they are
   touched (F13).
5. **Update docs** if the change affects user-visible behavior or the
   public API.
6. **Record what must survive.** A reason, a limit you discovered, or
   evidence that a check can actually fail belongs in a tracked document —
   an RFC, the register in `ROADMAP.md`, the maintainer documentation, or a
   comment at the line it explains. See
   [What gets recorded, and where](docs/src/maintainers/what-gets-recorded.md).

---

## Adding diff corpus fixtures

The acceptance corpus lives in `tests/fixtures/`. When you fix a diff edge
case or add a feature, add a fixture pair that exercises it:

1. Create matching `left_*.txt` and `right_*.txt` files in the appropriate
   subdirectory (`text/`, `newlines/`, `whitespace/`).
2. Add a test in `crates/forskscope-compare/tests/diff_corpus.rs` that loads
   the pair and asserts the expected diff behavior.
3. Update `tests/fixtures/README.md` with a description of the pair.

Fixture files should be minimal — the smallest input that demonstrates the
edge case.

---

## Adding a view-model module

If you need to expose new presentation logic, follow the shape of two real
modules added this way — `crates/forskscope-ui-logic/src/explore/sync_panes.rs`
and `crates/forskscope-ui-logic/src/explore/classify_pair.rs` — rather than
this list alone; if the two disagree with the steps below, trust the code
and open an issue about this file.

1. Create `crates/forskscope-ui-logic/src/<area>/<module>.rs`.
2. Add `pub mod <module>;` to `<area>.rs` (e.g. `explore.rs`) — **there is no
   `mod.rs` anywhere in this codebase**; the area's own `<area>.rs` file is
   where its submodules are declared.
3. Re-export from `crates/forskscope-ui-logic/src/lib.rs`'s crate root:
   `pub use <area>::<module>::{...};`.
4. Add a row for the module to **both**
   `docs/src/maintainers/architecture.md`'s `` `ui-logic` modules (N) `` table
   (and bump `N`) **and** `docs/src/maintainers/testing.md`'s
   `` `forskscope-ui-logic` test modules `` table. `cargo xtask ui-logic-docs`
   checks these two documents against the module files on disk — not
   `lib.rs`'s own doc comment, which is unchecked prose.
5. **Consume it directly** from `forskscope-ui` — no shim file exists
   anywhere in this codebase, and none should. `cargo xtask
   ui-logic-connectivity` requires every crate-root export to have a real
   consumer somewhere in `forskscope-ui/src`, so export a name only once
   something actually uses it, not speculatively ahead of a consumer.
6. Write at least one test per public function, inline in the module file
   (`#[cfg(test)] mod tests`), matching every other module in this crate.

---

## Translations

ForskScope's interface is in English and Japanese. Both are maintained by
the project. **User-facing English is American spelling** (color, not
colour; license, not licence) — `cargo xtask i18n` fails on a listed
British spelling. **A wrong or out-of-date translation confuses people
more than English does,** so a new language is added on these terms
(owner-accepted 2026-11-21; the groundwork is
[RFC 101](rfcs/done/101-translation-groundwork.md)):

- **A named native speaker commits to reviewing it,** for every release
  that changes the interface's text. Open an issue to offer.
- **The whole interface is translated** before the language is offered.
  It must pass the `i18n` audit, the layout checks and the reviewer's
  read-through in the running app.
- **Machine translation is welcome as a first draft,** never as the
  finished text. The reviewer reads every message in context.
- **The interface is translated; the user guide stays in English.**
- **If a language's reviewer steps down** and the language falls a release
  behind, it is removed from the language list, and its users see English
  until a reviewer returns.
- **Right-to-left languages** (Arabic, Hebrew, Persian, Urdu) also need a
  right-to-left interface. That gets its own RFC, started when such a
  language has a committed reviewer.

---

## Migrations

Code that reads data written by an older version (a settings format, a
file location) is added **together with its removal condition**: a date or
a release, recorded in the register (`ROADMAP.md`) and in a comment at the
code itself. It's removed in a named release, with a CHANGELOG line. The
user guide keeps a short manual-recovery note for anyone who upgrades past
it, so no one is left with defaults and no explanation.

## RFC governance

RFC numbers are never reused. Lifecycle changes (moving an RFC between
`proposed/`, `accepted/`, `done/` and `archive/`) are maintainer decisions, not contributor
decisions — flag in the PR or issue that an RFC should be closed/archived and
the maintainer will do it.

See [RFC 000](rfcs/done/000-rfc-lifecycle-policy.md) for the full lifecycle
policy.

---

## Commit messages

```
Short summary (≤ 72 chars, imperative mood)

Optional body explaining *why*, not just what. Reference RFC numbers
when the change implements or affects a design decision.

Refs: RFC-024, RFC-035
```

---

## Pull request etiquette

- One logical change per PR; split unrelated fixes.
- Link to the relevant issue or RFC.
- The tests and `clippy` must be green before requesting review. CI runs many
  more gates: the full list, step for step, is in
  `docs/src/maintainers/testing.md`. A PR is mergeable when CI is green.
- Reviewers may ask for tests, documentation, or scope reduction — this is
  normal and not a rejection.

---

## License

By contributing you agree that your contributions are licensed under the
project's [Apache-2.0 license](LICENSE).

**A new dependency's own license must pass `deny.toml`'s allow-list**
(`cargo deny check licenses`, F249) — it fails CI otherwise. Widening the
allow-list to accept a license that currently isn't on it is the owner's
decision, not something a PR adds on its own; open an issue or ask first.
