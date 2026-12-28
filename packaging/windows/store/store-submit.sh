#!/usr/bin/env bash
# Adapted from the omriss project's scripts/store-release-notes.sh
# (Apache-2.0), at commit 0549785, renamed: this script now also runs
# `msstore publish --noCommit` itself (RFC-105 §2 step 2), and refuses a
# leftover pending submission before it does (RFC-105 Goal 3, new here -
# the letter's own script does not have this).
#
# RFC-105 §2/§3/§4: the Store's "What's new in this version", and the
# commit. `release.yml`'s `store-submit` job runs this after signing in and
# downloading the tag's MSIX; this script does everything from there,
# ending with the commit. test-store-scripts.sh runs it against a fake
# `msstore` and a fake upload, case by case, each with a mutation; the
# Store itself cannot be rehearsed - the next tag is the proof.
#
#   store-submit.sh MSIX VERSION
#
# Environment: STORE_PRODUCT_ID; GITHUB_SERVER_URL and GITHUB_REPOSITORY
# (the release's URL); GITHUB_RUN_ATTEMPT (default 1, see step 0 below);
# STORE_UPLOAD_ROOT: the folder this step gives the CLI as its TMP and
# TEMP (release.yml makes it empty, and gives the same value to both). The
# CLI puts its Upload.zip under <that>/MSStore/TempUpload/<random>/; this
# script reads the folder from here, never from TMP or TEMP, which Git
# Bash may rewrite.
# Tests only: MSSTORE, CURL, PYTHON, TEMPLATE_GLOB (default
# packaging/windows/store-listing/*/release-notes.txt), STORE_POLL_SECONDS
# (default 900), STORE_POLL_DELAY (default 30).
#
# 0. A submission already pending, before this run writes anything (RFC-105
#    Goal 3 - time passes between store-check and here). `submission get`
#    takes the product id, never a submission id (review 402 finding 1:
#    `SubmissionCommand.ProductIdArgument` at v0.4.5 - it resolves the
#    product to the application, then answers whatever submission is
#    pending for it; passing a submission id there is simply refused). So
#    this reads the draft through the product id, then checks the draft's
#    own Id against the pending Id `apps get` named. On run attempt 1, any
#    pending submission refuses the run. On attempt 2 or later, a pending
#    submission is accepted only if its own status is PendingCommit - an
#    uncommitted draft from this run's own earlier, failed attempt
#    (exactly what `--noCommit` leaves behind). A different Id, or any
#    other status, refuses, with the message to look in Partner Center
#    first.
# 1. `msstore publish MSIX -id id --noCommit`: the CLI makes the draft with
#    our package, uploads it, and stops before the commit.
# 2. The text for version V, one per listing language (RFC-105 §4):
#    "ForskScope V. Release notes: <the Release's URL>" in `en-us`,
#    similarly in `ja-jp` - from the tracked template per language under
#    packaging/windows/store-listing/<lang>/release-notes.txt. A listing
#    language the live draft has, with no matching template on disk, fails
#    here, before anything is written.
# 3. `submission get` reads the draft; this script records its Id and its
#    ApplicationPackages, and checks with `apps get` that this Id is the
#    PENDING submission.
# 4. The text is set in every listing (BaseListing.ReleaseNotes); no other
#    field is touched. Written back with `submission update` (the CLI PUTs
#    the whole draft). The JSON is written pure ASCII, with any non-ASCII
#    listing text (ja-jp) `\u`-escaped by the JSON encoder itself.
# 5. `submission get` again. Fails unless every listing reads exactly its
#    own text, the Id is the same and ApplicationPackages is unchanged.
# 6. The CLI's own Upload.zip is uploaded again to the draft's
#    FileUploadUrl: the PUT of the notes then comes BEFORE the last
#    upload, which is the order Microsoft documents (create, PUT, upload,
#    commit). Same bytes, as the CLI sends them: one block blob, "+" as
#    "%2B", application/zip.
# 7. `apps get` once more (the pending submission is still ours), then
#    `submission publish`: the commit. PHASE becomes "committing" just
#    before that call - a failure here means the commit's own fate is
#    unknown, not that it safely didn't happen (review 402 finding 6).
# 8. `submission get`, until the status is past CommitStarted; fails on
#    CommitFailed or any *Failed, on Canceled, on StatusDetails.Errors, on
#    a status it does not know, or when the budget is spent. (The CLI's
#    own `poll` returns 0 for all of these but CommitFailed, and has no
#    timeout.)
#
# FileUploadUrl is a credential (a SAS that can write to the submission's
# blob). It is masked (::add-mask::) the moment it is read, kept in a file
# that is removed on exit, never put in an argument list, and nothing the
# CLI prints on stdout is ever shown (`get` and `update` carry it). What
# the CLI prints on stderr is shown only with every secret value replaced.
#
# Every failure before step 7's commit leaves our own draft uncommitted
# (or never creates one): rerunning the job is the recovery (`msstore
# publish` replaces a pending draft of ours, and step 0 above allows
# exactly that on a retry). A failure after it says so, and says not to.
set -uo pipefail

