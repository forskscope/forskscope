# Handoff 159: F276, Deep Compare's unreadable files say why

**RFC:** 080. Read its *Amendment, 2026-12-28* (at the end) first. The owner accepted it on
2026-12-28.
**Added 2026-12-28.** **Scoped by:** the architect. **Finding:** F276.
**Release:** `0.207.0`.

**First, resync** local `main` to `origin/main` (back up, reset, then cherry-pick back anything
you hold).

**The idea in one line:** F259's label, already built and translated, reaches Deep Compare's
file rows. No new text, no core change, and no output change.

## Part 1: keep the reason, in Deep Compare's view

- **The one source.** In `crates/forskscope-ui/src/ui/view/deep_compare.rs`,
  `digest_task_status` turns `Ok(Err(_))` into `RecStatus::Unreadable` and drops the error. Keep
  its kind and side with F259's own functions:
  - `classify_error_kind(&err)`;
  - `classify_error_side(&err, left, right)`, with **the exact two paths passed to that
    pair's digest.**

  Both are in `crates/forskscope-ui-logic/src/explore/failed_row.rs`.
- **Where it lives:** in Deep Compare's view state, keyed by `rel_path`. Not in
  `RecStatus`: that enum is `Copy`, and comparison reports print its word. Not in `RecEntry`
  either.
  - It's written under **the same epoch and stamp guard** as `apply_epoch_result`. A stale
    run's reason must never land, just as its status never lands.
  - It's cleared whenever the list is replaced (a new run, or Compare again).
  - If this place can't hold that guard, say why in the reply before you build another.
- **Rows marked unreadable while the folders are listed** (`mark_unreadable` in
  `crates/forskscope-compare/src/dir/recursive.rs`, and
  `demote_entries_under_an_unreadable_root`) **keep *Unreadable*.** The amendment's point 4
  leaves them out.

## Part 2: the label

- `status_label` (same file) takes the reason, if there is one:
  - **kind and a known side:** `failed_row_catalog_id(kind, side)` through `tf`, with
    `{ $side }` filled from `side_catalog_id(side)` through `t`;
  - **side not known, or no reason:** today's word, through `status_key` as now.
- **It reaches** the status icon's `title` and `aria_label`, and the row's `aria_label`
  ("path, label"). The icon, its CSS class, `can_compare` and the copy rules don't change.
  Neither does the in-progress word.

## Part 3: tests, cheapest first

Unit tests only, in `deep_compare.rs`'s tests or `ui-logic`. Use no runtime beyond what
`digest_task_status`'s own tests already use.
1. **The reason kept:** every `IoErrorKind`, each with a left, a right and an unmatched path.
2. **The guard:** a stale epoch's reason never lands, and a replaced list holds no old
   reasons. Mirror `apply_epoch_result`'s tests.
3. **The label, through the real catalog,** in `Lang::En` and `Lang::Ja`:
   - one kind for each side, compared with the amendment's sentences (F259's table in
     RFC-080);
   - a side not known renders *Unreadable*, and its Japanese word.

   **Call `t`/`tf` themselves, never a copy of the catalog or a stand-in translator.**
4. **Show each test failing once,** and name the change that made it fail. Then restore.
5. **Compare test names** (`cargo test -- --list`) before and after. Nothing is removed.

**Expected files:** `deep_compare.rs`, and `ui-logic` only if a pure function belongs there.
If a change outside `forskscope-ui` and `forskscope-ui-logic` seems needed, **stop and
report.** No report, CLI, MCP or JSON output changes, so `json-schema` and the report tests
stay as they are.

## Part 4: real errors, observed

**The GUI rules apply in full:**
- an evidence plan first;
- an isolated XDG home and fixture folders; stop only your own PIDs;
- the four XDG folders (`~/.config`, `~/.cache`, `~/.local/share`, `~/.local/state`, names
  and times only) listed before and after;
- no keystrokes: this part tests no keyboard;
- assert, then abort; a repeat limit.

1. **Linux, local, no permission.**
   - Launch with the two fixture folders as CLI arguments; that opens Deep Compare. One
     side's file is `chmod 000`.
   - Read that row's name through AT-SPI. Expected:
     `<name>, Comparison failed: you don't have permission to read the left file`.
   - Then restore the permission and run Compare again: the row reads its verdict, and the
     reason is gone.
