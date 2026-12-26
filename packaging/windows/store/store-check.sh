#!/usr/bin/env bash
# Adapted from the omriss project's scripts/store-check.sh (Apache-2.0), at
# commit 0549785. `credentials`/`app` are kept as that project wrote them;
# `expiry-warning` and `templates` are new for RFC-105 §5/§4.
#
# What `release.yml`'s `store-check` job reads, kept here so it can be
# tested (test-store-scripts.sh runs it against a fake `msstore`, in every
# case it can meet). `credentials`/`signin`/`app` only READ: the two
# commands they run are `msstore reconfigure` (sign in; no network write)
# and `msstore apps get` (one GET to Partner Center). This file never
# publishes, submits, updates or deletes, and the tests fail if it ever
# does. `expiry-warning` and `templates` touch no CLI and no secret at all.
#
#   store-check.sh credentials      the five values are present, or the
#                                    failure names what is missing
#   store-check.sh signin           sign in with the five values; a non-zero
#                                    exit from `msstore reconfigure` fails
#   store-check.sh app              the Store answers for the app, and no
#                                    submission is pending
#   store-check.sh expiry-warning   a notice, not a failure, from 60 days
#                                    before the credential's recorded expiry
#   store-check.sh templates        every release-notes.txt template under
#                                    packaging/windows/store-listing/ holds
#                                    both {version} and {url}
#
# Environment: AZURE_AD_TENANT_ID SELLER_ID AZURE_AD_APPLICATION_CLIENT_ID
# AZURE_AD_APPLICATION_SECRET (credentials, signin); STORE_PRODUCT_ID (app).
# Tests only: MSSTORE (the CLI to run, default `msstore`), PYTHON (default
# python3, else python), NOW_DATE (expiry-warning's "today", default `date
# -u +%Y-%m-%d`), EXPIRY_FILE (default
# packaging/windows/store-credential-expiry.txt), TEMPLATE_GLOB (default
# packaging/windows/store-listing/*/release-notes.txt).
#
# What `msstore apps get <productId>` does (microsoft/msstore-cli, read,
# not run by anyone here before the first tag): it prints the application
# as JSON on stdout and exits 0; on a refused sign-in, a wrong ID or any
# other error it prints nothing on stdout and exits -1. The JSON has a
# `PendingApplicationSubmission` (null or absent when there is none). The
# key is read without regard to its case, because the CLI's naming policy
# was not read to the end.
set -uo pipefail

die() { echo "::error::store-check: $*" >&2; exit 1; }

