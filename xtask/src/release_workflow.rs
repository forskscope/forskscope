//! RFC-105 §6 / RFC-081 (handoff 161, F277): `cargo xtask release-workflow`
//! — verifies the structural rules `release.yml`'s Microsoft Store jobs
//! (`store-check`, `store-submit`) and its `aur-publish` job must hold,
//! since nothing proves them on a real run before the first tag (no CI
//! run of this task's own may name the `microsoft-store`/`aur-publish`
//! environments). A plain text search, not a YAML parser — the same call
//! `rfc_sync.rs` and `metainfo_release.rs` make for their own
//! structured-but-simple inputs (DEC-005).
//!
//! Every violation found is reported, not just the first. `check()` is
//! the pure function a test calls against a string, so a mutation test
//! can assert each rule is caught without re-reading a file from disk.
//! `check_aur_publish_file()` is the same shape for `aur-publish.yml`
//! itself, which `release.yml`'s `aur-publish` job calls.

use std::fs;
use std::path::Path;
use std::process;

const RELEASE_WORKFLOW_RELATIVE_PATH: &str = ".github/workflows/release.yml";
const WORKFLOWS_RELATIVE_DIR: &str = ".github/workflows";
const STORE_JOBS: [&str; 2] = ["store-check", "store-submit"];
const EXPECTED_IF: &str = "if: ${{ vars.STORE_PUBLISH == 'true' && github.event_name == 'push' && github.ref_type == 'tag' }}";
const EXPECTED_SUBMIT_NEEDS: &str = "needs: [preflight, store, store-check, release]";

const AUR_JOB: &str = "aur-publish";
const EXPECTED_AUR_NEEDS: &str = "needs: release";
const EXPECTED_AUR_IF: &str = "if: ${{ github.event_name == 'push' && github.ref_type == 'tag' }}";
const EXPECTED_AUR_USES: &str = "uses: ./.github/workflows/aur-publish.yml";

const AUR_PUBLISH_FILE: &str = "aur-publish.yml";
const AUR_PUBLISH_JOB: &str = "publish";
const EXPECTED_AUR_PUBLISH_ENV: &str = "environment: aur-publish";

pub fn run(root: &Path) {
    let path = root.join(RELEASE_WORKFLOW_RELATIVE_PATH);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut violations = check(&text);

    let workflows_dir = root.join(WORKFLOWS_RELATIVE_DIR);
    let entries = fs::read_dir(&workflows_dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", workflows_dir.display()));
    let mut others = Vec::new();
    for entry in entries {
        let entry = entry.unwrap_or_else(|e| panic!("cannot read a directory entry: {e}"));
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        if p.file_name().and_then(|n| n.to_str()) == Some("release.yml") {
            continue;
        }
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let content =
            fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()));
        others.push((name, content));
    }
    let other_refs: Vec<(&str, &str)> = others
        .iter()
        .map(|(n, c)| (n.as_str(), c.as_str()))
        .collect();
    violations.extend(check_other_workflows(&other_refs));

    match others.iter().find(|(n, _)| n.as_str() == AUR_PUBLISH_FILE) {
        Some((_, content)) => violations.extend(check_aur_publish_file(content)),
        None => violations.push(format!(
            "{AUR_PUBLISH_FILE} was not found in {WORKFLOWS_RELATIVE_DIR}"
        )),
    }

    if !violations.is_empty() {
        for v in &violations {
            eprintln!("::error::release-workflow: {v}");
        }
        eprintln!(
            "::error::release-workflow: {} RFC-105 §6 / RFC-081 rule(s) violated",
            violations.len(),
        );
        process::exit(1);
    }
    println!("release-workflow: every RFC-105 §6 / RFC-081 structural rule holds");
}

