# Handoff 148: F262, sign the macOS app ad hoc

**RFC:** 078 (Non-goals: signing is deferred only "with accurate user guidance"; "Signing and
notarization stay the owner's decision").
**Added 2026-12-08.** **Decided by:** the owner, 2026-12-08: "OK. Yes. Approved." The macOS
release signs the whole app ad hoc, starting with `0.206.0`. **Finding:** F262 (`ROADMAP.md`).
**Release:** `0.206.0`.

## Why

As shipped, a copy downloaded with a web browser gets this from macOS: *"ForskScope" is
damaged and can't be opened. You should move it to the Trash.* (run `48021966070`, macOS
26.7.2, state B). It isn't damaged. `build-dmg.sh` signs nothing, so the bundle carries only
the linker's signature of its binary, and `codesign --verify --deep --strict` rejects it:
"code has no resources but signature indicates they must be present".

With the whole bundle signed ad hoc (state C), macOS shows Apple's ordinary warning instead:
*"ForskScope" Not Opened. Apple could not verify "ForskScope" is free of malware that may harm
your Mac or compromise your privacy.* That is true, and it doesn't tell the user to throw the
app away.

**Ad hoc signing is not Developer ID signing.** It needs no certificate, no account and no
secret. It doesn't verify who made the app or skip Gatekeeper, and nothing in our text may
suggest it does.

## What to do

1. **Sign in `packaging/macos/build-dmg.sh`,** after the bundle is complete (binary,
   `Info.plist`, `Resources/`) and before `create-dmg`.
   - Check what code the bundle holds. If it's the one binary, sign the bundle without
     `--deep`: `codesign --force --sign - ForskScope.app`. If there is nested code, sign it
     first, inside out. (`--deep` for signing is discouraged by Apple; state C used it only
     as a probe.)
   - **No hardened runtime and no entitlements.** WebKit needs JIT, and none of this is
     needed for an ad hoc signature.
2. **Fail the release if the signature is wrong,** in the same script, before the DMG exists:
   - `codesign --verify --deep --strict --verbose=2 ForskScope.app` must succeed;
   - the signed binary must run: `ForskScope.app/Contents/MacOS/forskscope --version`
     prints the tag's version. An invalid signature on Apple silicon is killed at exec, so
     this catches it.
   - Show the failure once: a scratch copy with one byte appended to a resource after
     signing must fail the verify step. Quote it.
3. **The text says what users will see,** in the same commit:
   - `installation.md`, `troubleshooting.md`, `known-limitations.md` and `docs/site/index.html`
     (corrected for `0.205.0` in review 305). From `0.206.0`, they quote the "Not Opened"
     message, then the `xattr` step. Keep one sentence for earlier versions, which say
     "damaged". Keep the troubleshooting heading findable for both messages.
   - **Don't promise *Open Anyway*.** Apple documents it in System Settings → Privacy &
     Security, but we haven't seen it. Mention it only as Apple's, without a promise, or
     leave it out. `xattr` is the step we've measured.
   - `release.yml`'s notes line (`:455`) quotes the new message and the `xattr` step. The
     right-click advice goes.
   - **Changelog:** one line under the unreleased section. Mac users no longer see "damaged".
4. **`f46_gatekeeper` (handoff 146, round 6):** the expected message is chosen by the tag.
   Below `0.206.0` it's "damaged"; from `0.206.0` it's "Not Opened". That way the rehearsal
   against `0.205.0` and the real run against `0.206.0` both test the truth.
5. **`claims-inventory.md`:** update the macOS first-launch row to the new message and its
   evidence (`f46_gatekeeper` against `0.206.0`).

## Evidence

- The script change, with the verify and `--version` steps. CI proves it at the tag: the
  release's macOS job fails before publishing if either step fails.
- **Before the tag, no new CI surface:** no scratch branch, and no new dispatchable workflow.
  If you want a pre-tag run of the macOS build, propose it in your reply and wait for my
  go-ahead.
- `bash -n` and `shellcheck` on `build-dmg.sh`, if available.
- Gates as usual, including `cargo xtask version-sync`. `mdbook build docs` passes, and every
  new or changed link resolves.

## Not in scope

- Developer ID signing and notarization. They cost US$99 a year and stay the owner's
  decision, unchanged.
- Windows signing.

**Reply:** `.git-exclude/review-request/237-f262-sign-the-macos-app-ad-hoc.md`.

## Round 2 (2026-12-08, after reply 237 and review 306)

**Not pushed yet** (`5021af19`). The signing script is right: sign, verify, run the signed
binary, and prove that verify catches a tampered copy. Three changes, and then a split.

1. **Run the script before the tag. You have my go-ahead for one new workflow,**
   `.github/workflows/macos-dmg.yml`:
   - triggers: `push` to `main` with `paths:` `packaging/macos/**` and the workflow file
     itself, plus `workflow_dispatch`;
   - `runs-on: macos-latest`, `permissions: contents: read`, no secrets, no upload;
   - it builds the release binary and runs `build-dmg.sh` exactly as `release.yml` does, so
     every change to the script is tested before a release;
   - run `shellcheck packaging/macos/build-dmg.sh` in `ci.yml`'s Linux job too, if it isn't
     already covered.
   Quote the first run's signing, verify, `--version` and tampered-copy lines.
2. **"The app isn't malware."** We can't prove that, so the guide can't say it. Say what the
   warning means instead, for example: "This means Apple hasn't checked the app. It doesn't
   mean a problem was found." Keep the checksum link.
3. **The text goes live when the release does.** The site publishes from `main`, so the
   guide would lead with a message nobody can see until `0.206.0` exists. Today's users
   would read past it to the sentence about "earlier versions".
   - **Split the commit.** Commit A, pushed now: the script, `release.yml`, the changelog,
     the new workflow, `f46_gatekeeper` (handoff 146), and `claims-inventory.md`.
   - Commit B, held: `installation.md`, `troubleshooting.md`, `known-limitations.md` and the
     site. **I push it with the `0.206.0` tag** (it's in the register's `0.206.0` row).

**Reply:** `237b-f262-sign-the-macos-app-ad-hoc.md`.

## Accepted (2026-12-09, review 307)

**Commit A is on `main`** (`321caa9e`). I took the guide pages out of it before pushing: the
dev team's commit A still carried the whole first guide rewrite, including "The app isn't
malware", and commit B only patched it. **Commit B** (the guide, the wording fixed) is held
on local `main`, and the architect pushes it with the `0.206.0` tag.

**Proven on a real Mac before any tag** (run `48086031352`, the new `macos-dmg.yml`):
- "valid on disk", "satisfies its Designated Requirement";
- the signed binary ran (`--version`);
- the tampered copy was rejected: "a sealed resource is missing or invalid";
- the DMG was created.

What's left is evidence at the tag: `f46_gatekeeper` against `0.206.0` shows "Not Opened"
(handoff 146).
