//! F255 (handoff 142): every class token the UI can emit matches a CSS
//! selector, or says why not. `cargo xtask css` only ever checked that
//! `assets/main.css` is the concatenation of `assets/css/*.css` — it has
//! never known which classes `forskscope-ui`'s own Rust source actually
//! uses, which is how `"visually-hidden"` (F254: no stylesheet defined
//! it, only `.sr-only` did) shipped unnoticed.
//!
//! Two collections, compared:
//! - every class **token** a `class: ...` Dioxus attribute in
//!   `crates/forskscope-ui/src/**/*.rs` can produce, including the
//!   finite set of literals an `if`/`match` expression (inline, or
//!   reached through a named function this file resolves by hand — see
//!   [`DYNAMIC_CLASSES`]) can return;
//! - every class **selector** `assets/css/*.css` defines, from a plain
//!   `.foo` to one named inside a compound selector, a `:not(...)`, or a
//!   combinator.
//!
//! A token with no matching selector fails the check unless it is named
//! on [`ALLOWED_HOOKS`], with a reason and what selects it. The other
//! direction — a selector no Rust code's tokens ever reach — is
//! reported, never failed (`run`'s own return value).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ── Rust-side: dynamic `class:` sites this static scan can't derive from
//    source text alone, resolved by hand from the function/binding each
//    one names ──────────────────────────────────────────────────────────

/// One `class: "...{expr}..."` or bare `class: expr` site whose `expr`,
/// read as source text, is not itself a literal/`if`/`match` this scan
/// can evaluate (a bare identifier bound earlier, or a function/method
/// call) — so its possible values are named here instead, by hand,
/// after reading what it calls. `tokens` holds each full literal the
/// expression can become verbatim (e.g. `"pane-gutter del"`, two class
/// tokens); the check splits every entry on whitespace itself, so an
/// entry here should read exactly as it appears in the Rust source.
///
/// Keyed by `(file, expr)` — `file` relative to `crates/forskscope-ui/
/// src/`, `expr` the exact trimmed text between `{` and `}` (or the
/// whole RHS for a bare, unquoted `class: expr`) — because the same
/// identifier (`cls`, `row_class`, `rc`) names something different in
/// each file it's bound in.
struct DynamicClass {
    file: &'static str,
    expr: &'static str,
    tokens: &'static [&'static str],
}

const DYNAMIC_CLASSES: &[DynamicClass] = &[
    // `ControlZone`'s own `class` prop is a pure passthrough (`div { class:
    // "{class}", ... }`) — every real token comes from its call sites
    // (`ControlZone { class: "body" }` in app.rs, `class: "tabbar"` in
    // tabs.rs), which this scan already collects as plain literals. Listed
    // with an empty token set so the interpolation itself resolves instead
    // of failing as unreadable.
    DynamicClass {
        file: "keyboard.rs",
        expr: "class",
        tokens: &[],
        // found in: ControlZone's own class prop, a passthrough — see its callers
    },
    DynamicClass {
        file: "app.rs",
        expr: "theme_class",
        tokens: &["theme-dark", "theme-light", "theme-night"],
        // found in: state::settings::resolved_theme_css_class + Theme::css_class
    },
    DynamicClass {
        file: "app.rs",
        expr: "cv_class",
        tokens: &["cv-rgsafe"],
        // found in: state::settings::colour_vision_css_class (ColourVision::Standard => "")
    },
    DynamicClass {
        file: "app.rs",
        expr: "contrast_class",
        tokens: &["contrast-high"],
        // found in: state::settings::resolved_contrast_css_class + contrast_css_class
    },
    DynamicClass {
        file: "app.rs",
        expr: "severity_class",
        tokens: &[
            "toast toast-success",
            "toast toast-info",
            "toast toast-warning",
            "toast toast-error",
        ],
        // found in: Toast's own match on notice.severity
    },
    DynamicClass {
        file: "ui/view/hunk.rs",
        expr: "gutter_class",
        tokens: &["pane-gutter del", "pane-gutter", "pane-gutter ins"],
        // found in: RowLeft/RowRight's own match on kind (two bindings, same name, unioned)
    },
    DynamicClass {
        file: "ui/view/hunk.rs",
        expr: "row_class",
        tokens: &["diff-row match", "diff-row"],
        // found in: RowLeft/RowRight's own if is_match (two bindings, same name, unioned)
    },
    DynamicClass {
        file: "ui/view/diff.rs",
        expr: "wrap_class",
        tokens: &["diff-scroll wrap", "diff-scroll"],
        // found in: this file's own if snap.word_wrap
    },
    DynamicClass {
        file: "ui/view/deep_compare.rs",
        expr: "row_class",
        tokens: &["deep-row selected", "deep-row"],
        // found in: DeepRow's own if is_selected
    },
    DynamicClass {
        file: "ui/view/deep_compare.rs",
        expr: "cls",
        tokens: &[
            "status-equal",
            "status-different",
            "status-computing",
            "status-unreadable",
            "status-left-only",
            "status-right-only",
            "status-not-compared",
            "status-symlink",
            "status-metadata-match",
        ],
        // found in: status_glyph() -> StatusGlyph::for_rec_status(..).css_class()
    },
    DynamicClass {
        file: "ui/view/dir_pane.rs",
        expr: "rc",
        tokens: &[
            "tree-row selected binary-blocked",
            "tree-row binary-blocked",
            "tree-row selected",
            "tree-row",
        ],
        // found in: TreeRow's own nested if binary_blocked / is_selected
    },
    DynamicClass {
        file: "ui/view/dir_pane.rs",
        expr: "cls",
        tokens: &[
            "status-equal",
            "status-different",
            "status-computing",
            "status-unreadable",
            "status-left-only",
            "status-right-only",
            "status-not-compared",
            "status-symlink",
            "status-metadata-match",
        ],
        // found in: RowStatusKind::css_class() -> self.status_glyph().css_class()
    },
    DynamicClass {
        file: "ui/view/explorer/footer.rs",
        expr: "kind.css_class()",
        tokens: &[
            "status-equal",
            "status-different",
            "status-computing",
            "status-unreadable",
            "status-left-only",
            "status-right-only",
            "status-not-compared",
            "status-symlink",
            "status-metadata-match",
        ],
        // found in: RowStatusKind::css_class() -> self.status_glyph().css_class()
    },
    DynamicClass {
        file: "ui/view/hunk.rs",
        expr: "class",
        tokens: &["hunk", "focused", "hunk-del", "hunk-ins", "hunk-rep"],
        // found in: HunkBlock's own `format!("{kind_class} focused")` /
        // `kind_class.to_string()`, where kind_class is itself a match on
        // hunk.kind — listed pre-split rather than as the four/eight
        // combined strings those two expressions actually produce, since
        // this check splits every entry on whitespace anyway and the
        // result is the same set either way.
    },
    DynamicClass {
        file: "ui/view/hunk.rs",
        expr: "icls(s.kind)",
        tokens: &["in-del", "in-ins"],
        // found in: icls() -> match k { Equal => "", Delete => "in-del", Insert => "in-ins" }
    },
    DynamicClass {
        file: "ui/view/deep_compare.rs",
        expr: "DeepFilter::Different.button_class(f)",
        tokens: &["filter-btn active", "filter-btn"],
        // found in: DeepFilter::button_class() (forskscope-ui-logic/src/explore/deep_filter.rs)
    },
    DynamicClass {
        file: "ui/view/deep_compare.rs",
        expr: "DeepFilter::All.button_class(f)",
        tokens: &["filter-btn active", "filter-btn"],
        // found in: DeepFilter::button_class() (forskscope-ui-logic/src/explore/deep_filter.rs)
    },
    DynamicClass {
        file: "ui/view/deep_compare.rs",
        expr: "DeepFilter::Equal.button_class(f)",
        tokens: &["filter-btn active", "filter-btn"],
        // found in: DeepFilter::button_class() (forskscope-ui-logic/src/explore/deep_filter.rs)
    },
];

