#!/usr/bin/env bash
# Adapted from the omriss project's scripts/test-store-release-notes.sh
# (Apache-2.0), at commit 0549785: the harness pattern (a fake `msstore`
# backed by a small JSON state file, and a fake `curl`) is theirs. The
# cases here cover install-msstore.sh and store-check.sh too, and
# store-submit.sh's own new behaviour (RFC-105 Goal 3: a pending
# submission at the very start). The one real call of the real `curl`,
# to an address that cannot answer, is a separate step in
# store-package.yml's "Rehearse the Store scripts" job, not in this file.
#
#   test-store-scripts.sh          every case below
#   test-store-scripts.sh --crlf   the same, with every fake's answer
#                                   CRLF-terminated
#
# `store-package.yml`'s "Rehearse the Store scripts" job runs this, with
# no secret and no environment, on Windows, on every tag and dispatch.
#
# `bash -n X && ok Y || fail Z` is safe throughout (ok/fail never fail);
# single quotes around an eval'd shell expression are deliberate
# everywhere below, the same as in the file this is adapted from.
# shellcheck disable=SC2015,SC2016
set -uo pipefail
cd "$(dirname "$0")" || exit 1
PY=${PYTHON:-$(command -v python3 || command -v python || true)}
[ -n "$PY" ] || { echo "FAIL  there is no python"; exit 1; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fails=0
ok()   { echo "ok    $1"; }
fail() { echo "FAIL  $1"; fails=$((fails + 1)); }

# --crlf: every fake answer comes back CRLF-terminated, as a real Windows
# exe's would; `env` still inherits this into every case below, with no
# other change to this file.
if [ "${1:-}" = --crlf ]; then
  export FAKE_FORCE_CRLF=1
  echo "-- every fake's answer is CRLF-terminated"
fi

bash -n install-msstore.sh && ok "install-msstore.sh parses" || fail "install-msstore.sh does not parse"
bash -n store-check.sh && ok "store-check.sh parses" || fail "store-check.sh does not parse"
bash -n store-submit.sh && ok "store-submit.sh parses" || fail "store-submit.sh does not parse"

echo "-- install-msstore.sh"
im_mk_asset() { # DIR KIND -> writes DIR/asset.zip
  "$PY" -I - "$1" "$2" <<'PY'
import os, sys, zipfile
d, kind = sys.argv[1], sys.argv[2]
z = os.path.join(d, "asset.zip")
with zipfile.ZipFile(z, "w") as f:
    if kind == "ok":
        f.writestr("msstore.exe", b"#!/bin/sh\necho 0.4.5\n"); f.writestr("x.pdb", b"debug"); f.writestr("_manifest/spdx.json", b"{}")
    elif kind == "traversal":
        f.writestr("msstore.exe", b"ok")
        zi = zipfile.ZipInfo("../../evil.txt"); f.writestr(zi, b"escaped")
    elif kind == "wrongversion":
        f.writestr("msstore.exe", b"wrong")
PY
}
im_pin() { printf 'version %s\nasset %s\nsha256 %s\n' "$1" "$2" "$3" > "$tmp/im/pin"; }
mkdir -p "$tmp/im"
cat > "$tmp/im-fakecurl" <<'FAKE'
#!/bin/sh
echo "curl $*" >> "$IM_LOG"
out=""; prev=""
for a in "$@"; do
  [ "$prev" = "-o" ] && out="$a"
  prev="$a"
done
url=$prev
case "$url" in
  *"/v$IM_VER/MSStoreCLI-win-x64.zip") cp "$IM_SRV/v$IM_VER/MSStoreCLI-win-x64.zip" "$out" ;;
  *) exit 22 ;;