PHASE=early
# release.yml's own summary step for this job reads "phase" (via
# steps.<id>.outputs.phase) to choose its wording without an `if:
# always()` anywhere (RFC-105 §6): "early"/"pending" print today's manual
# fallback, "committing" and "late" both say not to rerun blind - "late"
# because the commit is known to have happened, "committing" because
# whether it did is unknown (review 402 finding 6: the commit call itself
# can fail without telling us which).
say_phase() { [ -n "${GITHUB_OUTPUT:-}" ] && echo "phase=$1" >> "$GITHUB_OUTPUT"; }
fail() {
  case "$PHASE" in
    early)
      echo "::error::store-submit: $*. The submission was NOT committed. Rerun this tag's run: a retry replaces our own draft." >&2
      ;;
    committing)
      echo "::error::store-submit: $*. Whether the submission committed is unknown: look in Partner Center before this tag's run is tried again - a retry would replace a pending submission that may already be past this script's own reach." >&2
      ;;
    *)
      echo "::error::store-submit: $*. The submission IS committed: look in Partner Center before anything is rerun (a retry would replace the pending submission)." >&2
      ;;
  esac
  say_phase "$PHASE"
  exit 1
}
# A failure that is neither clearly ours to retry nor clearly already
# committed by us: something is already pending that this run did not
# create. Always "look in Partner Center first", regardless of PHASE.
refuse_pending() {
  echo "::error::store-submit: $*. Look in Partner Center before this tag's run is tried again." >&2
  say_phase pending
  exit 1
}