/// A `class: ` site this scan's text search finds but which is not a
/// Dioxus attribute at all — `keyboard.rs`'s `ControlZone`'s own `class:
/// String` is a **component prop's type annotation**, identical in
/// surface syntax (`ident: value,`) to a real attribute. Named here
/// rather than silently special-cased, the same way `DYNAMIC_CLASSES`
/// names everything else this check can't derive from source text
/// alone.
const NOT_A_CLASS_SITE: &[(&str, &str)] = &[("keyboard.rs", "String")];

/// Hooks this check lets through with no matching selector: nothing
/// styles them, nothing needs to, and something else (a test, a script,
/// `layout-check`) still selects them by name, so they aren't dead code
/// either. **Not** where a missing style waits on the owner's approval —
/// see `main`'s own doc comment / reply 231 for why these specific five
/// are here for now instead of styled or removed.
struct AllowedHook {
    token: &'static str,
    reason: &'static str,
    selected_by: &'static str,
}

const ALLOWED_HOOKS: &[AllowedHook] = &[
    AllowedHook {
        token: "search-close",
        reason: "RFC-099 §1 (03-components.css's own comment): kept deliberately as \"an \
                 identifying hook now, not for appearance\" once `.icon-btn` took over the \
                 shared borderless-× style. Nothing in this repository selects it by name \
                 today (no test, no layout-check probe) — this check would otherwise say the \
                 class goes; flagged in reply 231 rather than removed unilaterally, since \
                 RFC-099 kept it on purpose",
        selected_by: "nothing today — an RFC-099 identifying hook with no current selector; \
                      the owner's call whether to remove it or give it one",
    },
    AllowedHook {
        token: "profile-delete",
        reason: "RFC-099 §1 (03-components.css's own comment): the same identifying-hook \
                 pattern as `.search-close`, same file/RFC, same gap",
        selected_by: "nothing today — an RFC-099 identifying hook with no current selector; \
                      the owner's call whether to remove it or give it one",
    },
    AllowedHook {
        token: "deep-cancelled",
        reason: "F255 triage (reply 231): a missing style (review 174 §2b added the state, \
                 styled like neither sibling `.deep-scanning` nor `.deep-stats`) — the rule \
                 itself needs the owner's approval first (handoff 142 item 1), not yet written",
        selected_by: "nothing yet — pending the owner's verdict",
    },
    AllowedHook {
        token: "disclosure",
        reason: "F255 triage (reply 231): a missing style — the identical toggle pattern is \
                 already styled under `.advanced-toggle` (03-components.css); these two call \
                 sites render the browser's bare `button` instead. Rule pending the owner's \
                 approval",
        selected_by: "nothing yet — pending the owner's verdict",
    },
    AllowedHook {
        token: "toast-action",
        reason: "F255 triage (reply 231): uncertain, not confidently a missing style — a plain \
                 `button` inside `.toast` shares its background (`--surface-3`) with no second \
                 opinion from a live screenshot this round (the harness's own AT-SPI click \
                 didn't reach the toast reliably). Flagged for the owner's judgement, not \
                 resolved either way yet",
        selected_by: "nothing yet — pending the owner's verdict",
    },
    AllowedHook {
        token: "update-check",
        reason: "F255 triage (reply 231): a missing style — this `div` wraps the Check-for-\
                 updates button and its message with no layout rule, unlike every other row in \
                 the same About grid (`.about-grid`/`.about-key`). Rule pending the owner's \
                 approval",
        selected_by: "nothing yet — pending the owner's verdict",
    },
    AllowedHook {
        token: "update-check-message",
        reason: "F255 triage (reply 231): a missing style — a bare `<p>` with browser-default \
                 margins in a modal that otherwise controls every spacing value itself. Rule \
                 pending the owner's approval",
        selected_by: "nothing yet — pending the owner's verdict",
    },
];