esac
FAKE
chmod +x "$tmp/im-fakecurl"
im() { # LABEL want(pass|fail) WORDS KIND VERSION HASH(right|wrong)
  local label=$1 want=$2 words=$3 kind=$4 ver=${5:-0.4.5}
  rm -rf "$tmp/im"; mkdir -p "$tmp/im/srv/v$ver" "$tmp/im/dest"
  im_mk_asset "$tmp/im" "$kind"
  cp "$tmp/im/asset.zip" "$tmp/im/srv/v$ver/MSStoreCLI-win-x64.zip"
  local real
  real=$(sha256sum "$tmp/im/asset.zip" | cut -d' ' -f1)
  case "${6:-right}" in
    right) im_pin "$ver" MSStoreCLI-win-x64.zip "$real" ;;
    wrong) im_pin "$ver" MSStoreCLI-win-x64.zip "$(printf '0%.0s' $(seq 64))" ;;
  esac
  : > "$tmp/im/log"
  if env PIN="$tmp/im/pin" CURL="$tmp/im-fakecurl" IM_LOG="$tmp/im/log" IM_VER="$ver" IM_SRV="$tmp/im/srv" \
       MSSTORE_BASE="https://fake" PYTHON="$PY" \
       timeout 30 bash install-msstore.sh "$tmp/im/dest" > "$tmp/im/out" 2>&1; then got=pass; else got=fail; fi
  local good=1
  [ "$got" = "$want" ] || good=0
  [ -z "$words" ] || grep -qF -- "$words" "$tmp/im/out" || good=0
  if [ $good = 1 ]; then ok "$label"; else fail "$label (wanted $want${words:+ saying '$words'}, got $got)"; cat "$tmp/im/out"; fi
}
im "a good asset at the pinned hash: installed, and says so" pass "as pinned" ok
im "the pin's hash does not match: refused, and nothing unpacked" fail "Nothing was unpacked" ok 0.4.5 wrong
im "a path in the archive escapes DEST: refused" fail "outside" traversal
im "msstore.exe says the wrong version: refused" fail "says" wrongversion
bad_pin() { # LABEL FIELD_LINE WORDS
  printf '%s\n' "$2" > "$tmp/im-pin"
  if env PIN="$tmp/im-pin" PYTHON="$PY" bash install-msstore.sh "$tmp/im-dest" > "$tmp/im-out" 2>&1; then r=pass; else r=fail; fi
  if [ "$r" = fail ] && grep -qF -- "$3" "$tmp/im-out"; then ok "$1"; else fail "$1"; cat "$tmp/im-out"; fi
}
bad_pin "no version line: refused" $'asset a.zip\nsha256 '"$(printf '0%.0s' $(seq 64))" "has 0 lines beginning 'version'"
bad_pin "a version that is not X.Y.Z: refused" $'version 1\nasset a.zip\nsha256 '"$(printf '0%.0s' $(seq 64))" "is not X.Y.Z"
bad_pin "an asset that is not a .zip: refused" $'version 1.2.3\nasset a.exe\nsha256 '"$(printf '0%.0s' $(seq 64))" "is not the name of a zip"
bad_pin "a sha256 that is not 64 hex digits: refused" $'version 1.2.3\nasset a.zip\nsha256 abc' "is not 64 lowercase hex digits"
rm -f "$tmp/im-pin"
im_out=$(env PIN="$tmp/im-pin" PYTHON="$PY" bash install-msstore.sh "$tmp/im-dest" 2>&1); im_rc=$?
if [ "$im_rc" -ne 0 ] && grep -qF "no pin file" <<<"$im_out"; then ok "no pin file: refused"; else fail "no pin file: refused"; echo "$im_out"; fi

echo "-- store-check.sh"
sc() { # LABEL want(pass|fail) WORDS SUBCMD ENV...
  local label=$1 want=$2 words=$3 sub=$4; shift 4
  if env "$@" bash store-check.sh "$sub" > "$tmp/sc-out" 2>&1; then got=pass; else got=fail; fi
  local good=1
  [ "$got" = "$want" ] || good=0
  [ -z "$words" ] || grep -qF -- "$words" "$tmp/sc-out" || good=0
  if [ $good = 1 ]; then ok "$label"; else fail "$label (wanted $want${words:+ saying '$words'}, got $got)"; cat "$tmp/sc-out"; fi
}
allcreds=(AZURE_AD_TENANT_ID=t SELLER_ID=s AZURE_AD_APPLICATION_CLIENT_ID=c AZURE_AD_APPLICATION_SECRET=x STORE_PRODUCT_ID=9ABC)
sc "all five credentials present: ok" pass "All five" credentials "${allcreds[@]}"
sc "the secret is missing: refused, and names it" fail "AZURE_AD_APPLICATION_SECRET" credentials AZURE_AD_TENANT_ID=t SELLER_ID=s AZURE_AD_APPLICATION_CLIENT_ID=c STORE_PRODUCT_ID=9ABC
sc "nothing set: refused, names all five, and the escape hatch" fail "STORE_PUBLISH" credentials

cat > "$tmp/fake-sc-msstore" <<'FAKE'
#!/bin/sh
exec "$PYTHON" "$(dirname "$0")/fake-sc-msstore.py" "$@"
FAKE
cat > "$tmp/fake-sc-msstore.py" <<'FAKE'
import json, os, sys
env = os.environ.get
args = sys.argv[1:]
if args[:1] == ["reconfigure"]:
    if env("FAKE_SIGNIN_RC"):
        sys.stderr.write(env("FAKE_SIGNIN_ERR", "refused") + "\n"); sys.exit(int(env("FAKE_SIGNIN_RC")))
    sys.exit(0)
elif args[:2] == ["apps", "get"]:
    if env("FAKE_APPS_RC"):
        sys.stderr.write("refused\n"); sys.exit(int(env("FAKE_APPS_RC")))
    mode = env("FAKE_PENDING", "none")
    pend = {"none": None, "ours": {"Id": "9ABC-SUB"}}[mode]
    obj = {"Id": env("FAKE_OTHER_ID", "9ABC"), "PendingApplicationSubmission": pend}
    if env("FAKE_NOID"):
        del obj["Id"]
    text = env("FAKE_BANNER", "") + json.dumps(obj) + "\n"
    if env("FAKE_FORCE_CRLF"):
        text = text.replace("\n", "\r\n")
    sys.stdout.write(text)
else:
    sys.exit(99)
