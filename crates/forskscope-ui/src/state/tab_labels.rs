//! RFC-104 §2: wires the pure labelling rule
//! (`forskscope_ui_logic::tab_contexts`) to every open tab - file and
//! directory alike - so the tab bar and the window title (RFC-089 §2, one
//! title function already shared between the two) compute from the same
//! source and can never disagree. Computed fresh on every call; nothing is
//! stored, so an open or close is reflected the next time either caller
//! reads it, with no cache to go stale.

use dioxus::prelude::*;
use forskscope_ui_logic::{TabIdentity, tab_contexts};

use crate::state::Store;
use crate::state::compare::dir_tab_title;

/// Every open tab's context, file tabs first then directory tabs - the same
/// order [`crate::ui::layout::tabs::TabBar`] renders them in, so a tab's
/// position in `store.tabs`/`store.dir_tabs` indexes straight into the
/// matching half of this.
pub(crate) fn contexts(store: &Store) -> (Vec<Option<String>>, Vec<Option<String>>) {
    let tabs = store.tabs.read();
    let dir_tabs = store.dir_tabs.read();

    let mut identities: Vec<TabIdentity> = tabs
        .iter()
        .map(|t| TabIdentity {
            title: t.title.clone(),
            left: t.left_path.clone().unwrap_or_default(),
            right: t.right_path.clone().unwrap_or_default(),
        })
        .collect();
    identities.extend(dir_tabs.iter().map(|(l, r)| TabIdentity {
        title: dir_tab_title(l, r),
        left: l.to_path_buf(),
        right: r.to_path_buf(),
    }));

    let mut all = tab_contexts(&identities);
    let dir_contexts = all.split_off(tabs.len());
    (all, dir_contexts)
}

/// `title`, or `title · context` when one applies (RFC-104 §2) - the one
/// formatting both the tab bar and the window title share.
pub(crate) fn with_context(title: &str, context: Option<&str>) -> String {
    match context {
        Some(c) => format!("{title} · {c}"),
        None => title.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::with_context;

    #[test]
    fn a_title_with_no_context_is_unchanged() {
        assert_eq!(with_context("main.rs", None), "main.rs");
    }

    #[test]
    fn a_context_is_appended_with_a_middle_dot() {
        assert_eq!(with_context("main.rs", Some("app-a")), "main.rs · app-a");
    }
}