// ── Collecting every class token the Rust source can emit ───────────────

#[derive(Debug)]
pub struct UnresolvedInterpolation {
    pub file: PathBuf,
    pub line: usize,
    pub expr: String,
}

/// Strips every `#[cfg(test)] mod ... { ... }` block (brace-depth aware,
/// so a nested `{`/`}` inside the test module — another `mod`, a
/// closure, whatever — doesn't end the strip early). Test-only code
/// never ships, so a class token that appears only inside one (like
/// `keyboard.rs`'s own falsification fixture `ControlZone { class: "z" }`)
/// is not a token "the UI can emit".
/// If a Rust string, byte-string, raw(-byte) string, or char literal
/// starts at byte offset `i` in `s`, returns its end offset (exclusive,
/// just past the closing delimiter) — `None` otherwise. Exists only so
/// `strip_cfg_test_modules`'s brace counter isn't thrown off by a `{`/
/// `}` inside test fixture text (`update_check.rs`'s own
/// `br#"{"tag_name":...}"#` JSON fixtures are exactly this: an
/// unescaped `{` a naive counter would wrongly count as a real nesting
/// level).
/// The index of a valid `char` boundary at or before `start + max_len`,
/// never past `s.len()` — a bound for a short, defensive forward scan
/// that must not panic by landing mid-codepoint.
fn rest_bound(s: &str, start: usize, max_len: usize) -> usize {
    let mut end = (start + max_len).min(s.len());
    while end > start && !s.is_char_boundary(end) {
        end -= 1;
    }
    end
}

fn skip_rust_literal_at(s: &str, i: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut j = i;
    if bytes.get(j) == Some(&b'b') {
        j += 1;
    }
    if bytes.get(j) == Some(&b'r') {
        j += 1;
        let hashes_start = j;
        while bytes.get(j) == Some(&b'#') {
            j += 1;
        }
        let hash_count = j - hashes_start;
        if bytes.get(j) != Some(&b'"') {
            return None;
        }
        let content_start = j + 1;
        let closer = format!("\"{}", "#".repeat(hash_count));
        let end = s[content_start..].find(&closer)?;
        return Some(content_start + end + closer.len());
    }
    match bytes.get(j) {
        Some(b'"') => {
            let (_, len) = parse_string_literal(&s[j..]);
            Some(j + len)
        }
        Some(b'\'') if i == j => {
            // A real char literal is short (`'a'`, `'\n'`, `'\u{1234}'`
            // at most); a lifetime (`'a`, `<'b>`) never closes with a
            // second `'` at all. Bounding the scan keeps a lifetime from
            // being misread as an unterminated char literal that then
            // swallows real braces looking for one.
            let rest = &s[j + 1..rest_bound(s, j + 1, 12)];
            let mut chars = rest.char_indices();
            while let Some((k, c)) = chars.next() {
                match c {
                    '\\' => {
                        chars.next();
                    }
                    '\'' => return Some(j + 1 + k + 1),
                    _ => {}
                }
            }
            None
        }
        _ => None,
    }
}

/// If a `//` line comment or `/* ... */` block comment starts at byte
/// offset `i`, returns its end offset (exclusive) — `None` otherwise.
/// A doc comment mentioning a brace in passing (`select_field.rs`'s own
/// "a raw `select {` element") is exactly what this guards against: text
/// with no matching close, which a brace-blind counter would otherwise
/// read as a real, permanently-open nesting level. Block comments are
/// matched to the next `*/`, not nesting-aware — Rust's real rule nests
/// them, but no comment in this codebase does, and getting this wrong
/// only risks under- rather than over-skipping (a `*/` hit too early
/// would reintroduce exactly this function's own problem one level up,
/// not silently miscount in the other direction).
fn skip_rust_comment_at(s: &str, i: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.get(i) != Some(&b'/') {
        return None;
    }
    match bytes.get(i + 1) {
        Some(b'/') => {
            let rest = &s[i..];
            Some(i + rest.find('\n').unwrap_or(rest.len()))
        }
        Some(b'*') => {
            let rest = &s[i + 2..];
            let end = rest.find("*/")?;
            Some(i + 2 + end + 2)
        }
        _ => None,
    }
}

