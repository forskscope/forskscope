# Handoff 145: F256 and F259, the automatic results are heard, and a failure says why

**RFC:** 080. Read its *Amendment, 2026-12-07* (at the end) first: it holds the rule and every
message. It was accepted by the owner on 2026-12-07.
**Added 2026-12-07.** **Scoped by:** the architect. **Findings:** F256, F259.
**Release:** `0.206.0`, "every Explorer row is heard".

**Order:**
- **Parts 1 and 2 can start now.** They're core and `ui-logic` only.
- **Part 3 waits until handoff 141's stage 2 is pushed,** because a failed row's reason
  reaches a screen reader through the row name F257 builds.

## Part 1: core keeps the I/O error's kind (F259)

- **`CoreError::Io` gains `kind`,** a small enum of ours, not `std::io::ErrorKind`.
- **`CoreError::io(path, operation, &err)` is the one place** that maps a `std::io::Error` to
  it. Map every case, and put the full mapping in a table in the reply. I review it.

  | Our kind | From |
  |---|---|
  | `PermissionDenied` | `ErrorKind::PermissionDenied` |
  | `NotFound` | `ErrorKind::NotFound` |
  | `InUse` | on Windows, raw OS error 32 (`ERROR_SHARING_VIOLATION`) and 33 (`ERROR_LOCK_VIOLATION`) |
  | `LocationUnavailable` | `TimedOut`, the network kinds, `StaleNetworkFileHandle`, and on Unix `EIO`. Justify each one you include |
  | `Other` | everything else |

- **The six places that construct `CoreError::Io { .. }` directly** (`git grep`): give each the
  kind it really is, usually `Other`, and say why.
- **"The file changed while being read" counts as `Gone`** only if the digest code already
  detects it. If it doesn't, don't add detection: say so in the reply.
- **Nothing serializes `CoreError`** (checked: no `Serialize`). **Confirm** that no CLI, MCP
  or report output changes. If one would, stop and report it.

## Part 2: the rules, as pure functions in `ui-logic`

1. **`EqualityEvidence::Error`** gains the kind and **the side**: left, right, or not known.
   The side is found by comparing the error's path with the pair's two paths. `message`
   stays, for diagnostics only.
2. **The failed-row label:** one function from (kind, side, language) to the amendment's
   label. It's a whole sentence from the catalog, with `$side` named. **Side not known:** say
   what you propose. There's no accepted text for it, so the label must not guess.
3. **The batch announcement,** amendment points 1–7:
   - a batch is one triggering action under one epoch;
   - it settles when every comparison it started has a result;
   - it is announced only if at least one comparison actually ran;
   - it is never announced if its epoch is no longer current;
   - it counts files only;
   - zero counts are left out;
   - the parts are plural-aware and joined by the translated separator (RFC-101's catalog).
4. **Unit tests for every point, in both languages.** Each rule gets one test that fails when
   that rule is removed. Quote the failures.

## Part 3: the Explorer (after handoff 141's stage 2)

- **Wire the batch** to the automatic digest pass (`explorer.rs`, the `use_effect` that walks
  the visible rows). Use the existing `tier1_announcement` and `announce_tier_result`, cleared
  and then set. No new region.
- **A failed file row's status label** is part 2's label: the tooltip, the status image's
  name, and the row's name from F257.
- **Folder rows with an error keep "Comparison failed"** for now. The amendment's text names
  a file, and folder wording isn't accepted. Report how a folder row can fail today (which
  tier, which error).
- **Real errors, observed** (no mocks in this part):
  - **Linux:** a file pair with one side `chmod 000`, giving no permission; and one side
    deleted while its comparison runs, giving gone. Use a fixture large enough that the
    deletion lands mid-read, and say how you made sure it did.
  - **Windows CI:** one side opened without sharing by a helper process, giving in use.
    **Ask me before the run.**
  - For each: the row's tooltip, and its AT-SPI or UIA name.