msix=${1:-}; version=${2:-}
if [ -z "$msix" ] || [ -z "$version" ]; then echo "usage: store-submit.sh MSIX VERSION" >&2; exit 2; fi
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "the version '$version' is not X.Y.Z"
server=${GITHUB_SERVER_URL:-}; repo=${GITHUB_REPOSITORY:-}
[[ $server =~ ^https://[A-Za-z0-9.-]+$ ]] || fail "GITHUB_SERVER_URL ('$server') is not an https address"
[[ $repo =~ ^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]] || fail "GITHUB_REPOSITORY ('$repo') is not owner/name"
[ -n "${STORE_PRODUCT_ID:-}" ] || fail "STORE_PRODUCT_ID is not set"
id_app=$STORE_PRODUCT_ID
url="$server/$repo/releases/tag/$version"
attempt=${GITHUB_RUN_ATTEMPT:-1}
py=${PYTHON:-$(command -v python3 || command -v python || true)}
[ -n "$py" ] || fail "there is no python to read the Store's answers with"
msstore=${MSSTORE:-msstore}
curl=${CURL:-curl}
if command -v cygpath >/dev/null 2>&1; then msix=$(cygpath -u "$msix"); fi
[ -f "$msix" ] || fail "the package $msix is not there"

# review 402 finding 7: the CLI's own Upload.zip (step 2 below) is read
# from STORE_UPLOAD_ROOT by finding the one it leaves there - which only
# works if nothing else was already there. release.yml makes this folder;
# this checks it did, before `msstore publish` (step 1) gets to write to
# it.
zroot=${STORE_UPLOAD_ROOT:-}
[ -n "$zroot" ] || fail "STORE_UPLOAD_ROOT is not set"
if command -v cygpath >/dev/null 2>&1; then zroot=$(cygpath -u "$zroot"); fi
[ -d "$zroot" ] || fail "STORE_UPLOAD_ROOT ($zroot) does not exist: make it, empty, before this script runs"
[ -z "$(find "$zroot" -mindepth 1 -print -quit 2>/dev/null)" ] || fail "STORE_UPLOAD_ROOT ($zroot) is not empty: make it, empty, before this script runs"

work=$(mktemp -d) || fail "no temporary folder"
trap 'rm -rf "$work"' EXIT
chmod 700 "$work" 2>/dev/null || true
masks=$work/masks; : > "$masks"

PYLIB=$(cat <<'PY'
import hashlib, json, os, re, sys, zipfile
from urllib.parse import urlsplit

# On Windows Python writes "\r\n" for "\n" and reads with the code page: neither may reach bash or a file it reads
sys.stdout.reconfigure(encoding="utf-8", errors="replace", newline="\n")
sys.stderr.reconfigure(encoding="utf-8", errors="replace", newline="\n")
sys.stdin.reconfigure(encoding="utf-8", errors="replace")

def bail(code, msg):
    sys.stderr.write(msg + "\n"); sys.exit(code)

def kget(d, name):
    for k, v in d.items():
        if str(k).lower() == name:
            return k, v
    return None, None

def load(path):
    text = open(path, encoding="utf-8-sig", errors="replace").read()
    m = re.search(r"^[ \t]*([\[{])", text, re.M)
    if not m:
        bail(3, "it printed no JSON")
    try:
        obj, _ = json.JSONDecoder().raw_decode(text[m.start(1):])
    except ValueError:
        bail(3, "what it printed is not JSON")
    if not isinstance(obj, dict):
        bail(3, "what it printed is not a submission (not an object)")
    return obj

def draft(path):
    obj = load(path)
    _, i = kget(obj, "id")
    if not isinstance(i, str) or not i:
        bail(3, "what it printed has no Id: not a submission")
    return obj

def listings(obj):
    k, ls = kget(obj, "listings")
    if not isinstance(ls, dict) or not ls:
        bail(4, "the draft has no listing")
    for lang, l in ls.items():
        if not isinstance(l, dict):
            bail(5, "the listing '%s' is not an object" % lang)
        bk, b = kget(l, "baselisting")
        if not isinstance(b, dict):
            bail(5, "the listing '%s' has no BaseListing" % lang)
    return ls

def packages(obj):
    k, p = kget(obj, "applicationpackages")
    if not isinstance(p, list) or not p:
        bail(6, "the draft has no package in ApplicationPackages")
    return p

def dump(obj):
    return json.dumps(obj, ensure_ascii=True, indent=2)

def manifest(path):
    # review 405: the manifest holds only language codes, never a path -
    # on Windows, a path written into a file's own content (rather than
    # given to Python as an argument) reaches native Python unconverted,
    # and Windows has no /tmp. `path` is this script's own argument, so
    # MSYS has already converted it; the rendered file beside it is
    # named the one way bash itself names it, derived here the same way.
    m = {}
    if os.path.exists(path):
        base = os.path.dirname(path)
        for line in open(path, encoding="utf-8"):
            lang = line.rstrip("\n")
            if not lang:
                continue
            m[lang.lower()] = os.path.join(base, "notes-%s.txt" % lang)
    return m

mode = sys.argv[1]
if mode == "object":              # RAW OUT MASKS: the draft, validated; its upload URL is put on the mask list
    obj = draft(sys.argv[2])
    open(sys.argv[3], "w", encoding="ascii", newline="\n").write(dump(obj))
    _, u = kget(obj, "fileuploadurl")
    if isinstance(u, str) and u:
        vals = [u] + [q.partition("=")[2] for q in urlsplit(u).query.split("&") if len(q.partition("=")[2]) >= 4]
        with open(sys.argv[4], "a", encoding="utf-8", newline="\n") as f:
            for v in vals:
                f.write(v.replace("\n", " ") + "\n")
elif mode == "id":
    d = draft(sys.argv[2]); print(kget(d, "id")[1])
elif mode == "start":             # OBJ: what has to be true before anything is written
    obj = draft(sys.argv[2]); listings(obj); packages(obj)
elif mode == "render":            # TEMPLATE OUT VERSION URLFILE: {version}/{url} filled in, verbatim text out
    tpl = open(sys.argv[2], encoding="utf-8").read()
    if tpl.endswith("\n"):        # the tracked template's own trailing newline is not part of the text (review 402 finding 9)
        tpl = tpl[:-1]
    ver = sys.argv[4]
    url_ = open(sys.argv[5], encoding="utf-8").read()
    open(sys.argv[3], "w", encoding="utf-8", newline="").write(tpl.replace("{version}", ver).replace("{url}", url_))
elif mode == "notes":             # IN OUT MANIFEST: ReleaseNotes set per listing language, nothing else
    obj = draft(sys.argv[2]); man = manifest(sys.argv[4])
    ls = listings(obj); packages(obj)
    for lang, l in ls.items():
        tplpath = man.get(lang.lower())
        if tplpath is None:
            bail(13, "the listing language '%s' has no release-notes template on disk" % lang)
        text = open(tplpath, encoding="utf-8", newline="").read()
        bk, b = kget(l, "baselisting")
        rk, _ = kget(b, "releasenotes")
        b[rk or "ReleaseNotes"] = text
    open(sys.argv[3], "w", encoding="ascii", newline="\n").write(dump(obj))
elif mode == "compare":           # BEFORE AFTER MANIFEST
    a = draft(sys.argv[2]); b = draft(sys.argv[3]); man = manifest(sys.argv[4])
    if kget(a, "id")[1] != kget(b, "id")[1]:
        bail(7, "the Id of the draft changed (%s, then %s)" % (kget(a, "id")[1], kget(b, "id")[1]))
    la = listings(a); lb = listings(b)
    if set(la) != set(lb):
        bail(8, "the listings changed: %s, then %s" % (sorted(la), sorted(lb)))
    for lang, l in lb.items():
        n = kget(kget(l, "baselisting")[1], "releasenotes")[1]
        tplpath = man.get(lang.lower())
        want = open(tplpath, encoding="utf-8", newline="").read() if tplpath else None
        if n != want:
            bail(9, "the listing '%s' does not read its own text (it reads %r)" % (lang, n if isinstance(n, str) and len(n) < 200 else type(n).__name__))
    if packages(a) != packages(b):
        bail(10, "ApplicationPackages is not as it was before the update")
elif mode == "upload":            # OBJ URLFILE: the address to send the zip to, written only to the file
    obj = draft(sys.argv[2])
    _, u = kget(obj, "fileuploadurl")
    if not isinstance(u, str) or not re.fullmatch(r"https://[^\s\"\\]+", u):
        bail(11, "the draft has no https FileUploadUrl")
    open(sys.argv[3], "w", encoding="ascii", newline="\n").write(u.replace("+", "%2B"))
    sv = re.search(r"[?&]sv=([0-9]{4}-[0-9]{2}-[0-9]{2})(?:&|$)", u)
    print(sv.group(1) if sv else "")
elif mode == "zip":               # ZIP MSIX: it holds this package, byte for byte, and is small enough for one request
    z, m = sys.argv[2], sys.argv[3]
    if os.path.getsize(z) > 256 * 1024 * 1024:
        bail(12, "Upload.zip is over 256 MiB: the CLI would send it in blocks, which this script does not")
    want = hashlib.sha256(open(m, "rb").read()).hexdigest()
    try:
        zf = zipfile.ZipFile(z)
    except zipfile.BadZipFile:
        bail(12, "Upload.zip is not a zip")
    hits = [n for n in zf.namelist() if os.path.basename(n) == os.path.basename(m)]
    if len(hits) != 1:
        bail(12, "Upload.zip holds %d files named %s, not one" % (len(hits), os.path.basename(m)))
    if hashlib.sha256(zf.read(hits[0])).hexdigest() != want:
        bail(12, "the package in Upload.zip is not the package of this release")
elif mode == "pending":           # RAW: the application's pending submission's Id, or empty if none
    app = load(sys.argv[2])
    if kget(app, "id")[1] in (None, ""):
        bail(3, "it printed no application")
    p = kget(app, "pendingapplicationsubmission")[1]
    if isinstance(p, dict) and p:
        print(kget(p, "id")[1])
elif mode == "pending_is":        # RAW ID: the application's pending submission is ID
    app = load(sys.argv[2])
    if kget(app, "id")[1] in (None, ""):
        bail(3, "it printed no application")
    p = kget(app, "pendingapplicationsubmission")[1]
    if not isinstance(p, dict) or not p:
        bail(4, "no submission is pending")
    if str(kget(p, "id")[1]) != sys.argv[3]:
        bail(5, "the pending submission is %s, not %s" % (kget(p, "id")[1], sys.argv[3]))
elif mode == "status":            # OBJ: 0 past CommitStarted, 10 still starting, 11 failed, 12 unknown
    obj = draft(sys.argv[2])
    st = kget(obj, "status")[1]
    sd = kget(obj, "statusdetails")[1]
    errs = kget(sd, "errors")[1] if isinstance(sd, dict) else None
    print(st if isinstance(st, str) else "(none)")
    if isinstance(errs, list) and errs:
        for e in errs[:5]:
            c = kget(e, "code")[1] if isinstance(e, dict) else e
            d = kget(e, "details")[1] if isinstance(e, dict) else ""
            print("  error: %s %s" % (c, str(d)[:300]))
        sys.exit(11)
    if not isinstance(st, str):
        sys.exit(12)
    if st in ("CommitStarted", "PendingCommit"):
        sys.exit(10)
    if st.endswith("Failed") or st in ("Canceled", "None"):
        sys.exit(11)
    if st in ("PreProcessing", "Certification", "Release", "PendingPublication", "Publishing", "Published"):
        sys.exit(0)
    sys.exit(12)
elif mode == "submission_status":  # RAW ID: 0 if ID's own Status is PendingCommit, 1 otherwise
    obj = load(sys.argv[2])
    st = kget(obj, "status")[1]
    sys.exit(0 if isinstance(st, str) and st.lower() == "pendingcommit" else 1)
elif mode == "redact":            # MASKS, stdin to stdout
    vals = sorted({l.rstrip("\n") for l in open(sys.argv[2], encoding="utf-8")} - {""}, key=len, reverse=True) if os.path.exists(sys.argv[2]) else []
    t = sys.stdin.read()
    for v in vals:
        t = t.replace(v, "***").replace(v.replace("+", "%2B"), "***")
    sys.stdout.write(t)
PY
)
py_() { "$py" -I -c "$PYLIB" "$@"; }

# What the CLI said on stderr, with every secret value taken out.
show() { echo "::group::what msstore said" >&2; sed 's/\r$//' "$1" | py_ redact "$masks" >&2; echo "::endgroup::" >&2; }
# The mask list goes to the runner before anything else is printed.
mask() {
  [ "${GITHUB_ACTIONS:-}" = true ] || return 0
  while IFS= read -r v; do [ -n "$v" ] && printf '::add-mask::%s\n' "$v"; done < "$masks"
}
why() { sed 's/\r$//' "$work/why" | py_ redact "$masks"; }

# draft_into OUT: one `submission get`, the draft validated into OUT
draft_into() {
  "$msstore" submission get "$id_app" > "$work/raw" 2> "$work/err"; local rc=$?
  if [ $rc -ne 0 ]; then show "$work/err"; fail "msstore submission get was refused ($rc)"; fi
  py_ object "$work/raw" "$1" "$masks" 2> "$work/why" || fail "msstore submission get: $(why)"
  mask
}
# the pending submission of the application is the draft we hold
pending_is() {
  "$msstore" apps get "$id_app" > "$work/raw" 2> "$work/err"; local rc=$?
  if [ $rc -ne 0 ]; then show "$work/err"; fail "msstore apps get was refused ($rc)"; fi
  py_ pending_is "$work/raw" "$1" 2> "$work/why" || fail "the draft is not the pending submission: $(why)"
}

# 0. a submission already pending, before this run writes anything
"$msstore" apps get "$id_app" > "$work/raw0" 2> "$work/err0"; rc=$?
if [ $rc -ne 0 ]; then show "$work/err0"; fail "msstore apps get was refused ($rc)"; fi
pending_id=$(py_ pending "$work/raw0" 2> "$work/why") || fail "msstore apps get: $(why)"
if [ -n "$pending_id" ]; then
  if [ "$attempt" = "1" ]; then
    refuse_pending "a submission ($pending_id) is already pending on run attempt 1"
  fi
  "$msstore" submission get "$id_app" > "$work/raw0b" 2> "$work/err0b"; rc=$?
  if [ $rc -ne 0 ]; then show "$work/err0b"; fail "msstore submission get was refused ($rc)"; fi
  got_id=$(py_ id "$work/raw0b" 2> "$work/why") || fail "msstore submission get: $(why)"
  if [ "$got_id" != "$pending_id" ]; then
    refuse_pending "submission get on $id_app answered Id $got_id, not the pending $pending_id"
  fi
  if py_ submission_status "$work/raw0b"; then
    echo "Submission $pending_id is pending as PendingCommit: our own earlier attempt's draft, replacing it."
  else
    refuse_pending "a submission ($pending_id) is pending with a status other than PendingCommit, on run attempt $attempt"
  fi
fi

# 1. the CLI creates the draft with our package, uploads it, and stops
"$msstore" publish "$msix" -id "$id_app" --noCommit > "$work/pub.out" 2> "$work/pub.err"; rc=$?
if [ $rc -ne 0 ]; then show "$work/pub.err"; fail "msstore publish --noCommit was refused ($rc)"; fi
echo "Published, not yet committed."

# 2. the CLI's own zip under STORE_UPLOAD_ROOT (already checked, above,
# to exist and be empty before step 1 ran), and the templates for
# whatever languages exist on disk
zips=()
while IFS= read -r z; do zips+=("$z"); done < <(find "$zroot/MSStore/TempUpload" -mindepth 2 -maxdepth 2 -type f -name Upload.zip 2>/dev/null)
[ ${#zips[@]} -eq 1 ] || fail "found ${#zips[@]} Upload.zip files under $zroot/MSStore/TempUpload, not one: the CLI's own zip is the one to upload"
zip=${zips[0]}
py_ zip "$zip" "$msix" 2> "$work/why" || fail "$(why)"

notes_manifest=$work/notes-manifest; : > "$notes_manifest"
glob=${TEMPLATE_GLOB:-packaging/windows/store-listing/*/release-notes.txt}
printf '%s' "$url" > "$work/url-text"
for tpl in $glob; do
  [ -f "$tpl" ] || continue
  lang=$(basename "$(dirname "$tpl")")
  rendered="$work/notes-$lang.txt"
  py_ render "$tpl" "$rendered" "$version" "$work/url-text" 2> "$work/why" || fail "rendering $tpl: $(why)"
  printf '%s\n' "$lang" >> "$notes_manifest"
done
[ -s "$notes_manifest" ] || fail "no release-notes.txt template matched $glob"

# 3. `submission get` reads the draft; the Id and the package are recorded
draft_into "$work/before"
id=$(py_ id "$work/before") || fail "no Id"
py_ start "$work/before" 2> "$work/why" || fail "the draft cannot take the notes: $(why)"
pending_is "$id"
echo "The draft is submission $id, the pending one, with its package."

# 4. the text in every listing, written back, one template per language
py_ notes "$work/before" "$work/new" "$notes_manifest" 2> "$work/why" || fail "$(why)"
"$msstore" submission update "$id_app" - < "$work/new" > "$work/raw" 2> "$work/err"; rc=$?
if [ $rc -ne 0 ]; then show "$work/err"; fail "msstore submission update was refused ($rc)"; fi

# 5. read back
draft_into "$work/after"
py_ compare "$work/before" "$work/after" "$notes_manifest" 2> "$work/why" || fail "the update is not as it was written: $(why)"
echo "Read back: every listing reads its own text, the Id and the packages are as they were."

# 6. the CLI's own zip, again
sv=$(py_ upload "$work/after" "$work/url" 2> "$work/why") || fail "$(why)"
hdr=(--silent --show-error --proto '=https' --proto-redir '=https' --retry 3 --max-time 1800
     --output /dev/null --write-out '%{http_code}' -T "$zip" -K -)
cfg=$(printf 'url = "%s"\nrequest = "PUT"\nheader = "x-ms-blob-type: BlockBlob"\nheader = "Content-Type: application/zip"\nheader = "Expect:"\n' "$(cat "$work/url")")
[ -z "$sv" ] || cfg="$cfg"$'\n'"header = \"x-ms-version: $sv\""
code=$(printf '%s\n' "$cfg" | "$curl" "${hdr[@]}" 2> "$work/err"); rc=$?
if [ $rc -ne 0 ]; then show "$work/err"; fail "the upload of Upload.zip failed (curl $rc)"; fi
[ "$code" = 201 ] || fail "the upload of Upload.zip was answered $code, not 201"
echo "Upload.zip uploaded again, after the notes."

# 7. the commit, last. PHASE becomes "committing" before the call: a
# refusal from here on is not known to be safe to retry (review 402
# finding 6).
pending_is "$id"
PHASE=committing
"$msstore" submission publish "$id_app" > "$work/raw" 2> "$work/err"; rc=$?
if [ $rc -ne 0 ]; then show "$work/err"; fail "msstore submission publish (the commit) was refused ($rc)"; fi
PHASE=late
echo "Committed."

# 8. until the Store is past CommitStarted
deadline=$((SECONDS + ${STORE_POLL_SECONDS:-900}))
while :; do
  draft_into "$work/now"
  [ "$(py_ id "$work/now")" = "$id" ] || fail "the submission the Store shows is no longer $id"
  st=$(py_ status "$work/now"); rc=$?
  echo "Status after the commit: $(printf '%s' "$st" | head -n1)"
  case $rc in
    0) echo "The Store is past CommitStarted: the submission is in."; say_phase committed; exit 0 ;;
    10) ;;
    11) fail "the Store reports a failure: $(printf '%s' "$st" | tr '\n' ' ')" ;;
    *) fail "the Store reports a status this script does not know: $(printf '%s' "$st" | head -n1)" ;;
  esac
  [ "$SECONDS" -lt "$deadline" ] || fail "the status is still CommitStarted after ${STORE_POLL_SECONDS:-900} s"
  sleep "${STORE_POLL_DELAY:-30}"
done