2. **Windows CI, in use: a new case, `f276inuse`.**
   - Build it from `f259inuse`'s lock helper, but launch with the two folders as CLI
     arguments, the launch round 6 took out of `f259inuse`. `f259inuse` itself stays on the
     Explorer, unchanged.
   - **Check first that the view is Deep Compare,** and fail fast if it isn't.
   - Then the row's name, exactly:
     `locked.txt, Comparison failed: another program has the left file locked`.
   - **`--break`:** don't start the lock helper. The row never shows the failed label, and
     the case fails for that reason.
   - Add the case to `m5-evidence-windows.yml`'s case list.
   - **Dispatch after I push,** normal and `--break`, on the `build_ref` my review names.
     Read each run's binary line first.

## Part 5: the documents

- **`docs/src/users/directory-compare.md`:** one sentence under Deep Compare's result table. A
  file whose contents couldn't be read says why in its tooltip and, for a screen reader, in
  its name. Link to the Explorer's list of reasons rather than repeating it. **The shared icon
  table stays as it is.**
- **`CHANGELOG.md`, `[Unreleased]`, *Changed*:** Deep Compare says why a file couldn't be read,
  as the Explorer does (F276).
- **i18n:** no message is added or changed, and `cargo xtask i18n` passes as it is.

## Non-change scope

- **Rows marked unreadable while listing,** and comparison reports: unchanged (points 4 and 5).
- **The Explorer:** unchanged.
- **F275:** not this handoff's.
- **Don't change F276's status.**

## Checks

- **The full CI gate list:** every `cargo xtask` step in `ci.yml`, xtask's own fmt, clippy and
  tests, Windows GNU clippy, and `TZ=UTC cargo test`.
- **Every log ends with its exit status.**

## Reply

`.git-exclude/review-request/245-f276-deep-compare-says-why.md`, evidence in `245-evidence/`.
- **`245`:** Parts 1–3, Part 4 item 1, and Part 5.
- **`245b`:** the two Windows runs, after I push.

**Commit on local `main`; I check it and push it.**

## Round 2 (2026-12-28, after reply 245 and review 410)

**The code is on `main`** (`bdc71780`, unchanged), and so are the Linux run and the documents.
Three tests and the Windows case remain. **Resync first.**

### 1. Three tests, one `test:` commit

1. **The label, against the amendment's sentences.** In `Lang::En` and `Lang::Ja`, at least one
   kind with the left side and one with the right, compare `status_label`'s result with **the
   literal sentence** from RFC-080's F259 table. For example: `Comparison failed: another
   program has the left file locked`, and its Japanese row.
   - Keep `every_kind_each_side_…` if you like, but it doesn't count: it builds its expected
     value with the same calls the code makes.
2. **The reason kept from the digest's error.** Move the `Ok(Err(err))` arm into a small pure
   function: digest outcome and the pair's two paths in, `Option<FailedRowReason>` out. Call it
   at the spawn site.
   - Test every `IoErrorKind` with the error's path equal to the left path, to the right path,
     and to neither.
   - Test that every non-error outcome gives `None`.
3. **A replaced list holds no old reasons.** Make the replacement one function that sets the
   list and clears the reasons together, and call it where `ent.set(initial)` is now. Test that
   a reason from before is gone after it.

**Show each test failing once,** and name the change that made it fail. **Compare test names**
before and after.

### 2. `f276inuse`, in the same reply

As Part 4 item 2 says: a new case, `f276inuse`, built from `f259inuse`'s lock helper and
launched with the two folders as CLI arguments.
- Check first that the view is Deep Compare.
- Then the exact row name: `locked.txt, Comparison failed: another program has the left file
  locked`.
- `--break`: no lock helper.
- Add it to `m5-evidence-windows.yml`'s case list.

**Don't dispatch before I push.** Then run it normal and `--break` on `build_ref=` the commit I
name in the review, and read each run's binary line first.

**Reply:** `.git-exclude/review-request/245b-f276-round-2.md`. The two runs go in `245c`.

**Round 2 accepted (review 411).** The tests are on `main`, and so is `f276inuse` (`ede590ba`).
**Dispatch it now,** normal and `--break`, on
`build_ref=ede590ba57c3f3f7f8f7a33d45fc3ecef35ecd89`. Read each run's binary line first.
**Reply:** `245c`.

**Complete 2026-12-29 (review 413).** `f276inuse` on `ede590ba`: `52414119116` read the in-use
label on the left, and `52414131702` (`--break`) read `Different` and failed at its one
assertion.