- **The announcement on Windows CI through UI Automation:**
  - **3 of 3:** one batch (open a pair whose files need comparing), and exactly one
    announcement with the right counts;
  - **a cancelled batch** (navigate away mid-batch): no announcement;
  - **a batch with nothing to read** (left-only and right-only files): no announcement.

  Use the shape handoff 137 used.

**The GUI rules apply in full:**
- an evidence plan first;
- isolated XDG and fixture folders;
- keys only where the keyboard is tested, with a focus check before each key;
- assert, then abort; a repeat limit;
- afterwards, list the home config folders (names and times only).

## Part 4: the documents

- **`docs/src/users/known-limitations.md`:** the Explorer sentence ("A file's result that the
  Explorer finds by itself … isn't announced"). Narrow it to what's true: announced as one
  summary, and on Linux not spoken (the existing paragraph).
- **`docs/src/users/explorer.md`** (and `accessibility.md`, if it lists announcements): what a
  failed row says, the five kinds in one short list, and the summary announcement. Write for
  users, in American spelling.
- **`CHANGELOG.md`, `[0.205.1] — Unreleased`:**
  - *Added:* the summary announcement;
  - *Changed:* a failed comparison says why;
  - cite F256 and F259.
- **The i18n snapshot** of every rendered message: only the new messages are added. No
  existing message changes.

## Non-change scope

- **Deep Compare's *unreadable* count is not in scope.** It's F259's remainder, registered.
- **No "try again" wording,** and no new control.
- **No change to tier 1 or tier 2's own announcements.**
- **Don't flip F256's or F259's status.**

## Checks

- **Handoff 139's full gate list,** with `i18n` and `keyboard-docs`.
- **`cargo xtask layout-check`,** since the labels are longer: the tooltip, and the
  Japanese at 200 % text size.
- **Compare test names with `-- --list`,** before and after.
- **Every log ends with its exit status.**

## Reply

`.git-exclude/review-request/234-f256-f259.md`, evidence in `234-evidence/`. Parts 1–2 may come
as a first reply (`234`), and part 3 as `234b`.
**Commit on local `main`; I check it and push it.**

## Round 2 (2026-12-22, after reply 234 and review 378)

**Parts 1 and 2 are right in substance.** The mapping table matches the standard library. The
platform guards are correct: OS codes 32 and 33 count only under `cfg!(windows)`, and 5 only
under `cfg!(unix)`. Reporting nine direct constructions instead of forcing six was right. Each
rule's test fails when the rule is removed. Two decisions, then I push.

1. **Side not known: the label stays "Comparison failed",** the existing text, whatever the kind.
   - The proposal to fill `{ $side }` with "a" gives "the a file". Any filler would be a guess,
     and the handoff said the label must not guess.
   - Folder rows already keep "Comparison failed", so this adds no new text.
   - The function from (kind, side) returns that existing id when the side is `NotKnown`.
   - A test: `NotKnown` with each of the five kinds gives "Comparison failed", in both
     languages.
2. **`{ $side }` gets its own two catalog ids,** with no case change in code.
   - The amendment says the column header uses "the same words", not the same ids. Changing a
     translated string's case in Rust is fragile: it breaks for a language that capitalizes
     nouns, and it's invisible to translators.
   - Add `failed-row-side-left` and `failed-row-side-right`: `left`/`right` and `左`/`右`. Remove
     every `to_lowercase()` on catalog text.
   - The label test builds `{ $side }` from those ids.

Amend both into your F256/F259 commit, and keep its subject. Gates as before, plus xtask's
**clippy** (`-D warnings`) and `TZ=UTC cargo test` (CI's zone). The i18n snapshot and the
documents still come with Part 3.

**Part 3 still waits for handoff 141's stage 2.** I'm reviewing report 230 (F257) now.

**Reply:** `.git-exclude/review-request/234a-f256-f259-round-2.md`.