FAKE
chmod +x "$tmp/fake-sc-msstore"

# handoff 162 (RFC-105): a fake Entra token endpoint for `signin`'s own
# diagnosis, run only after `msstore reconfigure` is refused. The one real
# `curl`, to an address that cannot answer, stays store-package.yml's own
# "Rehearse the Store scripts" step - every case here is a fake, so none of
# this ever reaches a real network.
cat > "$tmp/fake-sc-curl" <<'FAKE'
#!/bin/sh
echo "curl $*" >> "${FAKE_CURL_LOG:-/dev/null}"
exec "$PYTHON" "$(dirname "$0")/fake-sc-curl.py" "$@"
FAKE
cat > "$tmp/fake-sc-curl.py" <<'FAKE'
import json, os, sys
args = sys.argv[1:]
out = None
for i, a in enumerate(args):
    if a == "-o" and i + 1 < len(args):
        out = args[i + 1]
rc = os.environ.get("FAKE_ENTRA_RC")
if rc:
    sys.stderr.write(os.environ.get("FAKE_ENTRA_ERR", "network unreachable") + "\n")
    sys.exit(int(rc))
mode = os.environ.get("FAKE_ENTRA_MODE", "token")
if mode == "token":
    body = json.dumps({"token_type": "Bearer", "expires_in": 3599,
                        "access_token": os.environ.get("FAKE_ENTRA_TOKEN", "FAKETOKENVALUE999")})
elif mode == "nonjson":
    body = "not json at all"
else:
    DESC = {
        "code_90002": "AADSTS90002: Tenant 'doesnotexist.onmicrosoft.com' not found.\r\nTrace ID: abc\r\nCorrelation ID: def",
        "code_700016": "AADSTS700016: Application with identifier 'c' was not found in the directory.\r\nTrace ID: abc",
        "code_7000215": "AADSTS7000215: Invalid client secret provided. Ensure the secret sent in the request is the client secret value, not the client secret ID.\r\nTrace ID: abc",
        "code_7000222": "AADSTS7000222: The provided client secret keys are expired.\r\nTrace ID: abc",
        "code_500011": "AADSTS500011: The resource principal named https://api.store.microsoft.com was not found in the tenant.\r\nTrace ID: abc",
        "code_unknown": "AADSTS999999: Some other failure.\r\nTrace ID: abc",
    }
    CODES = {"code_90002": 90002, "code_700016": 700016, "code_7000215": 7000215,
             "code_7000222": 7000222, "code_500011": 500011, "code_unknown": 999999}
    body = json.dumps({"error": "invalid_request", "error_description": DESC[mode], "error_codes": [CODES[mode]]})
if out:
    with open(out, "w", encoding="utf-8") as f:
        f.write(body)
else:
    sys.stdout.write(body)
FAKE
chmod +x "$tmp/fake-sc-curl"
# LABEL WANT UNWANT... -- ENV... : signin is forced refused (FAKE_SIGNIN_RC=1)
# and asks the fake Entra above; every case must still fail (the refusal
# is unchanged) and must never print the real secret or a real token.
sce() {
  local label=$1 want=$2; shift 2
  local unwants=()
  while [ "$1" != -- ]; do unwants+=("$1"); shift; done
  shift
  if env "$@" MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" CURL="$tmp/fake-sc-curl" FAKE_SIGNIN_RC=1 \
       bash store-check.sh signin > "$tmp/sc-out" 2>&1; then got=pass; else got=fail; fi
  local good=1 u
  [ "$got" = fail ] || good=0
  [ -z "$want" ] || grep -qF -- "$want" "$tmp/sc-out" || good=0
  for u in "${unwants[@]}"; do grep -qF -- "$u" "$tmp/sc-out" && good=0; done
  if [ $good = 1 ]; then ok "$label"; else fail "$label"; cat "$tmp/sc-out"; fi
}
realcreds=(AZURE_AD_TENANT_ID=t SELLER_ID=s AZURE_AD_APPLICATION_CLIENT_ID=c AZURE_AD_APPLICATION_SECRET=REALFAKESECRETVALUE999 STORE_PRODUCT_ID=9ABC)
sce "sign-in refused, Entra issued a token anyway: says the cause is in msstore" "the cause is in msstore" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=token
sce "sign-in refused, Entra says 90002: tenant not found" "tenant not found" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=code_90002
sce "sign-in refused, Entra says 700016: client ID not in that tenant" "client ID not in that tenant" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=code_700016
sce "sign-in refused, Entra says 7000215: wrong secret" "wrong secret" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=code_7000215
sce "sign-in refused, Entra says 7000222: secret expired" "secret expired" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=code_7000222
sce "sign-in refused, Entra says 500011: Store API not in this tenant" "not linked to Partner Center" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=code_500011
sce "sign-in refused, Entra answers an unmapped code: printed as is" "error code 999999" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=code_unknown
sce "sign-in refused, Entra answers a non-JSON body: said plainly, not echoed" "could not parse as JSON" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_MODE=nonjson
sce "sign-in refused, Entra itself unreachable: said plainly" "could not reach Entra" REALFAKESECRETVALUE999 FAKETOKENVALUE999 -- "${realcreds[@]}" FAKE_ENTRA_RC=7