/// RFC-105 §6 (review 402 finding 3): `microsoft-store` is named only
/// inside `release.yml`'s own two Store jobs - never in any other
/// `.github/workflows/*.yml` file. `files` is `(file name, content)` for
/// every such file, so a test can mutate one pure string without
/// touching disk.
/// RFC-081 (handoff 161, F277): `aur-publish.yml`'s own `publish` job
/// keeps `environment: aur-publish` - the actual credential boundary
/// (the secret is available only to a job that references it) - and
/// nothing in the file uses `secrets: inherit`, which would bypass that
/// boundary by handing every secret the caller holds to this workflow.
pub fn check_aur_publish_file(content: &str) -> Vec<String> {
    let mut v = Vec::new();
    let lines: Vec<&str> = content.lines().collect();
    let jobs = find_jobs(&lines);
    match jobs.iter().find(|j| j.name == AUR_PUBLISH_JOB) {
        Some(job) => {
            let block = job_text(&lines, job);
            let steps_at = block.find("\n  steps:").unwrap_or(block.len());
            let job_level = &block[..steps_at];
            if !job_level
                .lines()
                .any(|l| l.trim() == EXPECTED_AUR_PUBLISH_ENV)
            {
                v.push(format!(
                    "{AUR_PUBLISH_FILE}'s '{AUR_PUBLISH_JOB}' job has no `{EXPECTED_AUR_PUBLISH_ENV}`"
                ));
            }
        }
        None => v.push(format!(
            "{AUR_PUBLISH_FILE} has no job named '{AUR_PUBLISH_JOB}'"
        )),
    }
    if without_comment_lines(content).contains("secrets: inherit") {
        v.push(format!("{AUR_PUBLISH_FILE} uses `secrets: inherit`"));
    }
    v
}

pub fn check_other_workflows(files: &[(&str, &str)]) -> Vec<String> {
    let mut v = Vec::new();
    for (name, content) in files {
        if without_comment_lines(content).contains("microsoft-store") {
            v.push(format!(
                "{name} names microsoft-store - only release.yml's two Store jobs may"
            ));
        }
    }
    v
}

/// A job's line range within `lines`: `[header, body_end)`. `header` is
/// the index of the `  name:` line itself; `body_end` excludes any
/// trailing blank/comment-only lines that visually belong to the *next*
/// job (a banner comment immediately above a job header describes that
/// job, not the one before it).
struct Job {
    name: String,
    header: usize,
    body_end: usize,
}

fn is_comment_or_blank(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with('#')
}

/// `text` with every full comment line (trimmed content starting with
/// `#`) dropped. A line's own trailing comment (e.g. the required `# v7`
/// after a pin) is left alone — only a *whole* comment line is prose,
/// never a rule this file needs to see through.
fn without_comment_lines(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn find_jobs(lines: &[&str]) -> Vec<Job> {
    let mut headers = Vec::new();
    let mut in_jobs = false;
    for (i, line) in lines.iter().enumerate() {
        if line.trim_end() == "jobs:" {
            in_jobs = true;
            continue;
        }
        if !in_jobs {
            continue;
        }
        let Some(rest) = line.strip_prefix("  ") else {
            continue;
        };
        if rest.starts_with(' ') || rest.starts_with('#') {
            continue;
        }
        if let Some(name) = rest.strip_suffix(':')
            && !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            headers.push((name.to_string(), i));
        }
    }
    let mut jobs = Vec::new();
    for (idx, (name, header)) in headers.iter().enumerate() {
        let next_header = headers.get(idx + 1).map(|(_, l)| *l).unwrap_or(lines.len());
        let mut body_end = next_header;
        while body_end > *header + 1 && is_comment_or_blank(lines[body_end - 1]) {
            body_end -= 1;
        }
        jobs.push(Job {
            name: name.clone(),
            header: *header,
            body_end,
        });
    }
    jobs
}

fn job_text(lines: &[&str], job: &Job) -> String {
    lines[job.header..job.body_end].join("\n")
}