credentials() {
  local missing=() name
  for name in AZURE_AD_TENANT_ID SELLER_ID AZURE_AD_APPLICATION_CLIENT_ID \
              AZURE_AD_APPLICATION_SECRET STORE_PRODUCT_ID; do
    [ -n "${!name:-}" ] || missing+=("$name")
  done
  if [ ${#missing[@]} -ne 0 ]; then
    die "not set on the 'microsoft-store' environment: ${missing[*]}. Set them, or set STORE_PUBLISH to something other than 'true' to leave the Store out of this release"
  fi
  echo "All five Store credentials are present."
}

signin() {
  local msstore=${MSSTORE:-msstore} err rc
  err=$(mktemp) || die "no temporary file"
  trap 'rm -f "$err"' EXIT
  "$msstore" reconfigure \
    --tenantId "${AZURE_AD_TENANT_ID:-}" --sellerId "${SELLER_ID:-}" \
    --clientId "${AZURE_AD_APPLICATION_CLIENT_ID:-}" --clientSecret "${AZURE_AD_APPLICATION_SECRET:-}" \
    > "$err" 2>&1
  rc=$?
  if [ $rc -ne 0 ]; then
    echo "::group::what msstore said" >&2; sed 's/\r$//' "$err" >&2; echo "::endgroup::" >&2
    die "msstore reconfigure was refused ($rc): the Store did not accept these credentials"
  fi
  echo "Signed in."
}

# Reads the application's JSON on stdin. Exit 0: it answers, with our own
# id, nothing pending. 3: not an application. 4: a submission is pending.
# 5: it answered, but a different application's id (review 402 finding 5,
# RFC-105 §2 step 3: "fail unless the answer is an object with an id
# equal to STORE_PRODUCT_ID").
read_app() {
  "$py" -I -c '
import json, os, re, sys
text = sys.stdin.read()
# the answer starts at the first line that begins with { or [: a list is no application, and
# a line of words before it, even with a bracket in it, is no part of the answer
m = re.search(r"^[ \t]*([\[{])", text, re.M)
if not m:
    sys.exit(3)
i = m.start(1)
try:
    app, _ = json.JSONDecoder().raw_decode(text[i:])
except ValueError:
    sys.exit(3)
if not isinstance(app, dict):
    sys.exit(3)
keys = {str(k).lower(): v for k, v in app.items()}
if "id" not in keys:
    sys.exit(3)
if str(keys["id"]).lower() != os.environ.get("STORE_PRODUCT_ID", "").lower():
    sys.exit(5)
if keys.get("pendingapplicationsubmission") not in (None, "", {}, []):
    sys.exit(4)
'
}

app() {
  [ -n "${STORE_PRODUCT_ID:-}" ] || die "STORE_PRODUCT_ID is not set"
  py=${PYTHON:-$(command -v python3 || command -v python || true)}
  [ -n "$py" ] || die "there is no python to read the Store's answer with"
  local msstore=${MSSTORE:-msstore} out rc
  err=$(mktemp) || die "no temporary file"
  trap 'rm -f "$err"' EXIT
  out=$("$msstore" apps get "$STORE_PRODUCT_ID" 2>"$err")
  rc=$?
  if [ $rc -ne 0 ]; then
    echo "::group::what msstore said" >&2; sed 's/\r$//' "$err" >&2; echo "::endgroup::" >&2
    die "msstore apps get was refused ($rc): the Store does not answer for the app. The ID (STORE_PRODUCT_ID) is wrong, or this account may not read it"
  fi
  printf '%s\n' "$out" | read_app
  rc=$?
  case $rc in
    0) echo "The Store answers for the app, and no submission is pending." ;;
    4) die "a submission is already pending in Partner Center: publish would delete it, or fail after it. Finish or delete it there, then run this tag's run again" ;;
    5) die "msstore apps get answered a different application's id than STORE_PRODUCT_ID: not this app" ;;
    *) die "msstore apps get answered, but not with an application: nothing to read an ID or a pending submission from" ;;
  esac
}

# RFC-105 §5: a notice, never a failure here - cargo xtask store-key-expiry
# (ci.yml) is the hard gate, 30 days out. This is the earlier, softer
# heads-up the Store job itself gives a maintainer watching the run.
expiry_warning() {
  local file=${EXPIRY_FILE:-packaging/windows/store-credential-expiry.txt}
  [ -f "$file" ] || die "no credential-expiry file: $file"
  local expiry
  expiry=$(grep -E '^[0-9]{4}-[0-9]{2}-[0-9]{2}$' "$file") || die "$file has no line that is a bare YYYY-MM-DD date"
  [ "$(printf '%s\n' "$expiry" | wc -l)" -eq 1 ] || die "$file has more than one bare date line"
  local now=${NOW_DATE:-$(date -u +%Y-%m-%d)}
  local days
  days=$(( ( $(date -u -d "$expiry" +%s) - $(date -u -d "$now" +%s) ) / 86400 ))
  if [ "$days" -le 60 ]; then
    echo "::warning::the microsoft-store credential (AZURE_AD_APPLICATION_SECRET) expires $expiry, $days day(s) from now. Renew it in Partner Center and update $file before it does."
  else
    echo "The microsoft-store credential expires $expiry, $days day(s) from now - no warning yet."
  fi
}

# RFC-105 §4: every market the pipeline could set release notes for must
# already have a template that can take the tag's version and URL.
templates() {
  local glob=${TEMPLATE_GLOB:-packaging/windows/store-listing/*/release-notes.txt}
  local found=0 f bad=0
  for f in $glob; do
    [ -f "$f" ] || continue
    found=$((found + 1))
    if ! grep -qF '{version}' "$f"; then
      echo "::error::store-check: $f has no {version} placeholder" >&2
      bad=1
    fi
    if ! grep -qF '{url}' "$f"; then
      echo "::error::store-check: $f has no {url} placeholder" >&2
      bad=1
    fi
  done
  [ "$found" -gt 0 ] || die "no release-notes.txt template matched $glob"
  [ "$bad" -eq 0 ] || die "$found template(s) checked, at least one is missing a placeholder"
  echo "$found release-notes.txt template(s) each hold {version} and {url}."
}

case "${1:-}" in
  credentials) credentials ;;
  signin) signin ;;
  app) app ;;
  expiry-warning) expiry_warning ;;
  templates) templates ;;
  *) echo "usage: store-check.sh credentials|signin|app|expiry-warning|templates" >&2; exit 2 ;;
esac
