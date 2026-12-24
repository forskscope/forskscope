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

## Round 3 (2026-12-23, after reply 234b and review 387)

`3504650e` is **not pushed yet.** The row labels, the docs and the Linux observations are right
(permission and gone, both with tooltip = name; the gone race was made reliable honestly). The
folder-row report is clear: no folder row reaches `Error` today. One change to the batch, then
the Windows runs.

### 1. A later pass under the same epoch joins the open round

Today each run of the effect that starts anything opens a new generation, and the round still
in flight is dropped. Example: open a large pair, then expand a folder before the first batch
settles. The first batch is never announced, and the user hears only the folder's counts, for
example "1 different" while 40 differences sit above it. That's misleading.

**Rule:**
- While a round is open (started > settled) **and its epoch is still current,** a new
  comparison joins it, and the one announcement covers every comparison since it opened.
- **A new epoch** (navigation, new roots) opens a new round, even if an old one never settled:
  the round records its epoch stamp, and `begin` compares stamps. Without that, a dead round
  would swallow every later one.
- `this_rounds_batch` goes. The round is identified by state, not by the effect run.

**Also:** every task that ends with evidence settles. A result that `batch_part_for` doesn't
count still increments `settled`, without a part, so an uncounted result can never leave a
round open forever. Cancellation stays as it is (only a root change cancels, and that round
is dead anyway).

**Unit tests:**
- a second pass mid-round joins, and one announcement carries the total;
- a new epoch opens a fresh round despite a dead open one;
- an uncounted result still settles.

Falsify each and quote the failures.

### 2. Linux: read the announcement before Windows

AT-SPI can read the live region's text even though Orca doesn't speak it. Read the
`role="status"` region after:
- one pass: the counts are right;
- a pass with a folder expanded mid-batch (a backlog fixture, as for "gone"): one text with
  the total.

That's cheap, and it catches a wrong count before a cloud run.

### 3. Windows: both runs approved, after I push

- **The batch probe:** the scratch-branch workflow is approved, the same pattern as handoffs
  137 and 138.
  - The scratch branch carries only the workflow and the driver, on top of the commit I
    pushed. **No unpushed product code goes to a public branch.**
  - Delete the branch afterwards, and keep both files in `.git-exclude/gui/drivers/windows/`.
- **Change the "cancelled" scene:** navigate mid-batch to a small pair that *does* need
  comparing (one different file).
  - Expect exactly one announcement, "1 different", and never the old batch's counts.
  - Navigating to empty folders can't tell "the old batch was dropped" from "nothing to read".
- **Add a fourth scene, "joined":** expand a folder mid-batch, and expect exactly one
  announcement with the total.
- **The "in use" case:** approved as a new `windows_harness.py` case (`f259inuse`, say) in its
  own `test:` commit.
  - The helper holds the file open with no sharing, and `--break` doesn't take the lock.
  - It records the row's UIA name and its tooltip.
  - I push it with the product, and you dispatch normal and `--break` on that `build_ref`.

**Order:** the fix and the Linux reads, then reply. I push the product and the case. Then you
run the probe (3 of 3 per scene) and the "in use" case, and reply with the results. After
that, `known-limitations.md`'s "on Windows, not yet measured" changes to what was measured.

**Reply:** `.git-exclude/review-request/234c-f256-f259-round-3.md`.

## Round 4 (2026-12-23, after reply 234c and review 388)

**The join fix (`2e754ef7`) is accepted.** The round is keyed by the real `EpochStamp`, an
uncounted result still settles, three falsifications are quoted, and the Linux live-region text
was read: "1 different, 2 identical", then one combined "1 different, 1200 identical". Nothing
is pushed yet, because of two things.

### 1. Your side finding: a folder toggle clears every comparison

`on_toggle` (`tree.rs`, both panes) calls `digest_map.write().clear()` on the **whole** map. It's
been there since June. Read literally, expanding one folder discards every file's result. The
effect then re-spawns a digest for every visible file, and under round 3's join rule those
re-spawns **join the open round**. Scene 2 should then have counted well over 1200 identical,
yet it said exactly 1200. Something in that reading is wrong, and the announcement's counts
depend on which part.