fn strip_cfg_test_modules(src: &str) -> String {
    let marker = "#[cfg(test)]";
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    let mut consumed = 0usize; // byte offset of `rest`'s start within the original `src`, for panic messages
    loop {
        let Some(found_rel) = rest.find(marker) else {
            break;
        };
        // Only a real attribute when it starts its own line (only
        // whitespace since the previous newline) — a doc comment that
        // merely *mentions* "`#[cfg(test)]`" mid-sentence (several do, in
        // this codebase) must not be mistaken for one.
        let line_start = rest[..found_rel].rfind('\n').map_or(0, |i| i + 1);
        if rest[line_start..found_rel]
            .chars()
            .any(|c| !c.is_whitespace())
        {
            out.push_str(&rest[..found_rel + marker.len()]);
            consumed += found_rel + marker.len();
            rest = &rest[found_rel + marker.len()..];
            continue;
        }

        out.push_str(&rest[..found_rel]);
        consumed += found_rel;
        let after_attr = &rest[found_rel + marker.len()..];
        consumed += marker.len();

        // What follows is either a braced item (`mod tests { ... }`, `fn
        // f() { ... }`, `thread_local! { ... }`) or a bodiless declaration
        // ending at `;` (`mod tests;`, pointing at a sibling file this
        // scan visits on its own — see this module's own doc comment on
        // why that's fine: none of them emit a `class:` token). Whichever
        // comes first in the source decides which this is.
        let brace_rel = after_attr.find('{');
        let semi_rel = after_attr.find(';');
        let ends_at_semicolon = match (brace_rel, semi_rel) {
            (Some(b), Some(s)) => s < b,
            (None, Some(_)) => true,
            (Some(_), None) => false,
            (None, None) => {
                panic!(
                    "neither `{{` nor `;` follows a #[cfg(test)] attribute at byte offset {consumed}"
                )
            }
        };

        if ends_at_semicolon {
            let semi_rel = semi_rel.expect("checked above");
            rest = &after_attr[semi_rel + 1..];
            consumed += semi_rel + 1;
            continue;
        }

        let open_rel = brace_rel.expect("checked above");
        let body = &after_attr[open_rel + 1..];
        let mut depth = 1usize;
        let mut i = 0usize;
        let mut close_rel = None;
        while i < body.len() {
            if let Some(end) = skip_rust_literal_at(body, i) {
                i = end;
                continue;
            }
            if let Some(end) = skip_rust_comment_at(body, i) {
                i = end;
                continue;
            }
            match body.as_bytes()[i] {
                b'{' => {
                    depth += 1;
                    i += 1;
                }
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        close_rel = Some(open_rel + 1 + i);
                        break;
                    }
                    i += 1;
                }
                _ => i += 1,
            }
        }
        let close_rel = close_rel.unwrap_or_else(|| {
            panic!("unterminated #[cfg(test)] block starting at byte offset {consumed}")
        });
        rest = &after_attr[close_rel + 1..];
        consumed += close_rel + 1;
    }
    out.push_str(rest);
    out
}

/// A single Rust string literal starting at `text[0] == '"'`: returns
/// the unescaped content and the byte length consumed (including both
/// quotes). Handles `\"` and `\\`; nothing more exotic appears in a
/// `class: "..."` literal in this codebase.
fn parse_string_literal(text: &str) -> (String, usize) {
    assert!(text.starts_with('"'));
    let mut content = String::new();
    let mut chars = text[1..].char_indices();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\\' => {
                if let Some((_, escaped)) = chars.next() {
                    content.push(escaped);
                } else {
                    panic!("unterminated escape in string literal: {text:?}");
                }
                let _ = i;
            }
            '"' => return (content, i + 2),
            other => content.push(other),
        }
    }
    panic!("unterminated string literal: {text:?}");
}

/// Finds the byte length of a Rust expression starting at `text`,
/// stopping at the first top-level `,` or `}` (i.e. not inside a
/// nested `(`/`[`/`{` or a string literal) — the end of a `class: expr`
/// attribute's value. Good enough for the shapes this codebase's
/// `class:` sites use (`if`/`match`/calls), not a general Rust parser.
fn expr_end(text: &str) -> usize {
    let mut depth = 0i32;
    let mut chars = text.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => {
                let (_, len) = parse_string_literal(&text[i..]);
                for _ in 1..len {
                    chars.next();
                }
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' => depth -= 1,
            '}' if depth == 0 => return i,
            '}' => depth -= 1,
            ',' if depth == 0 => return i,
            _ => {}
        }
    }
    text.len()
}

/// Splits a brace-matched body (the inside of an `if`'s or `match` arm's
/// `{ ... }`, already stripped of the outer braces) into the single
/// trailing expression it ends with — this scan only cares about the
/// value a block *evaluates to* (its last expression, no trailing
/// `;`), never its earlier statements.
fn trailing_expr(body: &str) -> &str {
    let trimmed = body.trim();
    trimmed.trim_end_matches(';').trim()
}

