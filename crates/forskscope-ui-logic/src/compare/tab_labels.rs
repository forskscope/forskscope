//! RFC-104 §2: when two open tabs would show the same title, each gets a
//! context - the nearest folder above the file (or, for a directory tab,
//! above the folder itself) at which their paths actually differ. A tab
//! whose title is already unique gets none.
//!
//! Pure: takes every open tab's already-computed title (`tab_title`/
//! `dir_tab_title`, both in the UI crate - this crate keeps no display
//! text of its own) and its two paths, and returns one context per tab,
//! in the same order. Nothing here touches the filesystem or `Store`;
//! callers re-run it whenever a tab opens or closes (RFC-104 §2: "Labels
//! are worked out again... nothing new is stored").

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// One open tab's identity, as this rule sees it - a file tab's two files,
/// or a directory tab's two folders, plus the title already computed for
/// it. Kind (file vs. directory) doesn't matter to the rule itself: two
/// tabs collide exactly when their titles match, regardless of what kind
/// either is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabIdentity {
    pub title: String,
    pub left: PathBuf,
    pub right: PathBuf,
}

/// This tab's own context, or `None` when its title is already unique
/// among the tabs it was computed with.
pub fn tab_contexts(tabs: &[TabIdentity]) -> Vec<Option<String>> {
    let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, tab) in tabs.iter().enumerate() {
        groups.entry(tab.title.as_str()).or_default().push(i);
    }

    let mut out = vec![None; tabs.len()];
    for indices in groups.values() {
        if indices.len() < 2 {
            continue;
        }
        // "Left paths decide first. If two tabs' left paths are the same,
        // their right paths decide" (RFC-104 §2) - a per-group choice: if
        // any pair in the group shares a left path, left can't tell every
        // member apart, so the whole group uses right paths instead.
        let use_right = indices.iter().enumerate().any(|(a, &ia)| {
            indices[a + 1..]
                .iter()
                .any(|&ib| tabs[ia].left == tabs[ib].left)
        });
        let chosen: Vec<&Path> = indices
            .iter()
            .map(|&i| {
                if use_right {
                    tabs[i].right.as_path()
                } else {
                    tabs[i].left.as_path()
                }
            })
            .collect();
        let ancestors: Vec<Vec<String>> = chosen.iter().map(|p| ancestor_folder_names(p)).collect();

        for (slot, &i) in indices.iter().enumerate() {
            out[i] = Some(context_for(slot, &ancestors));
        }
    }
    out
}

/// Folder names from nearest to furthest, stopping at the root - `main.rs`
/// under `a/src/` is `["src", "a"]`.
fn ancestor_folder_names(path: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut cur = path.parent();
    while let Some(dir) = cur {
        match dir.file_name() {
            Some(name) => names.push(name.to_string_lossy().into_owned()),
            None => break,
        }
        cur = dir.parent();
    }
    names
}