# positive control (handoff 162, review 428): never a switch in the
# shipped script - a PATCHED COPY of it, made only here, with one line
# added that prints the request and the response. Confirms the secret
# and the token DO appear from that copy, so the "never appears" checks
# above are a real assertion, not a typo'd grep that would pass no matter
# what this prints.
cat > "$tmp/patch-leak.py" <<'PYEOF'
import sys
src = open("store-check.sh", encoding="utf-8").read()
anchor = '  rm -f "$curl_err"\n'
assert src.count(anchor) == 1, "anchor line not found exactly once in store-check.sh"
leak_line = '  echo "TEST-ONLY LEAK: request=$body response=$(cat "$resp")"\n'
patched = src.replace(anchor, anchor + leak_line, 1)
open(sys.argv[1], "w", encoding="utf-8").write(patched)
PYEOF
if ! "$PY" -I "$tmp/patch-leak.py" "$tmp/store-check-leaky.sh" 2>"$tmp/patch-leak.err"; then
  fail "positive control: could not make a leaky copy of store-check.sh to test against"
  cat "$tmp/patch-leak.err"
else
  env "${realcreds[@]}" MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" CURL="$tmp/fake-sc-curl" FAKE_SIGNIN_RC=1 FAKE_ENTRA_MODE=token \
    bash "$tmp/store-check-leaky.sh" signin > "$tmp/sc-leak-out" 2>&1
  if grep -qF "REALFAKESECRETVALUE999" "$tmp/sc-leak-out" && grep -qF "FAKETOKENVALUE999" "$tmp/sc-leak-out"; then
    ok "positive control: the patched copy makes the secret and the token appear"
  else
    fail "positive control: the patched copy did not make the secret/token appear - the checks above may be vacuous"
    cat "$tmp/sc-leak-out"
  fi
fi

# the secret is given to Python and piped to curl on stdin - never on
# curl's own command line (the fake records its argv).
: > "$tmp/sc-curl-log"
env "${realcreds[@]}" MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" CURL="$tmp/fake-sc-curl" FAKE_SIGNIN_RC=1 FAKE_ENTRA_MODE=code_90002 FAKE_CURL_LOG="$tmp/sc-curl-log" \
  bash store-check.sh signin > "$tmp/sc-argv-out" 2>&1
if ! grep -qF "REALFAKESECRETVALUE999" "$tmp/sc-curl-log"; then
  ok "the secret never reaches curl's argv"
else
  fail "the secret never reaches curl's argv"; cat "$tmp/sc-curl-log"
fi

sc "signed in" pass "Signed in" signin "${allcreds[@]}" MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY"
sc "sign-in refused: refused" fail "refused" signin "${allcreds[@]}" MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" CURL="$tmp/fake-sc-curl" FAKE_SIGNIN_RC=1 FAKE_ENTRA_MODE=code_90002
sc "the app answers, nothing pending: ok" pass "no submission is pending" app STORE_PRODUCT_ID=9ABC MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY"
sc "a submission is pending: refused" fail "already pending" app STORE_PRODUCT_ID=9ABC MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" FAKE_PENDING=ours
sc "msstore apps get refused: refused" fail "does not answer" app STORE_PRODUCT_ID=9ABC MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" FAKE_APPS_RC=1
sc "msstore apps get prints no Id: refused" fail "nothing to read an ID" app STORE_PRODUCT_ID=9ABC MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" FAKE_NOID=1
sc "a banner line before the JSON: still read" pass "no submission is pending" app STORE_PRODUCT_ID=9ABC MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" FAKE_BANNER=$'Loading...\n'
# review 402 finding 5: RFC-105 §2 step 3's own words - "fail unless the
# answer is an object with an id equal to STORE_PRODUCT_ID".
sc "msstore apps get answers a different application's id: refused" fail "a different application's id" app STORE_PRODUCT_ID=9ABC MSSTORE="$tmp/fake-sc-msstore" PYTHON="$PY" FAKE_OTHER_ID=OTHERAPP

echo "ForskScope {version}. Release notes: no-placeholder-here" > "$tmp/t-missing-url"
sc "a template with no {url}: refused" fail "no {url}" templates TEMPLATE_GLOB="$tmp/t-missing-url"
echo "ForskScope {version}. {url}" > "$tmp/t-ok"
sc "a template with both placeholders: ok" pass "1 release-notes.txt" templates TEMPLATE_GLOB="$tmp/t-ok"
sc "no template matches the glob: refused" fail "no release-notes.txt" templates TEMPLATE_GLOB="$tmp/does-not-exist-*/x.txt"
echo 2099-01-01 > "$tmp/expiry-far"; echo 2027-02-10 > "$tmp/expiry-near"
sc "today, far from expiry: no warning" pass "no warning yet" expiry-warning EXPIRY_FILE="$tmp/expiry-far" NOW_DATE=2026-12-26
sc "45 days before expiry: a warning" pass "::warning::" expiry-warning EXPIRY_FILE="$tmp/expiry-near" NOW_DATE=2026-12-26