pub fn check(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let jobs = find_jobs(&lines);

    for name in STORE_JOBS {
        let Some(job) = jobs.iter().find(|j| j.name == name) else {
            v.push(format!("no job named '{name}' was found"));
            continue;
        };
        let block = job_text(&lines, job);
        let steps_at = block.find("\n  steps:").unwrap_or(block.len());
        let job_level = &block[..steps_at];

        // Rule: the exact tag-only / STORE_PUBLISH gate, at job level.
        if !job_level.lines().any(|l| l.trim() == EXPECTED_IF) {
            v.push(format!("job '{name}' has no job-level `{EXPECTED_IF}`"));
        }

        // Rule: windows-latest, with the microsoft-store environment.
        if !job_level
            .lines()
            .any(|l| l.trim() == "runs-on: windows-latest")
        {
            v.push(format!("job '{name}' does not run on windows-latest"));
        }
        if !job_level
            .lines()
            .any(|l| l.trim() == "environment: microsoft-store")
        {
            v.push(format!(
                "job '{name}' has no `environment: microsoft-store`"
            ));
        }

        // Rule: contents: read only.
        if !block.contains("contents: read") {
            v.push(format!("job '{name}' does not declare `contents: read`"));
        }

        // Rule: every checkout step in this job sets persist-credentials: false.
        for (i, line) in block.lines().enumerate() {
            if line.contains("uses: actions/checkout@") {
                let after: String = block.lines().skip(i).take(6).collect::<Vec<_>>().join("\n");
                if !after.contains("persist-credentials: false") {
                    v.push(format!(
                        "job '{name}' checks out without `persist-credentials: false`"
                    ));
                }
            }
        }

        // Rule: every `uses:` action in this job is pinned to a 40-char SHA,
        // with its version in a trailing comment.
        for line in block.lines() {
            let Some(at) = line.find("uses: ") else {
                continue;
            };
            let rest = &line[at + "uses: ".len()..];
            if rest.starts_with("./") {
                continue; // a reusable workflow in this repo, not a pinned external action
            }
            let Some(sha_pos) = rest.find('@') else {
                v.push(format!(
                    "job '{name}' has an action with no @ pin: '{}'",
                    rest.trim()
                ));
                continue;
            };
            let after_at = &rest[sha_pos + 1..];
            let sha_end = after_at
                .find(|c: char| c.is_whitespace())
                .unwrap_or(after_at.len());
            let sha = &after_at[..sha_end];
            if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
                v.push(format!(
                    "job '{name}' pins an action to '{sha}', not a 40-character SHA"
                ));
            }
            if !after_at.contains('#') {
                v.push(format!(
                    "job '{name}' pins an action to a SHA with no version comment: '{}'",
                    line.trim()
                ));
            }
        }

        // Rule: no secret reaches a `run:` block directly - only through env:.
        for block_text in run_block_texts(&block) {
            if block_text.contains("secrets.") {
                v.push(format!(
                    "job '{name}' has a `run:` block that reads `secrets.` directly, not through `env:`"
                ));
            }
        }

        // Rule: no always() anywhere in this job (nor, by the caller's own
        // file-wide check below, anywhere else in release.yml). A mention
        // in a comment (explaining that this rule holds) is not a use.
        if without_comment_lines(&block).contains("always()") {
            v.push(format!("job '{name}' uses `always()`"));
        }

        // Rule (review 402 finding 2): a Store job calls a script in
        // this repository as `bash packaging/windows/store/<name>.sh` -
        // never by path alone, which depends on the executable bit
        // surviving checkout, and never any other way the rehearsal in
        // store-package.yml wouldn't also exercise.
        for line in without_comment_lines(&block).lines() {
            let candidate = match line.find("run:") {
                Some(i) => line[i + "run:".len()..].trim(),
                None => line.trim(),
            };
            if candidate.contains("packaging/windows/store/")
                && !candidate.starts_with("bash packaging/windows/store/")
            {
                v.push(format!(
                    "job '{name}' calls a Store script without `bash`: '{candidate}'"
                ));
            }
        }

        // Rule (review 402 finding 3): a Store job that calls a script
        // has a checkout of the tag before the first such call - the
        // script run is otherwise not even this tag's own copy.
        let first_script_call = without_comment_lines(&block)
            .lines()
            .position(|l| l.contains("packaging/windows/store/"));
        if let Some(call_idx) = first_script_call {
            let first_checkout = without_comment_lines(&block)
                .lines()
                .position(|l| l.contains("uses: actions/checkout@"));
            if !matches!(first_checkout, Some(checkout_idx) if checkout_idx < call_idx) {
                v.push(format!(
                    "job '{name}' calls a Store script with no checkout of the tag before it"
                ));
            }
        }

        // Rule (review 402 finding 3): exactly one `environment:` line
        // at job level - the `microsoft-store` one already required
        // above, never a second (an approval environment, say).
        if job_level
            .lines()
            .filter(|l| l.trim_start().starts_with("environment:"))
            .count()
            > 1
        {
            v.push(format!(
                "job '{name}' declares more than one `environment:`"
            ));
        }
    }

    // ── RFC-081 (handoff 161, F277): the `aur-publish` job calls
    // aur-publish.yml on every release-tag push, instead of a person
    // dispatching it afterward. ─────────────────────────────────────────
    match jobs.iter().find(|j| j.name == AUR_JOB) {
        Some(job) => {
            let block = job_text(&lines, job);
            let steps_at = block.find("\n  steps:").unwrap_or(block.len());
            let job_level = &block[..steps_at];

            if !job_level.lines().any(|l| l.trim() == EXPECTED_AUR_NEEDS) {
                v.push(format!("job '{AUR_JOB}' has no `{EXPECTED_AUR_NEEDS}`"));
            }
            if !job_level.lines().any(|l| l.trim() == EXPECTED_AUR_IF) {
                v.push(format!(
                    "job '{AUR_JOB}' has no job-level `{EXPECTED_AUR_IF}`"
                ));
            }
            if !job_level.lines().any(|l| l.trim() == EXPECTED_AUR_USES) {
                v.push(format!("job '{AUR_JOB}' has no `{EXPECTED_AUR_USES}`"));
            }
            if !job_level.lines().any(|l| l.trim() == "dry_run: false") {
                v.push(format!("job '{AUR_JOB}' does not pass `dry_run: false`"));
            }
            if !block.contains("contents: read") {
                v.push(format!("job '{AUR_JOB}' does not declare `contents: read`"));
            }
            if without_comment_lines(&block).contains("secrets: inherit") {
                v.push(format!("job '{AUR_JOB}' uses `secrets: inherit`"));
            }
        }
        None => v.push(format!("no job named '{AUR_JOB}' was found")),
    }

    // Rule (review 402 finding 3): no job in this file exists only to
    // approve the Store jobs - RFC-105's three gates (the repository
    // variable, the environment's own deployment rule, this file's own
    // structure, kept by this very check) are the whole approval; a job
    // named like `approve*` would be a fourth, undocumented one.
    for job in &jobs {
        if job.name.to_ascii_lowercase().starts_with("approve") {
            v.push(format!(
                "job '{}' looks like an approval gate - not part of RFC-105's design",
                job.name
            ));
        }
    }

    // Rule: store-check runs nothing but the presence check, sign-in and
    // the one read of the application - never a submission command.
    if let Some(job) = jobs.iter().find(|j| j.name == "store-check") {
        let block = job_text(&lines, job);
        for forbidden in ["submission", "publish \"$msix\"", " publish "] {
            if block.contains(forbidden) {
                v.push(format!(
                    "store-check's steps mention '{forbidden}' - it may only check presence, sign in, and read the application"
                ));
            }
        }
    }

    // Rule: store-submit's needs chain is exactly preflight, store,
    // store-check, release - unchanged order, nothing dropped or added.
    if let Some(job) = jobs.iter().find(|j| j.name == "store-submit") {
        let block = job_text(&lines, job);
        let steps_at = block.find("\n  steps:").unwrap_or(block.len());
        if !block[..steps_at]
            .lines()
            .any(|l| l.trim() == EXPECTED_SUBMIT_NEEDS)
        {
            v.push(format!(
                "store-submit's `needs:` is not exactly `{EXPECTED_SUBMIT_NEEDS}`"
            ));
        }
    }

    // Rule: no other job in this file names the microsoft-store
    // environment - a precise line match, not a prose word search, so a
    // comment mentioning the environment by name elsewhere is not itself
    // a violation.
    for (i, line) in lines.iter().enumerate() {
        if line.trim() == "environment: microsoft-store" {
            let owner = jobs
                .iter()
                .find(|j| i >= j.header && i < j.body_end)
                .map(|j| j.name.as_str());
            if !matches!(owner, Some(n) if STORE_JOBS.contains(&n)) {
                v.push(format!(
                    "line {} names the microsoft-store environment outside store-check/store-submit",
                    i + 1
                ));
            }
        }
    }

    let text_without_comments = without_comment_lines(text);

    // Rule: no workflow_dispatch trigger was added to release.yml - the
    // tag-only trigger is this workflow's own half of the environment's
    // tag-only deployment rule.
    if text_without_comments.contains("workflow_dispatch") {
        v.push("release.yml has a `workflow_dispatch` trigger - it must stay tag-push only".into());
    }

    // Rule: no `always()` anywhere in the whole file, not only in the two
    // new jobs - the per-job check above is a subset of this one.
    if text_without_comments.contains("always()") {
        v.push("release.yml uses `always()` somewhere".into());
    }

    v
}