/// Recursively resolves an `expr`, as Rust source text, to every literal
/// string it can evaluate to — only for the shapes a `class:` site in
/// this codebase actually uses: a string literal, an `if … {…} else
/// if … {…} … else {…}` chain (an `if` with no `else` contributes no
/// token when its condition is false — Dioxus drops the attribute
/// entirely, not a failure), or a `match … { pat => arm, … }` with every
/// arm itself one of these shapes. Anything else (a bare identifier, a
/// method/function call) returns `None` — the caller falls back to
/// [`DYNAMIC_CLASSES`], then fails if that has nothing either.
fn resolve_literal_arms(expr: &str) -> Option<Vec<String>> {
    let expr = expr.trim();
    if expr.starts_with('"') {
        let (content, len) = parse_string_literal(expr);
        if len != expr.len() {
            // Trailing content after the closing quote means this wasn't
            // a bare string literal after all (e.g. `"a" + "b"`, never
            // seen in this codebase) — don't pretend to resolve it.
            return None;
        }
        return Some(vec![content]);
    }

    if let Some(after_if) = expr.strip_prefix("if ") {
        let open = after_if.find('{')?;
        let cond_end = open; // condition text, unused beyond locating the block
        let _ = cond_end;
        let after_open = &after_if[open + 1..];
        let close = matching_brace_close(after_open)?;
        let then_body = &after_open[..close];
        let mut arms = resolve_literal_arms(trailing_expr(then_body))?;

        let rest = after_open[close + 1..].trim_start();
        if let Some(after_else) = rest.strip_prefix("else") {
            let after_else = after_else.trim_start();
            if after_else.starts_with("if ") {
                arms.extend(resolve_literal_arms(after_else)?);
            } else {
                let open2 = after_else.find('{')?;
                let after_open2 = &after_else[open2 + 1..];
                let close2 = matching_brace_close(after_open2)?;
                let else_body = &after_open2[..close2];
                arms.extend(resolve_literal_arms(trailing_expr(else_body))?);
            }
        }
        // No `else`: the false branch renders no attribute at all — not
        // an additional token, and not a failure to resolve.
        return Some(arms);
    }

    if let Some(after_match) = expr.strip_prefix("match ") {
        let open = after_match.find('{')?;
        let after_open = &after_match[open + 1..];
        let close = matching_brace_close(after_open)?;
        let body = &after_open[..close];
        let mut arms = Vec::new();
        for arm in split_top_level(body, ',') {
            let arm = arm.trim();
            if arm.is_empty() {
                continue;
            }
            let (_, arm_body) = arm.split_once("=>")?;
            let arm_body = arm_body.trim().trim_start_matches('{');
            let arm_body =
                if arm.contains("=>") && arm_body.len() != arm_body.trim_end_matches('}').len() {
                    arm_body.trim_end_matches('}').trim()
                } else {
                    arm_body
                };
            arms.extend(resolve_literal_arms(trailing_expr(arm_body))?);
        }
        return Some(arms);
    }

    None
}