echo "-- store-submit.sh: a fake msstore and a fake upload, every RFC-105 §6 case"
cat > "$tmp/fake-sb-msstore" <<'FAKE'
#!/bin/sh
exec "$PYTHON" "$(dirname "$0")/fake-sb-msstore.py" "$@"
FAKE
cat > "$tmp/fake-sb-msstore.py" <<'FAKE'
import json, os, sys, zipfile
d = os.environ["FAKE_DIR"]; env = os.environ.get
PRODUCT_ID = env("STORE_PRODUCT_ID", "9ABC")
def rd(n, default=None):
    p = os.path.join(d, n)
    return open(p, encoding="utf-8", newline="").read() if os.path.exists(p) else default
def wr(n, s): open(os.path.join(d, n), "w", encoding="utf-8", newline="\n").write(s)
args = sys.argv[1:]
open(os.path.join(d, "log"), "a", encoding="utf-8", newline="\n").write(" ".join(args) + "\n")
URL = env("FAKE_URL", "https://store.example/blob/up?sv=2023-11-03&sig=SIGSECRET+abc/def==&se=2030")

# review 402 finding 1: `submission get`/`update`/`publish` and `apps get`
# and `publish -id` all take the PRODUCT id at v0.4.5, never a submission
# id - passing one is simply refused, the way a real wrong argument
# would be. This is what caught store-submit.sh passing `pending_id`
# there before the fix (the test this enforces is below, "attempt 2,
# submission get is asked for the product id, not the pending submission
# id").
def need_product_id(pid, cmd):
    if pid != PRODUCT_ID:
        sys.stderr.write("fake: %s wants the product id %s, not %s\n" % (cmd, PRODUCT_ID, pid)); sys.exit(97)

def initial():
    kind = env("FAKE_KIND", "two")
    en = {"BaseListing": {"Title": "ForskScope", "Description": "An editor", "ReleaseNotes": "old notes", "Keywords": ["a"], "Images": []}, "PlatformOverrides": {}}
    ja = {"BaseListing": {"Title": "フォルクスコープ", "Description": "エディタ", "ReleaseNotes": None}}
    s = {"Id": "1152921504", "Pricing": {"PriceId": "Free"}, "Listings": {"en-us": en, "ja-jp": ja},
         "ApplicationPackages": [{"FileName": "forskscope-0.19.1.msix", "FileStatus": "PendingUpload", "Id": None}],
         "FileUploadUrl": URL, "Status": "PendingCommit", "StatusDetails": {"Errors": []}}
    if kind == "one": s["Listings"] = {"en-us": en}
    if kind == "nolangtemplate": s["Listings"]["fr-fr"] = en
    if kind == "nolistings": s["Listings"] = {}
    if kind == "nolistingkey": del s["Listings"]
    if kind == "nobase": s["Listings"]["ja-jp"] = {"PlatformOverrides": {}}
    if kind == "nopkg": s["ApplicationPackages"] = []
    return s

# A pre-existing draft, left by an earlier attempt, only when the test
# asks for one. Otherwise state.json stays absent until `publish` makes
# it - real Partner Center has at most one submission per app at a time,
# so one state is the whole state, whichever step reads or writes it.
if rd("seeded") is None:
    wr("seeded", "1")
    mode0 = env("FAKE_PENDING0", "none")
    if mode0 != "none":
        st0 = {"stale_pendingcommit": "PendingCommit", "stale_other": "CommitStarted"}.get(mode0, "PendingCommit")
        wr("state.json", json.dumps({"Id": "D0PENDING", "Status": st0}))

phase = rd("phase", "draft")
if env("FAKE_ERR"): sys.stderr.write(env("FAKE_ERR") + "\n")

def emit(obj):
    text = env("FAKE_BANNER", "").replace("\\n", "\n") + json.dumps(obj, indent=2, ensure_ascii=True) + "\n"
    if env("FAKE_FORCE_CRLF"):
        text = text.replace("\n", "\r\n")
    sys.stdout.write(text)

if args[:1] == ["reconfigure"]:
    sys.exit(0)
elif args[:1] == ["publish"]:
    pid = args[args.index("-id") + 1] if "-id" in args else None
    need_product_id(pid, "publish -id")
    if env("FAKE_PUBLISH_RC"): sys.exit(int(env("FAKE_PUBLISH_RC")))
    wr("state.json", json.dumps(initial(), ensure_ascii=False))
    # The real CLI writes its own Upload.zip under STORE_UPLOAD_ROOT -
    # review 402 finding 7's precondition (empty beforehand) only means
    # anything if this, not test setup, is what puts it there.
    root = env("STORE_UPLOAD_ROOT", "")
    msix = args[1] if len(args) > 1 else None
    if root and msix and os.path.exists(msix):
        updir = os.path.join(root, "MSStore", "TempUpload", "abc")
        os.makedirs(updir, exist_ok=True)
        with zipfile.ZipFile(os.path.join(updir, "Upload.zip"), "w") as zf:
            zf.write(msix, os.path.basename(msix))
    sys.exit(0)