/// The text of every `run:` block in `block`, both the one-line
/// (`run: cmd`) and block-scalar (`run: |` … indented lines) forms.
fn run_block_texts(block: &str) -> Vec<String> {
    let lines: Vec<&str> = block.lines().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let Some(indent_end) = line.find("run:") else {
            i += 1;
            continue;
        };
        let indent = &line[..indent_end];
        if !line[..indent_end].chars().all(|c| c == ' ') {
            i += 1;
            continue;
        }
        let after = line[indent_end + "run:".len()..].trim();
        if after == "|" || after == ">" || after.is_empty() {
            let mut body = Vec::new();
            let mut j = i + 1;
            while j < lines.len()
                && (lines[j].starts_with(&format!("{indent} ")) || lines[j].trim().is_empty())
            {
                body.push(lines[j]);
                j += 1;
            }
            out.push(body.join("\n"));
            i = j;
        } else {
            out.push(after.to_string());
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good_fixture() -> String {
        format!(
            "jobs:\n\
             \x20 preflight:\n\
             \x20   runs-on: ubuntu-latest\n\
             \x20   steps:\n\
             \x20     - run: echo hi\n\
             \n\
             \x20 store:\n\
             \x20   needs: preflight\n\
             \x20   uses: ./.github/workflows/store-package.yml\n\
             \n\
             \x20 store-check:\n\
             \x20   name: Microsoft Store pre-flight\n\
             \x20   needs: preflight\n\
             \x20   {EXPECTED_IF}\n\
             \x20   runs-on: windows-latest\n\
             \x20   environment: microsoft-store\n\
             \x20   permissions:\n\
             \x20     contents: read\n\
             \x20   steps:\n\
             \x20     - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7\n\
             \x20       with:\n\
             \x20         persist-credentials: false\n\
             \x20     - name: credentials\n\
             \x20       env:\n\
             \x20         AZURE_AD_APPLICATION_SECRET: ${{{{ secrets.AZURE_AD_APPLICATION_SECRET }}}}\n\
             \x20       run: bash packaging/windows/store/store-check.sh credentials\n\
             \n\
             \x20 store-submit:\n\
             \x20   name: Microsoft Store submission\n\
             \x20   {EXPECTED_SUBMIT_NEEDS}\n\
             \x20   {EXPECTED_IF}\n\
             \x20   runs-on: windows-latest\n\
             \x20   environment: microsoft-store\n\
             \x20   permissions:\n\
             \x20     contents: read\n\
             \x20   steps:\n\
             \x20     - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7\n\
             \x20       with:\n\
             \x20         persist-credentials: false\n\
             \x20     - name: submit\n\
             \x20       env:\n\
             \x20         STORE_PRODUCT_ID: ${{{{ secrets.STORE_PRODUCT_ID }}}}\n\
             \x20       run: bash packaging/windows/store/store-submit.sh a b\n\
             \n\
             \x20 release:\n\
             \x20   runs-on: ubuntu-latest\n\
             \x20   needs: [linux, macos, windows]\n\
             \x20   steps:\n\
             \x20     - run: echo bye\n\
             \n\
             \x20 aur-publish:\n\
             \x20   name: Publish to the AUR\n\
             \x20   {EXPECTED_AUR_NEEDS}\n\
             \x20   {EXPECTED_AUR_IF}\n\
             \x20   permissions:\n\
             \x20     contents: read\n\
             \x20   {EXPECTED_AUR_USES}\n\
             \x20   with:\n\
             \x20     tag: ${{{{ github.ref_name }}}}\n\
             \x20     dry_run: false\n"
        )
    }

    fn aur_publish_good_fixture() -> String {
        "jobs:\n\
         \x20 validate:\n\
         \x20   runs-on: ubuntu-latest\n\
         \x20   steps:\n\
         \x20     - run: echo hi\n\
         \n\
         \x20 publish:\n\
         \x20   needs: validate\n\
         \x20   environment: aur-publish\n\
         \x20   steps:\n\
         \x20     - run: echo bye\n"
            .to_string()
    }

    #[test]
    fn the_good_fixture_has_no_violations() {
        let violations = check(&good_fixture());
        assert!(violations.is_empty(), "{violations:#?}");
    }

    macro_rules! mutation_test {
        ($name:ident, $from:expr, $to:expr, $expect_substr:expr) => {
            #[test]
            fn $name() {
                let before = good_fixture();
                let after = before.replacen($from, $to, 1);
                assert_ne!(before, after, "the mutation did not change the fixture");
                let violations = check(&after);
                assert!(
                    violations.iter().any(|v| v.contains($expect_substr)),
                    "mutation not caught: {violations:#?}"
                );
            }
        };
    }

    mutation_test!(
        missing_store_publish_gate_is_caught,
        &format!(
            "    {EXPECTED_IF}\n    runs-on: windows-latest\n    environment: microsoft-store\n    permissions:\n      contents: read\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7\n        with:\n          persist-credentials: false\n      - name: credentials\n        env:\n          AZURE_AD_APPLICATION_SECRET: ${{{{ secrets.AZURE_AD_APPLICATION_SECRET }}}}\n        run: bash packaging/windows/store/store-check.sh credentials\n"
        ),
        "    runs-on: windows-latest\n    environment: microsoft-store\n    permissions:\n      contents: read\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7\n        with:\n          persist-credentials: false\n      - name: credentials\n        env:\n          AZURE_AD_APPLICATION_SECRET: ${{ secrets.AZURE_AD_APPLICATION_SECRET }}\n        run: bash packaging/windows/store/store-check.sh credentials\n",
        "job-level"
    );

    mutation_test!(
        wrong_submit_needs_is_caught,
        EXPECTED_SUBMIT_NEEDS,
        "needs: preflight",
        "needs:"
    );

    mutation_test!(
        unpinned_action_is_caught,
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7",
        "actions/checkout@v7",
        "not a 40-character SHA"
    );

    mutation_test!(
        pin_with_no_version_comment_is_caught,
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7",
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
        "no version comment"
    );

    mutation_test!(
        checkout_without_persist_credentials_false_is_caught,
        "persist-credentials: false",
        "persist-credentials: true",
        "without `persist-credentials: false`"
    );

    mutation_test!(
        secret_read_directly_in_run_is_caught,
        "run: bash packaging/windows/store/store-check.sh credentials",
        "run: echo ${{ secrets.AZURE_AD_APPLICATION_SECRET }}",
        "reads `secrets.` directly"
    );

    mutation_test!(
        always_in_a_store_job_is_caught,
        "- name: submit",
        "- if: always()\n       name: submit",
        "uses `always()`"
    );

    mutation_test!(
        store_check_running_a_submission_command_is_caught,
        "run: bash packaging/windows/store/store-check.sh credentials",
        "run: bash packaging/windows/store/store-submit.sh submission x",
        "it may only check presence"
    );

    mutation_test!(
        store_script_called_without_bash_is_caught,
        "run: bash packaging/windows/store/store-check.sh credentials",
        "run: packaging/windows/store/store-check.sh credentials",
        "without `bash`"
    );

    mutation_test!(
        extra_environment_on_a_store_job_is_caught,
        "environment: microsoft-store",
        "environment: microsoft-store\n     environment: another-one",
        "more than one `environment:`"
    );

    mutation_test!(
        approval_job_is_caught,
        "- run: echo bye\n",
        "- run: echo bye\n\n  approve-store:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo ok\n",
        "approval gate"
    );

    #[test]
    fn store_job_with_no_checkout_before_script_call_is_caught() {
        // Move store-check's own checkout step (3 lines: uses:, with:,
        // persist-credentials:) from before its first script call to
        // after it, using the fixture's own lines - no hand-typed
        // indentation to get wrong.
        let fixture = good_fixture();
        let mut lines: Vec<String> = fixture.lines().map(str::to_string).collect();
        let checkout_at = lines
            .iter()
            .position(|l| l.contains("uses: actions/checkout@"))
            .expect("fixture has a checkout step");
        let checkout_block: Vec<String> = lines.drain(checkout_at..checkout_at + 3).collect();
        let call_at = lines
            .iter()
            .position(|l| l.contains("store-check.sh credentials"))
            .expect("fixture calls store-check.sh credentials");
        for (offset, line) in checkout_block.into_iter().enumerate() {
            lines.insert(call_at + 1 + offset, line);
        }
        let after = lines.join("\n") + "\n";
        assert_ne!(fixture, after);
        let violations = check(&after);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("no checkout of the tag before it")),
            "{violations:#?}"
        );
    }

    #[test]
    fn microsoft_store_named_in_another_workflow_file_is_caught() {
        let violations = check_other_workflows(&[(
            "ci.yml",
            "jobs:\n  build:\n    environment: microsoft-store\n",
        )]);
        assert!(violations.iter().any(|v| v.contains("ci.yml")));
    }

    #[test]
    fn microsoft_store_in_a_comment_elsewhere_is_not_caught() {
        let violations = check_other_workflows(&[(
            "ci.yml",
            "jobs:\n  build:\n    # mentions microsoft-store only in prose\n    runs-on: ubuntu-latest\n",
        )]);
        assert!(violations.is_empty(), "{violations:#?}");
    }

    #[test]
    fn file_wide_always_outside_any_store_job_is_caught() {
        // A per-job test doesn't prove the file-wide check (review 402
        // finding 3): put `always()` in the unrelated `release` job,
        // never inside store-check/store-submit.
        let fixture = good_fixture();
        let after = fixture.replacen(
            "- run: echo bye\n",
            "- if: always()\n         run: echo bye\n",
            1,
        );
        assert_ne!(fixture, after);
        let violations = check(&after);
        assert!(
            violations
                .iter()
                .any(|v| v == "release.yml uses `always()` somewhere"),
            "{violations:#?}"
        );
        assert!(
            !violations
                .iter()
                .any(|v| v.contains("job '") && v.contains("uses `always()`")),
            "a per-job message fired too, which isn't what this test means to prove: {violations:#?}"
        );
    }

    mutation_test!(
        environment_named_on_another_job_is_caught,
        "    needs: preflight\n    uses: ./.github/workflows/store-package.yml\n",
        "    needs: preflight\n    environment: microsoft-store\n    uses: ./.github/workflows/store-package.yml\n",
        "outside store-check/store-submit"
    );

    mutation_test!(
        workflow_dispatch_added_is_caught,
        "jobs:",
        "on:\n  workflow_dispatch:\njobs:",
        "workflow_dispatch"
    );

    #[test]
    fn missing_store_check_job_is_caught() {
        let fixture = good_fixture().replace("store-check:", "store-check-renamed:");
        let violations = check(&fixture);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("no job named 'store-check'"))
        );
    }

    // ── RFC-081 (handoff 161, F277): the aur-publish job in release.yml ──

    #[test]
    fn missing_aur_publish_job_is_caught() {
        let fixture = good_fixture().replace("aur-publish:", "aur-publish-renamed:");
        let violations = check(&fixture);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("no job named 'aur-publish'")),
            "{violations:#?}"
        );
    }

    mutation_test!(
        aur_job_wrong_needs_is_caught,
        EXPECTED_AUR_NEEDS,
        "needs: preflight",
        "has no `needs: release`"
    );

    mutation_test!(
        aur_job_missing_tag_if_is_caught,
        EXPECTED_AUR_IF,
        "if: ${{ always() }}",
        "has no job-level"
    );

    mutation_test!(
        aur_job_wrong_uses_is_caught,
        EXPECTED_AUR_USES,
        "uses: ./.github/workflows/store-package.yml",
        "has no `uses: ./.github/workflows/aur-publish.yml`"
    );

    mutation_test!(
        aur_job_missing_dry_run_false_is_caught,
        "    dry_run: false\n",
        "    dry_run: true\n",
        "does not pass `dry_run: false`"
    );

    // Line-based, not a hand-counted whitespace substring: `contents: read`
    // appears (at different indentation) in the Store jobs too, so only
    // the *last* match - the aur-publish job's own, appended last in
    // `good_fixture` - is removed.
    #[test]
    fn aur_job_missing_contents_read_is_caught() {
        let fixture_owned = good_fixture();
        let mut lines: Vec<&str> = fixture_owned.lines().collect();
        let idx = lines
            .iter()
            .rposition(|l| l.trim() == "contents: read")
            .expect("fixture has a 'contents: read' line");
        lines.remove(idx);
        let fixture = lines.join("\n") + "\n";
        assert_ne!(fixture, fixture_owned);
        let violations = check(&fixture);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("job 'aur-publish' does not declare `contents: read`")),
            "{violations:#?}"
        );
    }

    // The check is a plain substring search (`without_comment_lines(&block)
    // .contains(...)`), not a trimmed-line match, so indentation doesn't
    // matter - insert the line right after the job header, found by line
    // index rather than a hand-counted whitespace prefix.
    #[test]
    fn aur_job_secrets_inherit_is_caught() {
        let fixture_owned = good_fixture();
        let mut lines: Vec<&str> = fixture_owned.lines().collect();
        let idx = lines
            .iter()
            .position(|l| l.trim() == "aur-publish:")
            .expect("fixture has an aur-publish job");
        lines.insert(idx + 1, "    secrets: inherit");
        let fixture = lines.join("\n") + "\n";
        assert_ne!(fixture, fixture_owned);
        let violations = check(&fixture);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("job 'aur-publish' uses `secrets: inherit`")),
            "{violations:#?}"
        );
    }

    // ── RFC-081 (handoff 161, F277): aur-publish.yml's own publish job ───

    #[test]
    fn aur_publish_good_fixture_has_no_violations() {
        let violations = check_aur_publish_file(&aur_publish_good_fixture());
        assert!(violations.is_empty(), "{violations:#?}");
    }

    #[test]
    fn aur_publish_missing_publish_job_is_caught() {
        let fixture = aur_publish_good_fixture().replace("publish:", "publish-renamed:");
        let violations = check_aur_publish_file(&fixture);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("no job named 'publish'")),
            "{violations:#?}"
        );
    }

    #[test]
    fn aur_publish_missing_environment_is_caught() {
        let fixture = aur_publish_good_fixture().replace("environment: aur-publish\n", "");
        assert_ne!(fixture, aur_publish_good_fixture());
        let violations = check_aur_publish_file(&fixture);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("has no `environment: aur-publish`")),
            "{violations:#?}"
        );
    }

    #[test]
    fn aur_publish_secrets_inherit_is_caught() {
        let fixture =
            aur_publish_good_fixture().replacen("jobs:\n", "jobs:\nsecrets: inherit\n", 1);
        assert_ne!(fixture, aur_publish_good_fixture());
        let violations = check_aur_publish_file(&fixture);
        assert!(
            violations
                .iter()
                .any(|v| v.contains("aur-publish.yml uses `secrets: inherit`")),
            "{violations:#?}"
        );
    }
}