/// The context string for the tab at `slot`, given every colliding tab's
/// ancestor chain (same order, `slot` indexes both). Finds the shallowest
/// depth at which this tab's folder name isn't shared by any other tab in
/// the group at that same depth, then renders it - bare if that's the
/// immediate parent, with a trailing "/…" for every folder skipped between
/// it and the file otherwise.
fn context_for(slot: usize, ancestors: &[Vec<String>]) -> String {
    let mine = &ancestors[slot];
    let depth = (0..mine.len())
        .find(|&d| {
            !ancestors
                .iter()
                .enumerate()
                .any(|(other, names)| other != slot && names.get(d) == Some(&mine[d]))
        })
        .unwrap_or_else(|| mine.len().saturating_sub(1));

    match mine.get(depth) {
        Some(name) if depth == 0 => name.clone(),
        Some(name) => format!("{name}/…"),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(title: &str, left: &str, right: &str) -> TabIdentity {
        TabIdentity {
            title: title.to_string(),
            left: PathBuf::from(left),
            right: PathBuf::from(right),
        }
    }

    #[test]
    fn one_tab_gets_no_context() {
        let tabs = [id("main.rs", "a/main.rs", "a/main.rs")];
        assert_eq!(tab_contexts(&tabs), vec![None]);
    }

    #[test]
    fn two_tabs_with_different_titles_get_no_context() {
        let tabs = [
            id("a.rs", "x/a.rs", "x/a.rs"),
            id("b.rs", "y/b.rs", "y/b.rs"),
        ];
        assert_eq!(tab_contexts(&tabs), vec![None, None]);
    }

    #[test]
    fn a_folder_lying_between_the_differing_folder_and_the_file_is_elided() {
        // RFC-104 Checks: a/src/main.rs, b/src/main.rs -> "a/…", "b/…".
        let tabs = [
            id("main.rs", "a/src/main.rs", "a/src/main.rs"),
            id("main.rs", "b/src/main.rs", "b/src/main.rs"),
        ];
        assert_eq!(
            tab_contexts(&tabs),
            vec![Some("a/…".to_string()), Some("b/…".to_string())]
        );
    }

    #[test]
    fn the_immediate_parent_folder_needs_no_ellipsis() {
        // RFC-104 Checks: x/a/main.rs, x/b/main.rs -> "a", "b".
        let tabs = [
            id("main.rs", "x/a/main.rs", "x/a/main.rs"),
            id("main.rs", "x/b/main.rs", "x/b/main.rs"),
        ];
        assert_eq!(
            tab_contexts(&tabs),
            vec![Some("a".to_string()), Some("b".to_string())]
        );
    }

    #[test]
    fn the_same_left_path_falls_back_to_the_right_path() {
        // RFC-104 Checks: "Same left, different right" -> context from
        // the right paths.
        let tabs = [
            id("main.rs", "shared/main.rs", "a/main.rs"),
            id("main.rs", "shared/main.rs", "b/main.rs"),
        ];
        assert_eq!(
            tab_contexts(&tabs),
            vec![Some("a".to_string()), Some("b".to_string())]
        );
    }

    #[test]
    fn only_the_colliding_pair_in_a_group_of_three_gets_a_context() {
        // RFC-104 Checks: "Three tabs, two equal" -> context on the two only.
        let tabs = [
            id("main.rs", "a/main.rs", "a/main.rs"),
            id("main.rs", "b/main.rs", "b/main.rs"),
            id("other.rs", "c/other.rs", "c/other.rs"),
        ];
        assert_eq!(
            tab_contexts(&tabs),
            vec![Some("a".to_string()), Some("b".to_string()), None]
        );
    }

    #[test]
    fn closing_one_of_two_equal_tabs_drops_the_others_context() {
        // RFC-104 Checks: "One of two equal tabs closed" -> the other's
        // context goes. Modeled by re-running on the tabs left open -
        // nothing here is stored between calls (RFC-104 §2).
        let both = [
            id("main.rs", "a/main.rs", "a/main.rs"),
            id("main.rs", "b/main.rs", "b/main.rs"),
        ];
        assert_eq!(tab_contexts(&both)[0], Some("a".to_string()));

        let one_left = [id("main.rs", "a/main.rs", "a/main.rs")];
        assert_eq!(tab_contexts(&one_left), vec![None]);
    }

    #[test]
    fn directory_tabs_follow_the_same_rule() {
        // RFC-104 Checks: "Two directory tabs with the same folder names"
        // -> context, as for files. Directory titles are the folder name
        // itself (dir_tab_title, in the UI crate); the rule here doesn't
        // know or care that these are directories rather than files.
        let tabs = [
            id("app", "proj1/app", "proj1/app"),
            id("app", "proj2/app", "proj2/app"),
        ];
        assert_eq!(
            tab_contexts(&tabs),
            vec![Some("proj1".to_string()), Some("proj2".to_string())]
        );
    }

    #[test]
    fn three_way_collision_resolves_each_tab_at_its_own_depth() {
        let tabs = [
            id("main.rs", "x/src/main.rs", "x/src/main.rs"),
            id("main.rs", "y/src/main.rs", "y/src/main.rs"),
            id("main.rs", "lib/main.rs", "lib/main.rs"),
        ];
        assert_eq!(
            tab_contexts(&tabs),
            vec![
                Some("x/…".to_string()),
                Some("y/…".to_string()),
                Some("lib".to_string()),
            ]
        );
    }
}