elif args[:2] == ["apps", "get"]:
    pid = args[2] if len(args) > 2 else None
    need_product_id(pid, "apps get")
    if env("FAKE_APPS_RC"):
        sys.stderr.write("refused\n"); sys.exit(int(env("FAKE_APPS_RC")))
    n = int(rd("apps.n", "0")) + 1; wr("apps.n", str(n))
    cur = json.loads(rd("state.json")) if rd("state.json") else None
    if n == 1:
        pend = {"Id": cur["Id"]} if cur else None
        emit({"Id": "9ABC", "PendingApplicationSubmission": pend})
    else:
        mode = env("FAKE_PENDING_LATE") if (env("FAKE_PENDING_LATE") and n >= 3) else env("FAKE_PENDING", "ours")
        pend = {"none": None, "ours": ({"Id": cur["Id"]} if cur else None), "other": {"Id": "OTHER"}}[mode]
        emit({"Id": "9ABC", "PendingApplicationSubmission": pend})
elif args[:2] == ["submission", "get"]:
    pid = args[2] if len(args) > 2 else None
    need_product_id(pid, "submission get")
    if env("FAKE_GET_RC"): sys.exit(int(env("FAKE_GET_RC")))
    if env("FAKE_GET_RAW") is not None: sys.stdout.write(env("FAKE_GET_RAW") + "\n"); sys.exit(0)
    out = dict(json.loads(rd("state.json")))
    if phase == "committed":
        n = int(rd("poll.n", "0")); wr("poll.n", str(n + 1))
        sts = env("FAKE_STATUSES", "CommitStarted,PreProcessing").split(",")
        out["Status"] = sts[min(n, len(sts) - 1)]
        if env("FAKE_STATUS_ERRORS"): out["StatusDetails"] = {"Errors": json.loads(env("FAKE_STATUS_ERRORS"))}
        if env("FAKE_POLL_ID"): out["Id"] = env("FAKE_POLL_ID")
    emit(out)
elif args[:2] == ["submission", "update"]:
    pid = args[2] if len(args) > 2 else None
    need_product_id(pid, "submission update")
    body = sys.stdin.read(); wr("update.json", body)
    if env("FAKE_UPDATE_RC"): sys.exit(int(env("FAKE_UPDATE_RC")))
    new = json.loads(body); a = env("FAKE_AFTER", "")
    if a == "drop_notes": list(new["Listings"].values())[-1]["BaseListing"]["ReleaseNotes"] = "old notes"
    if a == "pkg": new["ApplicationPackages"][0]["FileStatus"] = "Uploaded"
    if a == "pkg_gone": new["ApplicationPackages"] = []
    if a == "id": new["Id"] = "CHANGED"
    if a == "lang": new["Listings"]["fr-fr"] = new["Listings"].pop("ja-jp")
    if a == "url_none": del new["FileUploadUrl"]
    if a == "url_http": new["FileUploadUrl"] = URL.replace("https:", "http:")
    wr("state.json", json.dumps(new)); wr("phase", "updated"); emit(new)
elif args[:2] == ["submission", "publish"]:
    pid = args[2] if len(args) > 2 else None
    need_product_id(pid, "submission publish")
    if env("FAKE_COMMIT_RC"): sys.exit(int(env("FAKE_COMMIT_RC")))
    wr("phase", "committed"); sys.stderr.write("Submission Committed with status CommitStarted\n")
else:
    sys.stderr.write("fake: not a command this script may run: %s\n" % " ".join(args)); sys.exit(99)
FAKE
cat > "$tmp/fake-sb-curl" <<'FAKE'
#!/bin/sh
echo "curl $*" >> "$FAKE_DIR/log"
cat > "$FAKE_DIR/curl.cfg"
prev=; for a in "$@"; do [ "$prev" = -T ] && cp "$a" "$FAKE_DIR/uploaded.zip"; prev=$a; done
[ -n "${FAKE_CURL_ERR:-}" ] && echo "$FAKE_CURL_ERR" >&2
[ -n "${FAKE_CURL_RC:-}" ] && exit "$FAKE_CURL_RC"
printf '%s' "${FAKE_CURL_CODE:-201}"
FAKE
chmod +x "$tmp/fake-sb-msstore" "$tmp/fake-sb-curl"