/// The index just past the matching `}` for a body whose opening `{`
/// was already consumed — returns `None` instead of panicking (unlike
/// `contrast.rs`'s `matching_close`) because a malformed/unexpected
/// shape here should fall through to "can't resolve", not crash the
/// whole check.
fn matching_brace_close(body: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut chars = body.char_indices();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => {
                let (_, len) = parse_string_literal(&body[i..]);
                for _ in 1..len {
                    chars.next();
                }
            }
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Splits `s` on `sep` at depth 0 only (not inside `(`/`[`/`{` or a
/// string literal) — a match body's arms are comma-separated, but a
/// pattern or arm expression can itself contain commas one level
/// deeper (a tuple pattern, a function call's arguments).
fn split_top_level(s: &str, sep: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let mut chars = s.char_indices().peekable();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => {
                let (_, len) = parse_string_literal(&s[i..]);
                for _ in 1..len {
                    chars.next();
                }
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            c if c == sep && depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

/// One `class: ...` site found in a Rust source file, with the raw
/// token/expr text it needs resolved.
enum ClassSite {
    /// A plain string with no `{...}` at all: `class: "tree-row"`.
    PlainLiteral(String),
    /// A string with one or more `{expr}` interpolations, each needing
    /// its own resolution; literal segments between them are plain
    /// tokens.
    Interpolated {
        literal_segments: Vec<String>,
        exprs: Vec<(String, usize)>, // (expr text, 0-based line within the site's start)
    },
    /// A bare, unquoted `class: expr` attribute value.
    BareExpr(String),
}

struct FoundSite {
    line: usize,
    site: ClassSite,
}

fn find_class_sites(src: &str) -> Vec<FoundSite> {
    let mut sites = Vec::new();
    let mut search_from = 0usize;
    while let Some(rel) = src[search_from..].find("class: ") {
        let at = search_from + rel;
        let preceding_ok = at == 0
            || !src.as_bytes()[at - 1].is_ascii_alphanumeric() && src.as_bytes()[at - 1] != b'_';
        let value_start = at + "class: ".len();
        if !preceding_ok {
            search_from = value_start;
            continue;
        }
        let line = src[..at].matches('\n').count() + 1;
        let rest = &src[value_start..];
        if rest.starts_with('"') {
            let (content, len) = parse_string_literal(rest);
            sites.push(FoundSite {
                line,
                site: parse_literal_or_interpolated(&content),
            });
            search_from = value_start + len;
        } else {
            let end = expr_end(rest);
            let expr = rest[..end].trim().to_string();
            sites.push(FoundSite {
                line,
                site: ClassSite::BareExpr(expr),
            });
            search_from = value_start + end;
        }
    }
    sites
}

fn parse_literal_or_interpolated(content: &str) -> ClassSite {
    if !content.contains('{') {
        return ClassSite::PlainLiteral(content.to_string());
    }
    let mut literal_segments = Vec::new();
    let mut exprs = Vec::new();
    let mut rest = content;
    loop {
        match rest.find('{') {
            None => {
                literal_segments.push(rest.to_string());
                break;
            }
            Some(open) => {
                literal_segments.push(rest[..open].to_string());
                let after = &rest[open + 1..];
                let close = after
                    .find('}')
                    .unwrap_or_else(|| panic!("unterminated interpolation in {content:?}"));
                exprs.push((after[..close].trim().to_string(), 0));
                rest = &after[close + 1..];
            }
        }
    }
    ClassSite::Interpolated {
        literal_segments,
        exprs,
    }
}

/// Every class token `crates/forskscope-ui/src/**/*.rs` can emit, each
/// with every `(file, line)` of a `class: ` site it came from (so a
/// token with no matching selector can be reported by site, not just by
/// name); every interpolation this scan could not resolve (empty when
/// none); and every `(file, expr)` this scan actually looked up against
/// [`DYNAMIC_CLASSES`] (used to find a stale entry that matches no real
/// site — see `check`).
pub fn collect_rust_tokens(
    ui_src: &Path,
) -> (
    BTreeMap<String, Vec<(PathBuf, usize)>>,
    Vec<UnresolvedInterpolation>,
    BTreeSet<(String, String)>,
) {
    let mut tokens: BTreeMap<String, Vec<(PathBuf, usize)>> = BTreeMap::new();
    let mut unresolved = Vec::new();
    let mut looked_up: BTreeSet<(String, String)> = BTreeSet::new();

    for entry in walk_rs_files(ui_src) {
        let rel = entry
            .strip_prefix(ui_src)
            .unwrap_or(&entry)
            .to_string_lossy()
            .replace('\\', "/");
        let raw = fs::read_to_string(&entry)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", entry.display()));
        let src = strip_cfg_test_modules(&raw);

        for found in find_class_sites(&src) {
            let record = |tok: String, tokens: &mut BTreeMap<String, Vec<(PathBuf, usize)>>| {
                tokens
                    .entry(tok)
                    .or_default()
                    .push((PathBuf::from(&rel), found.line));
            };
            match found.site {
                ClassSite::PlainLiteral(lit) => {
                    for t in split_tokens(&lit) {
                        record(t, &mut tokens);
                    }
                }
                ClassSite::Interpolated {
                    literal_segments,
                    exprs,
                } => {
                    for seg in &literal_segments {
                        for t in split_tokens(seg) {
                            record(t, &mut tokens);
                        }
                    }
                    for (expr, _) in &exprs {
                        looked_up.insert((rel.clone(), expr.clone()));
                        match resolve_expr(&rel, expr) {
                            Some(resolved) => {
                                for t in resolved {
                                    record(t, &mut tokens);
                                }
                            }
                            None => unresolved.push(UnresolvedInterpolation {
                                file: PathBuf::from(&rel),
                                line: found.line,
                                expr: expr.clone(),
                            }),
                        }
                    }
                }
                ClassSite::BareExpr(expr) => {
                    looked_up.insert((rel.clone(), expr.clone()));
                    match resolve_expr(&rel, &expr) {
                        Some(resolved) => {
                            for t in resolved {
                                record(t, &mut tokens);
                            }
                        }
                        None => unresolved.push(UnresolvedInterpolation {
                            file: PathBuf::from(&rel),
                            line: found.line,
                            expr: expr.clone(),
                        }),
                    }
                }
            }
        }
    }

    (tokens, unresolved, looked_up)
}

fn resolve_expr(file: &str, expr: &str) -> Option<Vec<String>> {
    if NOT_A_CLASS_SITE
        .iter()
        .any(|(f, e)| *f == file && *e == expr)
    {
        return Some(Vec::new());
    }
    if let Some(arms) = resolve_literal_arms(expr) {
        return Some(arms.iter().flat_map(|a| split_tokens(a)).collect());
    }
    DYNAMIC_CLASSES
        .iter()
        .find(|d| d.file == file && d.expr == expr)
        .map(|d| d.tokens.iter().flat_map(|t| split_tokens(t)).collect())
}

fn split_tokens(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_string).collect()
}

fn walk_rs_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap_or_else(|e| panic!("cannot read {}: {e}", d.display()))
        {
            let entry =
                entry.unwrap_or_else(|e| panic!("cannot read entry in {}: {e}", d.display()));
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    out
}

// ── Collecting every class selector the CSS defines ──────────────────────

/// Every distinct `.name` token appearing anywhere in a selector list —
/// a plain `.foo`, a compound `.foo.bar`, inside `:not(.foo)`, or either
/// side of a combinator (`.foo > .bar`, `.foo ~ .bar`) — by scanning the
/// raw selector text for `.` followed by CSS-identifier characters,
/// wherever it occurs. This is deliberately not selector-structure-aware
/// beyond that: a selector is only ever checked for *which classes it
/// names*, never how.
fn class_tokens_in_selector(selector: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = selector.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'.' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() {
                let c = bytes[end] as char;
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    end += 1;
                } else {
                    break;
                }
            }
            if end > start {
                out.push(selector[start..end].to_string());
            }
            i = end;
        } else {
            i += 1;
        }
    }
    out
}

