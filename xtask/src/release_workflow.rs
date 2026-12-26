//! RFC-105 §6: `cargo xtask release-workflow` — verifies the structural
//! rules `release.yml`'s two new Microsoft Store jobs (`store-check`,
//! `store-submit`) must hold, since nothing proves them on a real run
//! before the first tag (no CI run of this task's own may name the
//! `microsoft-store` environment). A plain text search, not a YAML
//! parser — the same call `rfc_sync.rs` and `metainfo_release.rs` make
//! for their own structured-but-simple inputs (DEC-005).
//!
//! Every violation found is reported, not just the first. `check()` is
//! the pure function a test calls against a string, so a mutation test
//! can assert each rule is caught without re-reading a file from disk.

use std::fs;
use std::path::Path;
use std::process;

const RELEASE_WORKFLOW_RELATIVE_PATH: &str = ".github/workflows/release.yml";
const STORE_JOBS: [&str; 2] = ["store-check", "store-submit"];
const EXPECTED_IF: &str = "if: ${{ vars.STORE_PUBLISH == 'true' && github.event_name == 'push' && github.ref_type == 'tag' }}";
const EXPECTED_SUBMIT_NEEDS: &str = "needs: [preflight, store, store-check, release]";

pub fn run(root: &Path) {
    let path = root.join(RELEASE_WORKFLOW_RELATIVE_PATH);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let violations = check(&text);
    if !violations.is_empty() {
        for v in &violations {
            eprintln!("::error::release-workflow: {v}");
        }
        eprintln!(
            "::error::release-workflow: {} RFC-105 §6 rule(s) violated in {}",
            violations.len(),
            path.display()
        );
        process::exit(1);
    }
    println!("release-workflow: every RFC-105 §6 structural rule holds");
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
             \x20       run: packaging/windows/store/store-check.sh credentials\n\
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
             \x20       run: packaging/windows/store/store-submit.sh a b\n\
             \n\
             \x20 release:\n\
             \x20   runs-on: ubuntu-latest\n\
             \x20   needs: [linux, macos, windows]\n\
             \x20   steps:\n\
             \x20     - run: echo bye\n"
        )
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
            "    {EXPECTED_IF}\n    runs-on: windows-latest\n    environment: microsoft-store\n    permissions:\n      contents: read\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7\n        with:\n          persist-credentials: false\n      - name: credentials\n        env:\n          AZURE_AD_APPLICATION_SECRET: ${{{{ secrets.AZURE_AD_APPLICATION_SECRET }}}}\n        run: packaging/windows/store/store-check.sh credentials\n"
        ),
        "    runs-on: windows-latest\n    environment: microsoft-store\n    permissions:\n      contents: read\n    steps:\n      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7\n        with:\n          persist-credentials: false\n      - name: credentials\n        env:\n          AZURE_AD_APPLICATION_SECRET: ${{ secrets.AZURE_AD_APPLICATION_SECRET }}\n        run: packaging/windows/store/store-check.sh credentials\n",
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
        "run: packaging/windows/store/store-check.sh credentials",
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
        "run: packaging/windows/store/store-check.sh credentials",
        "run: packaging/windows/store/store-submit.sh submission x",
        "it may only check presence"
    );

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
}