sb_bad=0; sb_say=1
sb_ok() { [ $sb_say = 0 ] && [ $sb_bad -gt 0 ] && return 0
  if eval "$2"; then [ $sb_say = 1 ] && ok "$1"; else sb_bad=$((sb_bad + 1)); [ $sb_say = 1 ] && fail "$1"; fi
}
sb() { # LABEL want(pass|fail) WORDS ENV... --
  local label=$1 want=$2 words=$3; shift 3
  [ $sb_say = 0 ] && [ $sb_bad -gt 0 ] && return 0
  local envs=() sb_a=""
  while [ "$1" != -- ]; do
    case $1 in SB_A=*) sb_a=${1#SB_A=} ;; *) envs+=("$1") ;; esac
    shift
  done
  # STORE_UPLOAD_ROOT starts genuinely empty, as release.yml's own new
  # step makes it (review 402 finding 7) - the fake `msstore publish`
  # writes Upload.zip into it itself, same as the real CLI would.
  rm -rf "$tmp/sb"; mkdir -p "$tmp/sb/tmp"
  head -c 4096 /dev/urandom > "$tmp/sb/forskscope-0.19.1.msix"
  : > "$tmp/sb/log"
  local a=${sb_a:-"$tmp/sb/forskscope-0.19.1.msix 0.19.1"}
  # shellcheck disable=SC2086
  if env FAKE_DIR="$tmp/sb" MSSTORE="$tmp/fake-sb-msstore" CURL="$tmp/fake-sb-curl" STORE_UPLOAD_ROOT="$tmp/sb/tmp" PYTHON="$PY" STORE_PRODUCT_ID=9ABC \
       GITHUB_SERVER_URL=https://github.com GITHUB_REPOSITORY=forskscope/forskscope STORE_POLL_SECONDS=2 STORE_POLL_DELAY=0 \
       GITHUB_RUN_ATTEMPT=1 TEMPLATE_GLOB="$tmp/sb-templates/*/release-notes.txt" "${envs[@]}" \
       timeout 60 bash store-submit.sh $a > "$tmp/sb/out" 2>&1; then got=pass; else got=fail; fi
  local good=1
  [ "$got" = "$want" ] || good=0
  [ -z "$words" ] || grep -qF -- "$words" "$tmp/sb/out" || good=0
  if grep -qE 'SIGSECRET|store\.(example|invalid)/blob' < <(grep -v '^::add-mask::' "$tmp/sb/out"); then good=0; echo "(the upload address was printed)"; fi
  if [ $good = 1 ]; then [ $sb_say = 1 ] && ok "$label"; else sb_bad=$((sb_bad + 1)); [ $sb_say = 1 ] && { fail "$label (wanted $want${words:+ saying '$words'}, got $got)"; cat "$tmp/sb/out"; }; fi
}
sb_no() { sb_ok "$1" "! grep -q '$2' \"\$tmp/sb/log\""; }

mkdir -p "$tmp/sb-templates/en-us" "$tmp/sb-templates/ja-jp"
# A trailing newline, as every tracked release-notes.txt actually has
# (git/editors add one) - review 402 finding 9: render must strip it, not
# copy it into ReleaseNotes. The assertions below still expect no
# trailing newline in the result, so a stripping regression fails them.
printf 'ForskScope {version}. Release notes: {url}\n' > "$tmp/sb-templates/en-us/release-notes.txt"
printf 'ForskScope {version}。リリースノート: {url}\n' > "$tmp/sb-templates/ja-jp/release-notes.txt"

sb "two languages, attempt 1, nothing pending: committed" pass "the submission is in" --
# review 405: the msix path logged here is `publish`'s own argument to
# the fake - on Windows, MSYS converts it to a native path when the fake
# forks into native python.exe, the same as it would for the real CLI.
# Comparing it byte for byte would bake in Linux's own path shape, so the
# log's msix argument is cut down to its file name, which must still be
# the package the script was given (review 406).
sb_ok "the CLI is asked, in this order: apps get, publish, get, apps get, update, get, (upload), apps get, commit, get, get" \
  '[ "$(sed -E "s/^curl .*/curl/; s/^publish .*forskscope-0\.19\.1\.msix -id/publish forskscope-0.19.1.msix -id/" "$tmp/sb/log")" = "$(printf "apps get 9ABC\npublish forskscope-0.19.1.msix -id 9ABC --noCommit\nsubmission get 9ABC\napps get 9ABC\nsubmission update 9ABC -\nsubmission get 9ABC\ncurl\napps get 9ABC\nsubmission publish 9ABC\nsubmission get 9ABC\nsubmission get 9ABC")" ]'
