# Handoff 162: the Store pre-flight says why it was refused

**RFC:** 105. **Added 2026-12-30.** **Scoped by:** the architect. **Release:** `0.208.0`.

**First, resync** local `main` to `origin/main` (back up, reset, then cherry-pick back anything
you hold).

## Why

`0.207.0`'s Store pre-flight was refused three times, and each log said only `Failed to auth`.
msstore-cli v0.4.5's "Testing configuration" only asks Entra for a client-credentials token
(scope `https://api.store.microsoft.com/.default`; `CLIConfigurator.cs`, `StoreAPI.InitAsync`)
and logs Entra's error at information level, which we don't see. The cause, the tenant ID
holding the client ID (`AADSTS90002`), was found only by asking Entra directly, outside CI.

## The change: `store-check.sh signin`

When `msstore reconfigure` fails, before `die`:
- Ask Entra for the same token: `POST https://login.microsoftonline.com/<tenant>/oauth2/v2.0/token`,
  `grant_type=client_credentials`, the client ID and secret, and that scope.
- **Print only** whether a token was issued, or Entra's `error`, `error_codes` and the first line
  of `error_description`. **Never** the token, the secret, or the response body.
- **The secret never appears in argv:** give curl the form on stdin (`--data-binary @-`, built
  with Python's `urllib.parse.urlencode` from the environment).
- Map the common codes to one plain line each: `90002` tenant not found; `700016` client ID not
  in that tenant; `7000215` wrong secret (the Secret ID instead of its Value); `7000222` secret
  expired; `500011` the Store API isn't in this tenant (not linked to Partner Center). Any other
  code: print it as is.
- If Entra issues a token but msstore still refused, say so: the cause is then on msstore's
  side, not the three values.
- The job still fails, exactly as before. Only what it prints changes.

## Tests (`test-store-scripts.sh`, plain and `--crlf`)

A fake `curl` answers:
- a token;
- each of the five codes;
- an unknown code;
- a non-JSON body.

Assert what's printed in each case. Assert that **neither the fake secret nor the fake token
ever appears** in the output, and that the secret never reaches curl's argv: the fake records
its argv. Give a positive control: print the body, and the no-leak test must fail.

## The record

- `release.md`: the pre-flight failure prints Entra's code; add the code table.
- The threat model's §6: this is one more request carrying the secret, made only on a failed
  sign-in, to the same Entra endpoint msstore uses; nothing new is printed but the error code.

**Evidence:** the gates, `test-store-scripts.sh` both ways, `shellcheck` and `actionlint`
(CI). No new CI surface: the first real failure, if one ever happens, is the live check.

**Reply:** `.git-exclude/review-request/248-preflight-says-why.md`.

## Round 2 (2026-12-30, after reply 248 and review 428)

**Held, not pushed.** `STORE_CHECK_LEAK_FOR_TEST` makes the shipped `store-check.sh` print the
request, which holds the client secret, and the response, which holds a token. This is the
script that runs with the real credentials, so no switch in it may print either one.
- Remove the variable, its branch, and its line in the header.
- Keep the positive control in `test-store-scripts.sh`: run a **patched copy** of
  `store-check.sh` in the test's temp folder, with one added line that prints both. Assert that
  the fake secret and the fake token appear there, so the no-leak assertions are real.
- Everything else in reply 248 is accepted as written (review 428).

Resync first, because 161 is pushed. Then one `fix:` commit on top of `e6a86871`.
**Reply:** `.git-exclude/review-request/248b-preflight-says-why-round-2.md`.

**Round 2 accepted and pushed (review 429). Handoff 162 is complete.**