/// The index just past this body's matching closing `}` — same nested-
/// brace counting as `contrast.rs`'s `matching_close`, duplicated here
/// rather than shared: the two parse different files for different
/// reasons (see `contrast.rs`'s own note on `CssRule`).
fn matching_close(body: &str) -> usize {
    let mut depth = 1usize;
    for (i, ch) in body.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    panic!("unterminated CSS block");
}

/// Every class token named by a selector in `css`, skipping `@`-rules'
/// own prelude (`@media (...) {`) but still descending into their body
/// (an `@media` block's own rules are real selectors).
/// Collects every class token from `css`'s own top-level rules *and*
/// recurses into an `@`-rule's body (`@media`'s real rules, `@keyframes`'
/// `to`/`from`/percentage steps) — never truncating the scan to just
/// that body, which would silently drop every rule the source file
/// still has *after* the `@`-rule's closing `}` (caught by running this
/// against the real stylesheets, not by inspection: `03-components.css`
/// alone has `.about-grid`/`.about-key`/`.toast`/`.sr-only` and more
/// sitting after its own `@media (forced-colors: active)` block).
fn collect_css_selectors_from(css: &str, selectors: &mut BTreeSet<String>) {
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selector = rest[..open].trim();
        let after = &rest[open + 1..];
        let close = matching_close(after);
        let body = &after[..close];
        if selector.starts_with('@') {
            collect_css_selectors_from(body, selectors);
        } else {
            for group in selector.split(',') {
                selectors.extend(class_tokens_in_selector(group));
            }
        }
        rest = &after[close + 1..];
    }
}