sb_ok "the en-us notes read the template, filled in" '"$PY" -I -c "
import json, sys
d = json.load(open(sys.argv[1], encoding=\"ascii\"))
assert d[\"Listings\"][\"en-us\"][\"BaseListing\"][\"ReleaseNotes\"] == \"ForskScope 0.19.1. Release notes: https://github.com/forskscope/forskscope/releases/tag/0.19.1\", d
" "$tmp/sb/update.json"'
sb_ok "the ja-jp notes read their own template, with non-ASCII escaped in the JSON on the wire" '"$PY" -I -c "
import sys
raw = open(sys.argv[1], \"rb\").read(); raw.decode(\"ascii\")
import json
d = json.loads(raw)
assert d[\"Listings\"][\"ja-jp\"][\"BaseListing\"][\"ReleaseNotes\"] == \"ForskScope 0.19.1。リリースノート: https://github.com/forskscope/forskscope/releases/tag/0.19.1\", d
" "$tmp/sb/update.json"'
sb_ok "the upload is the CLI's own Upload.zip, byte for byte" 'cmp -s "$tmp/sb/uploaded.zip" "$tmp/sb/tmp/MSStore/TempUpload/abc/Upload.zip"'

# RFC-105 Goal 3: a submission already pending, at the start
sb "attempt 1, a stale PendingCommit draft pending: refused on the first attempt" fail "already pending" FAKE_PENDING0=stale_pendingcommit --
sb_no "no publish --noCommit on a refused attempt 1" '^publish'
sb "attempt 2, a stale PendingCommit draft pending: accepted, replaced" pass "the submission is in" FAKE_PENDING0=stale_pendingcommit GITHUB_RUN_ATTEMPT=2 --
sb "attempt 2, a pending submission that is not PendingCommit: refused, look in Partner Center" fail "Partner Center" FAKE_PENDING0=stale_other GITHUB_RUN_ATTEMPT=2 --
sb_no "no publish --noCommit when an unrelated submission is pending" '^publish' FAKE_PENDING0=stale_other GITHUB_RUN_ATTEMPT=2 --
sb "attempt 1, nothing pending: unaffected" pass "the submission is in" FAKE_PENDING0=none --

# the app present and absent; a pending draft; a committed pending submission
sb "msstore apps get refused at the start: refused" fail "apps get was refused" FAKE_APPS_RC=1 --
sb "nothing is pending (mid-run check): refused" fail "no submission is pending" FAKE_PENDING=none --
sb "another submission is pending (mid-run check): refused, and says which" fail "OTHER" FAKE_PENDING=other --
sb_no "no update when the pending check fails" '^submission update' FAKE_PENDING=other --
sb "the submission is pending another Id at the commit: refused" fail "OTHER" FAKE_PENDING_LATE=other --
sb_no "no commit when it is not ours at the end" '^submission publish' FAKE_PENDING_LATE=other --

# review 402 finding 6: the commit call itself can fail without telling
# us whether it took effect - the two old messages used to contradict
# each other here ("NOT committed. Rerun" next to "look there first").
sb "the commit call itself fails: told the outcome is unknown, not to rerun blind" fail "Whether the submission committed is unknown" FAKE_COMMIT_RC=1 --
sb_ok "the commit call failing does not also say NOT committed" '! grep -qF "was NOT committed" "$tmp/sb/out"'

# CRLF output, and a banner line before the JSON
sb "a banner and CRLF lines around every answer: the same" pass "the submission is in" FAKE_BANNER=$'Loading [x]\r\n' --

# an unknown status
sb "a status nobody knows: refused" fail "a status this script does not know: Teleporting" FAKE_STATUSES=Teleporting --

# a 4xx and a 5xx upload
sb "the upload is answered 403: refused" fail "answered 403, not 201" FAKE_CURL_CODE=403 --
sb_no "no commit after a 403" '^submission publish' FAKE_CURL_CODE=403 --
sb "the upload is answered 500: refused" fail "answered 500, not 201" FAKE_CURL_CODE=500 --

# a draft replaced between steps
sb "the Id changes between the write and the read-back: refused" fail "the Id of the draft changed" FAKE_AFTER=id --
sb "a listing is renamed between the write and the read-back: refused" fail "the listings changed" FAKE_AFTER=lang --
sb "the package changes between the write and the read-back: refused" fail "ApplicationPackages is not as it was" FAKE_AFTER=pkg --

# a listing language with no template
sb "a listing language with no template: refused, before the commit" fail "no release-notes template" FAKE_KIND=nolangtemplate --
sb_no "no update when a template is missing" '^submission update' FAKE_KIND=nolangtemplate --

# run attempt 1 against attempt 2 (plain runs, no pending at start, retried after an earlier failure of something else)
sb "attempt 1, plain run: committed" pass "the submission is in" GITHUB_RUN_ATTEMPT=1 --
sb "attempt 2, plain run, no draft pending: committed the same way" pass "the submission is in" GITHUB_RUN_ATTEMPT=2 --

# review 402 finding 7: STORE_UPLOAD_ROOT must exist and be empty before
# this script does anything - checked before step 1 can write to it.
sb "STORE_UPLOAD_ROOT does not exist: refused" fail "does not exist" STORE_UPLOAD_ROOT="$tmp/sb-root-missing" --
sb_no "nothing runs once STORE_UPLOAD_ROOT is found missing" '^apps get' STORE_UPLOAD_ROOT="$tmp/sb-root-missing" --
mkdir -p "$tmp/sb-root-dirty"; : > "$tmp/sb-root-dirty/leftover"
sb "STORE_UPLOAD_ROOT is not empty: refused" fail "is not empty" STORE_UPLOAD_ROOT="$tmp/sb-root-dirty" --
sb_no "nothing runs once STORE_UPLOAD_ROOT is found dirty" '^apps get' STORE_UPLOAD_ROOT="$tmp/sb-root-dirty" --

sb_say=0
[ "$sb_bad" = 0 ] || fail "store-submit.sh: $sb_bad case(s) failed (above)"
sb_say=1

[ "$fails" -eq 0 ] && { echo "all store script tests passed"; exit 0; } || { echo "$fails FAILED"; exit 1; }