**Find out (no fix yet):**
- **Count the digest tasks spawned:** a debug-only counter, or a log line at
  `begin_batch_task`. Do it for opening the pair, then for one folder toggle with nothing in
  flight, then for one toggle mid-batch (scene 2's fixture).
- **Report:**
  - whether a toggle re-reads every visible file;
  - whether the mid-batch toggle's re-spawns joined the round;
  - why scene 2 still said 1200.
- **Say why the clear exists,** if you can tell from the code or history (`git log -S`).
  Possibly it refreshes something a rescan changes.

Then **propose** the fix: clear only what the toggle made stale (likely nothing for an expand,
and the collapsed subtree for a collapse), or keep it and dedupe the round. **I decide.** If the
announcement can over-count, F256 doesn't ship until it can't.

### 2. `f259inuse --break` passes under `--break`

The `--break` branch asserts the label is **absent** and prints "OK (--break)". That's the
inversion again: no branch may pass only under `--break`.
- `--break` changes the input only: skip the lock.
- The assertion stays the one the normal run makes: the row's name is the "in use" sentence.
- So `--break` fails at that assertion. Remove the break-only success path and its early exit
  from the poll loop; the poll just times out.

Amend `992a54ff`/`704ad984` into one `test:` commit.

**Reply:** `.git-exclude/review-request/234d-f256-f259-round-4.md`. Windows waits for this.

## Round 5 (2026-12-23, after reply 234d and review 389)

**Pushed:** Part 3, the join fix, and `f259inuse`.
- The `--break` branch now changes the input only.
- The full gate list was run on the result.

The batch announcement is on `main` but **not yet proven on Windows**, and F274 (below) must be
fixed before it is.

### 1. Remove the clear: F274

Your measurement and reasoning are right. One more consequence, which I found: the tier-2 **file
Verify** result is stored in `digest_map` (`start_tier2_file_verify` → `apply_epoch_result`), so
today any folder toggle throws away a result the user asked for. A file over the 64 MiB cap
goes back to "size matches". That's F274, registered. **Decision: remove both `clear()`
calls,** with no replacement.

**Before you remove them, check** that nothing stored in `digest_map` depends on expand state:
- the directory rows' `Final` states;
- `RightOnly`;
- the tier-2 directory verify (does it write `digest_map` or `tier1_map`?).

Say what you find for each.

**Proof:**
- **A test that fails when the clear is put back,** at the cheapest level that can see it
  (a headless `VirtualDom` test of the toggle handler, if that works). Say which level and why.
- **Live, Linux:**
  - Verify a file over the cap, expand another folder, and the row still says verified
    (AT-SPI name). On `main` before the fix it reverts: show that too, as the before.
  - A debug counter (reverted before commit): a toggle with nothing in flight starts only the
    newly revealed files. A toggle mid-batch gives one round and one announcement with the
    true total.
- The full gate list.

### 2. Windows

- **`f259inuse`: dispatch now,** normal and `--break`, on `build_ref` = the full SHA of
  `origin/main` after this push. Row labels don't depend on F274.
- **The batch probe:** after the F274 fix is pushed, on that commit, as approved in round 3.

**Reply:** `.git-exclude/review-request/234e-f256-f259-round-5.md`, with the `f259inuse` runs.

## Round 6 (2026-12-23, after reply 234e and review 390)

**Pushed:** the F274 fix, unchanged, and F274 is marked fixed.
- The four `digest_map` neighbors were checked.
- The headless test fails when either clear is put back.
- **Live:** a Verify result survives a toggle (it reverted before the fix); an idle toggle
  starts +1, not +2.

### 1. `f259inuse` tested Deep Compare, not the Explorer

"locked.txt, Unreadable" is **Deep Compare's** row name. The case launches the app with two
folder arguments, and a two-folder launch opens Deep Compare (`StartupAction::CompareFolders`,
`state/compare.rs`). Its row reads "path, status", and an I/O error is
`RecStatus::Unreadable` there. That's F259's registered remainder, out of scope here. The
product is fine. The case is aimed at the wrong view, and it does show the lock produces an
error.

- **Fix the case:** launch with no folder arguments, and point the Explorer's panes at the
  fixture the way `f257` does (seeded settings, or the pane menu).
- **Assert the view first:** fail fast if the row isn't an Explorer row, for example if the
  `aid` doesn't start with `tree-row-`.
- `--break` stays as it is: no lock, the same assertion.

### 2. Why the toggle's task fired only after the backlog settled

At 1,200 and at 6,000 pairs, the expanded folder's file started only after the whole backlog
had settled. That's why the live join never happened. Find out whether **the folder's rows
appear late too**:
- the time from the expand click to the subfolder's first row in AT-SPI;
- the time to the batch settling.

If expanding a folder waits for the batch, that's a responsiveness finding, so report it with
numbers. If the rows appear at once and only the digest waits, say what it waits on (the
semaphore order, the effect's re-run).

Either way, **the Windows "joined" scene must be deterministic.**
- Make the expanded file's digest start while the round is open. If you can't, change the
  scene's expectation to the outcome the code guarantees, and say why.
- Don't accept "one or two announcements" as a pass.

### 3. Dispatch, on `build_ref=0de9553f6ebbd0f11624947f638b6c108fe90254`

- **`f259inuse`:** normal and `--break`, after the fix in 1. Commit it as `test:`; I push it
  first, so dispatch after my push.
- **The batch probe:** the four scenes, 3 of 3 each, after 2 is settled.

**Reply:** `.git-exclude/review-request/234f-f256-f259-round-6.md`.

## Round 7 (2026-12-23, after reply 234f and review 391)

**First, thank you for the CI catch.** `main` was red from `c9fe5d54` on, because my gate list
lacked `ui-logic-docs`. It's fixed in `291ca287` (`explore::row_name` is now in both tables, and
the count is 31). **Yes, add every `cargo xtask` step that `ci.yml` runs to your gate list,** and
check it with `grep -n "cargo xtask" .github/workflows/ci.yml` rather than from memory.
`metainfo-release` needs a tag, so it runs at the release only. I've changed mine the same way.

**Pushed:** `f259inuse` aimed at the Explorer (`2ec85fdc`).
- Dispatch normal and `--break` on `build_ref=2ec85fdc4c86fe10a8f58afecb54f0da55083596`.
- Quote each run's `BINARY-IDENTITY:` line.

### 1. The late digest: F275, registered, not this handoff's to fix

The numbers are clear: the rows take 1.6 s and 5.4 s to appear, and the digest starts after
5.7 s and 89 s, with the slots free. It's registered as **F275**, open and unscheduled. Don't
work on it in this handoff.

### 2. The "joined" scene becomes "sequential"

Your new expectation is deterministic, because the scene waits for the first announcement
before it toggles. So it tests two batches in a row, not a join. **Rename it `sequential`.**
- Expect exactly two announcements, in order: the backlog's total, then "1 different".
- The join itself is covered by the unit tests. Live it's unreachable at these sizes because
  of F275. Say so in the scene's docstring.

### 3. The probe's event read: use the shape that already worked

`explorer-announce-probe.py` (handoffs 137 and 138) read live-region changes on a real Windows
runner and was accepted. Don't investigate UIA from scratch.
- Diff the new probe's handler against that script's, and use its way of reading the text: a
  fresh lookup of the element, not `sender.CurrentName`, if that's what it did.
- **Each scene must count events,** because "exactly one" is the claim. A tree-walk alone can't
  count. Use it only as corroboration.
- `sequential`'s wait step reads the same way.
- Keep `fail-fast: false` and the `connect()` fix.

Then the four scenes, 3 of 3 each, on `build_ref` 2ec85fdc. The scratch branch carries only the
probe and its workflow; delete it afterwards.

**Reply:** `.git-exclude/review-request/234g-f256-f259-round-7.md`, with both Windows results.

## Round 8 (2026-12-23, after reply 234g and review 392)

**"In use" is proven on Windows.**
- Run 51312361604: the row reads "locked.txt, Comparison failed: another program has the left
  file locked".
- Its `--break` run, 51312375587, failed at the same assertion.

All three real errors now have evidence: permission and gone on Linux, in use on Windows.

**The probe:**
- The event read was fixed with a walk from `sender`.
- `time.sleep` under a listener became `PumpEvents`.
- The zero point was moved.
- `normal` and `nothing_to_read` pass 3 of 3.

`sequential` (1/3) and `cancelled` (0/3) can't be judged yet: the logs don't say *when* things
happened.

### 1. A timeline for every run

For each run, write one ordered, timestamped list (ms since the zero point). It should hold:
- every `LiveRegionChanged` event and its text;
- every action: start and end, and for navigation, the pane's path text read back after it;
- **an independent tree-walk of the live region every 250 ms,** logged only when the text
  changes.

The poll tells "the product never announced" apart from "it announced, but the event didn't
reach us".

### 2. `cancelled`: settle the product question on Linux first

My reading of run 1: the 48-pair fixture settles in about 2 s. Since the zero point moved, the
backlog's own legitimate announcement, made **before** navigation, lands in
`events_after_action`. So "48 different" is probably the scene's bookkeeping, not a stale batch
announcing. Runs 2 and 3 heard nothing after navigating, which is the opposite question: was
the new pair ever announced?
- **On Linux (AT-SPI, cheap):**
  - a backlog large enough to still be running when you navigate (the 1,200-pair fixture);
  - navigate both panes to a one-different pair;
  - read the region over time.
- **Expect:** never the backlog's counts, and exactly "1 different" once. If the old batch's
  counts appear after navigation, or the new pair is never announced, that's a product defect.
  Report it with the timeline, and don't fix it yet.
- **Then on Windows,** use a fixture that is provably still in flight at the moment you
  navigate. Check it from the timeline: no backlog announcement before the navigation starts.

### 3. `sequential`: why the backlog's announcement didn't arrive

From the timeline and the poll: was the text in the tree while the event was missing, or was
it never set? If the text was set and no event came, the probe misses events, and that's to be
fixed in the probe. If it was never set, that's the product: report it.

**Two things stay as they are:** a scene's pass needs the event count, and you can't re-run
until it's green. Fix the cause, then 3 of 3 per scene, all four scenes, on one `build_ref`.
If the product changes, I push it first.

**Reply:** `.git-exclude/review-request/234h-f256-f259-round-8.md`.

## Round 9 (2026-12-23, after reply 234h and review 393)

The timelines were what was missing, and they answer `cancelled`. Not the way the reply reads
them, though.

### 1. `cancelled`: no defect shown

The rule is "never announced if its epoch is no longer current". The epoch changes when a pane's
path actually changes, not when the navigation starts.
- **Runs 2 and 3:** "1200 different" at about 2,600 ms, before `navigate_left` started. That's a
  legitimate announcement.
- **Run 1:** "1200 different" at 10,890 ms. `navigate_left` ran from 9,077 to 16,515 ms, and you
  report the retry loop: early attempts didn't move the pane. So at 10,890 ms the left pane was
  very likely still on `cancel-left`, under the current epoch. That's legitimate too, unless the
  pane had already moved by then.

So the scene never navigated while the batch was still open. The 1,200 small pairs settle fast,
and during the settle the UI is starved (F275), which delays the click.

**Fix the scene, not the product:**
- **Few, slow digests instead of many fast ones:** about 32 pairs of identical 48 MiB files,
  under the 64 MiB automatic cap. Each digest reads 96 MiB. There are only 32 results, so the UI
  isn't starved, and the navigation lands while the reads are in flight.
- **Record the landing time:** each attempt's readback, with its timestamp. The landing time is
  the first readback that shows the destination.
- **Pass:** no announcement of the backlog's counts after the left pane landed, and exactly one
  "1 different" after both landed. Before navigation, there must be no backlog announcement at
  all (the timeline proves it's in flight). If there is one, the run is invalid, not a pass.
- If an old count does appear after landing, that's the product defect. Report it with the
  timeline.

### 2. Dropped `LiveRegionChanged` events: measure, as F242 did

You showed a run where the text sat in the tree, set once, and the event never arrived (in
`normal` too). The product can't do more than set the text. Whether UIA delivers it is the
platform's part, and handoff 137 measured exactly this kind of thing for F242. So:
- **A run passes when:**
  - the tree-walk shows the expected text;
  - there's never a wrong text;
  - there are **at most** one event per announcement (no duplicates), each with the right text.
- **Delivery is a separate number:** events received out of announcements made, per scene,
  over **5 runs per scene** (one dispatch with a larger matrix is fine).
- If delivery is below 100 %, `known-limitations.md`'s Windows line says the summary is set once
  but a screen reader may occasionally not receive it, with the measured rate. Don't guess
  Narrator's behavior.
- `nothing_to_read` and the new `cancelled` also check that no **wrong** event ever arrives.

### 3. The Linux path-edit field: check before calling it a regression

`is_editable_text: False` on the element you found may mean it's the wrong element (a label or
a wrapper), not the input. Report:
- its role, name, and its children;
- whether the real `<input>` appears as role `entry` anywhere under the path bar after
  "Edit path";
- **the last release where `f235`'s method worked.** Run that release's binary if that's
  practical.

If the input really doesn't expose `EditableText`, that's an accessibility finding: a screen
reader couldn't edit the path the usual way. Report it, and I'll register it.

**Reply:** `.git-exclude/review-request/234i-f256-f259-round-9.md`.

## Round 10 (2026-12-24, after reply 234i and review 394)

### 1. `cancelled`: accepted

Graded at the landing time, with invalid runs excluded rather than counted. Two valid runs
passed, and in no run, valid or not, did an old count appear after landing. Together with the
unit test for the stale-epoch rule, that's enough. F275's starvation is why a longer live window
isn't practical.

### 2. The 75 % is not ready to publish: check the timing first

The misses look tied to **when** the summary fires, not to the summary itself:
- `normal` delivered 2 of 5, and its summary fires a few seconds after launch;
- `cancelled`'s new-pair announcement, late in the run, delivered 5 of 5;
- the other live regions on that same page were measured 3 of 3 "while ForskScope is the active
  window".

WebView2 may still be building its accessibility tree, or the window may not yet be in the
foreground, when the listener attaches. Then the miss belongs to the probe's startup, not to
what a user with a screen reader already running experiences.

**Measure it:**
- **Tabulate every expected event,** from the JSONL you have: its time since launch, its time
  since the listener attached, whether ForskScope was the foreground window then (log
  `GetForegroundWindow` against the app's window), and whether it was delivered.
- **Add one scene, `late`:** launch with panes that have nothing to compare, attach the
  listener, wait until the window is foreground and the tree answers a query, then navigate both
  panes to the 1-different/1-identical pair. Expect exactly one event. 5 runs.

**Then the docs:**
- If `late` is 5 of 5 and the misses all came early: the summary is announced (measured n of n).
  Add the early-launch exception only if a real user could hit it, and say so plainly.
- If late events drop too: give the measured rate.

### 3. The known-limitations paragraph (`ebaa0280`, not pushed)

Rewrite it whatever the numbers show:
- **Remove the stale sentence.** "Each row's own status is still carried only as its status
  icon's name … not read aloud on its own" has been false since F257: the icon is hidden, and the
  row's name carries the status.
- **User words.** No "UI Automation event", "live region's own text" or "debug build". Say what
  a person hears, for example "occasionally isn't announced".
- **One measurement clause,** like the paragraph's others ("measured …, N runs out of M").
- **Keep it in this paragraph's order:** Windows facts with the other Windows facts. The final
  sentence about Linux stays true.

Quote the new paragraph in full in the reply.

### 4. The Linux path field: one more fact

It's the real input, and review 233 already knew WebKitGTK doesn't give it `EditableText`. Before
I register anything:
- **Its states:** is `EDITABLE` there? (Typing into a focused field reaches the page through the
  keyboard, whatever the interface says.)
- **The app's other text fields** (the Explorer's Filter, file search): do any of them expose
  `EditableText`? If none do, it's the engine, and only tools that edit programmatically are
  affected. If ours differs from the others, it's ours.

**Reply:** `.git-exclude/review-request/234j-f256-f259-round-10.md`.

## Round 11 (2026-12-24, after reply 234j and review 395)

The timing data was well done. Foreground was true in all 25 runs, which ruled out half of my
guess. The other half points at the product, not the probe.

### 1. The misses are early, and that's fixable

Screen readers commonly drop a live region's change when the region has only just entered the
accessibility tree.
- `late`: the region had existed for about 7 s, and 5 of 5 were delivered.
- `sequential`: the backlog's count, soon after the view appeared, dropped 3 of 5 times; the
  later count, about 3 s on, never dropped.
- `normal`: the summary fires within about a second of the Explorer appearing, and 2 of 5 were
  delivered.

`normal` is the most common thing a user does: open a pair. A 40 % announcement rate there isn't
acceptable to ship as just a documented number before we try the fix.

**Try one product change:** the summary isn't posted until the live region has existed for at
least **1.5 s.**
- Record when the region mounts (`use_hook` with an `Instant`).
- If a batch settles earlier, post its text when that time is reached.
- If a newer epoch has started by then, drop it (the existing rule).
- Make it a pure function in `ui-logic`: (mounted at, settled at, now) → post now, or wait
  until T. Unit-test it, and falsify it.

The Linux live-region read must still show the same texts.

**Measure on Windows** with the same probe, all five scenes, 5 runs each, on the pushed commit.
- **If `normal` and `sequential`'s early count reach 5 of 5:** the docs say the summary is
  announced (measured n of n), and `late` drops back to diagnostic only.
- **If they don't:** try **3 s** once, then stop, and publish the measured rate with the plain
  wording below.

### 2. The paragraph (`2dd6bfd0`, not pushed)

It's much better: plain words, and the stale sentence is gone. If a rate is still needed after
the fix, shorten the scene list to "measured over 20 comparisons on Windows, 14 announced". The
three-scene description is detail a user doesn't need. Squash `d02349be` and `2dd6bfd0` into one
`docs:` commit with the final numbers. Don't push the 70 % before the fix is measured.

### 3. The Linux path field: not registered

The `EDITABLE` state is present, keyboard typing works (your `wtype` check), and every text
field in the app lacks `EditableText` the same way. It's the engine, and it affects only tools
that edit programmatically, not people. There's no user-facing limitation to state. It matters
to our own test drivers: on Linux, path edits need a keystroke, under the keyboard rule.

**Reply:** `.git-exclude/review-request/234k-f256-f259-round-11.md`.

## Round 12 (2026-12-24, after the dev team's round 11 message and review 396)

**Pushed:** the 1.5 s deferral, as `b7b54e91dec7535b13ca19e17022c3fae6503aff` (from `9d26f3e8`,
unchanged).
- `announce_timing` is pure and tested, with a real falsification.
- After the wait, the epoch is checked again.
- **Linux:** the same texts, once each.

The two docs commits stay held until the numbers are in.

**The scratch branch:**
- Rebuild `scratch/f256-round11-timing-fix` on `b7b54e91`, the pushed commit. Today it sits on
  your local `main`, which held unpushed product code. Put only the probe and its workflow on
  top.
- The push was blocked by the session's automatic permission check, not by a rule of this
  project. The owner is asked to allow it.
- **Don't push it another way.** Wait for the owner's go-ahead in your session.

Then all five scenes, 5 runs each, with `build_ref` = `b7b54e91…`, graded as in round 11.

**Reply:** `.git-exclude/review-request/234k-f256-f259-round-11.md`.

**Owner's go-ahead (2026-12-24):** the owner allows the push of `scratch/f256-round11-timing-fix`,
rebuilt on `b7b54e91` with only the probe and its workflow on top. It covers this one branch and
its runs. Delete it afterwards, as before. If the session's permission check still blocks the
push, stop and say so in the reply. Don't try another route.

## Closed (2026-12-24, review 397)

Windows run 51492586084 on `b7b54e91`:
- `normal` 5/5, and `sequential` 10/10, early count included;
- `cancelled` 4/5, the miss unexplained by timing;
- `late` 5/5, diagnostic only.

The 1.5 s deferral fixed the early drops, so no 3 s fallback is needed. The documented rate is
19 of 20.

F256 and F259 are fixed on `main`. Deep Compare's matching gap is registered as F276. The docs
paragraph is pushed, with its measurement clause shortened (`docs:` commit). Next: handoff 155
(RFC-095, the desktop entry).