pub fn collect_css_selectors(css_dir: &Path) -> BTreeSet<String> {
    let mut selectors = BTreeSet::new();
    let mut entries: Vec<PathBuf> = fs::read_dir(css_dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", css_dir.display()))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("css"))
        .collect();
    entries.sort();

    for path in entries {
        let raw = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        let css = crate::css_shared::strip_comments(&raw);
        collect_css_selectors_from(&css, &mut selectors);
    }
    selectors
}

// ── The check itself ─────────────────────────────────────────────────────

pub struct CheckReport {
    pub unmatched: Vec<(String, Vec<(PathBuf, usize)>)>,
    pub unresolved: Vec<UnresolvedInterpolation>,
    pub unused_selectors: Vec<String>,
    /// `DYNAMIC_CLASSES` entries that matched no `(file, expr)` this scan
    /// actually looked up — a stale entry nothing in the Rust source
    /// reaches any more.
    pub stale_dynamic_classes: Vec<(&'static str, &'static str)>,
}

pub fn check(root: &Path) -> CheckReport {
    let ui_src = root.join("crates/forskscope-ui/src");
    let css_dir = root.join("crates/forskscope-ui/assets/css");

    let (rust_tokens, unresolved, looked_up) = collect_rust_tokens(&ui_src);
    let css_selectors = collect_css_selectors(&css_dir);

    let allowed: BTreeSet<&str> = ALLOWED_HOOKS.iter().map(|h| h.token).collect();
    let unmatched: Vec<(String, Vec<(PathBuf, usize)>)> = rust_tokens
        .iter()
        .filter(|(t, _)| !css_selectors.contains(t.as_str()) && !allowed.contains(t.as_str()))
        .map(|(t, sites)| (t.clone(), sites.clone()))
        .collect();
    let unused_selectors: Vec<String> = css_selectors
        .iter()
        .filter(|s| !rust_tokens.contains_key(s.as_str()))
        .cloned()
        .collect();
    let stale_dynamic_classes: Vec<(&'static str, &'static str)> = DYNAMIC_CLASSES
        .iter()
        .filter(|d| !looked_up.contains(&(d.file.to_string(), d.expr.to_string())))
        .map(|d| (d.file, d.expr))
        .collect();

    CheckReport {
        unmatched,
        unresolved,
        unused_selectors,
        stale_dynamic_classes,
    }
}

pub fn run(root: &Path) -> bool {
    let report = check(root);
    let mut ok = true;

    if !report.unresolved.is_empty() {
        ok = false;
        eprintln!("css-classes: interpolation(s) this check could not resolve:");
        for u in &report.unresolved {
            eprintln!(
                "  {}:{}: {{{}}} — not a literal/if/match, and not on DYNAMIC_CLASSES \
                 (xtask/src/css_classes.rs)",
                u.file.display(),
                u.line,
                u.expr
            );
        }
    }

    if !report.unmatched.is_empty() {
        ok = false;
        eprintln!("css-classes: class token(s) with no matching selector and no allow-list entry:");
        for (t, sites) in &report.unmatched {
            for (file, line) in sites {
                eprintln!("  {}:{}: .{}", file.display(), line, t);
            }
        }
    }

    if !report.stale_dynamic_classes.is_empty() {
        ok = false;
        eprintln!(
            "css-classes: DYNAMIC_CLASSES entr(y/ies) matching no site this scan found \
             (xtask/src/css_classes.rs):"
        );
        for (file, expr) in &report.stale_dynamic_classes {
            eprintln!("  {file}: {{{expr}}}");
        }
    }

    if ok {
        println!(
            "css-classes: every class token the UI can emit matches a selector or an allow-list entry."
        );
    }

    println!(
        "css-classes: {} class token(s) allow-listed with no selector (not failed — see each reason):",
        ALLOWED_HOOKS.len()
    );
    for h in ALLOWED_HOOKS {
        println!(
            "  .{} — {} (selected by: {})",
            h.token, h.reason, h.selected_by
        );
    }

    if !report.unused_selectors.is_empty() {
        println!(
            "css-classes: {} selector(s) no Rust code's tokens reach (reported, not failed):",
            report.unused_selectors.len()
        );
        for s in &report.unused_selectors {
            println!("  .{s}");
        }
    }

    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_tokens_in_selector_finds_a_compound_selector() {
        assert_eq!(
            class_tokens_in_selector(".tree-row.selected"),
            vec!["tree-row", "selected"]
        );
    }

    #[test]
    fn class_tokens_in_selector_finds_a_class_inside_not() {
        assert_eq!(
            class_tokens_in_selector("button:not(.disclosure)"),
            vec!["disclosure"]
        );
    }

    #[test]
    fn class_tokens_in_selector_finds_both_sides_of_a_combinator() {
        assert_eq!(
            class_tokens_in_selector(".parent > .child"),
            vec!["parent", "child"]
        );
    }

    #[test]
    fn resolve_literal_arms_handles_a_plain_string() {
        assert_eq!(
            resolve_literal_arms("\"tree-row\"").unwrap(),
            vec!["tree-row".to_string()]
        );
    }

    #[test]
    fn resolve_literal_arms_handles_if_else() {
        let arms = resolve_literal_arms("if is_match { \"diff-row match\" } else { \"diff-row\" }")
            .unwrap();
        assert_eq!(
            arms,
            vec!["diff-row match".to_string(), "diff-row".to_string()]
        );
    }

    #[test]
    fn resolve_literal_arms_if_with_no_else_has_no_false_token() {
        let arms =
            resolve_literal_arms("if total == 0 && !query_empty { \"search-count no-matches\" }")
                .unwrap();
        assert_eq!(arms, vec!["search-count no-matches".to_string()]);
    }

    #[test]
    fn resolve_literal_arms_handles_match() {
        let arms =
            resolve_literal_arms("match kind { A => \"pane-gutter del\", _ => \"pane-gutter\" }")
                .unwrap();
        assert_eq!(
            arms,
            vec!["pane-gutter del".to_string(), "pane-gutter".to_string()]
        );
    }

    #[test]
    fn resolve_literal_arms_returns_none_for_a_bare_call() {
        assert!(resolve_literal_arms("icls(s.kind)").is_none());
    }

    #[test]
    fn find_class_sites_parses_an_interpolation() {
        let src = "div { class: \"tree-status {cls}\", role: \"img\" }";
        let sites = find_class_sites(src);
        assert_eq!(sites.len(), 1);
        match &sites[0].site {
            ClassSite::Interpolated {
                literal_segments,
                exprs,
            } => {
                assert_eq!(literal_segments[0], "tree-status ");
                assert_eq!(exprs[0].0, "cls");
            }
            _ => panic!("expected an interpolated site"),
        }
    }

    #[test]
    fn an_unresolved_interpolation_is_reported_not_skipped() {
        let src = "div { class: \"tree-status {some_unknown_thing()}\" }";
        let (_, unresolved) = {
            let mut tokens = BTreeSet::new();
            let mut unresolved = Vec::new();
            for found in find_class_sites(src) {
                if let ClassSite::Interpolated {
                    literal_segments,
                    exprs,
                } = found.site
                {
                    for seg in &literal_segments {
                        tokens.extend(split_tokens(seg));
                    }
                    for (expr, _) in &exprs {
                        match resolve_expr("nowhere.rs", expr) {
                            Some(r) => tokens.extend(r),
                            None => unresolved.push(expr.clone()),
                        }
                    }
                }
            }
            (tokens, unresolved)
        };
        assert_eq!(unresolved, vec!["some_unknown_thing()".to_string()]);
    }

    #[test]
    fn collect_css_selectors_from_sees_a_rule_after_an_at_rule_block() {
        let css = "@media (max-width: 1px) { .inside { color: red; } }\n.after { color: blue; }";
        let mut selectors = BTreeSet::new();
        collect_css_selectors_from(css, &mut selectors);
        assert!(selectors.contains("inside"));
        assert!(
            selectors.contains("after"),
            "a selector after the @-rule's own closing brace must still be seen, not dropped"
        );
    }

    #[test]
    fn strip_cfg_test_modules_removes_a_nested_module() {
        let src = "fn real() {}\n#[cfg(test)]\nmod tests {\n    mod nested { fn f() {} }\n}\nfn after() {}";
        let stripped = strip_cfg_test_modules(src);
        assert!(stripped.contains("fn real()"));
        assert!(stripped.contains("fn after()"));
        assert!(!stripped.contains("fn f()"));
    }
}
