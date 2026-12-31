# ForskScope RFCs

Lifecycle: [RFC 000](./done/000-rfc-lifecycle-policy.md). Numbers never reused.

> Numbering note: RFCs 043–053 are reserved for the packaging, accessibility,
> documentation, and product-boundary themes sketched in the migration roadmap
> (RFC 042) and the non-goals addendum. New feature work introduced after the
> v0.34 audit is numbered from RFC 054 onward.

## Accepted (6)

Review complete; the implementer may start. Distinct from **Proposed**, which
is still open for review. Adopted 2026-09-02 — RFC-000's 5-folder variant.

| RFC | Title | State |
|-----|-------|-------|
| 074 | [v1 Release Stabilization Program](./accepted/074-v1-release-stabilization-program.md) | Accepted |
| 078 | [Platform Runtime Acceptance and Release Evidence](./accepted/078-platform-runtime-acceptance.md) | Accepted |
| 079 | [Microsoft Store Submission Automation](./accepted/079-microsoft-store-submission-automation.md) | Accepted |
| 081 | [AUR Publication Automation](./accepted/081-aur-publication-automation.md) | Accepted |
| 095 | [ForskScope as a Flatpak on Flathub](./accepted/095-flatpak-on-flathub.md) | Accepted 2026-10-21 |
| 105 | [Microsoft Store Submission from the Release Tag](./accepted/105-microsoft-store-submission-from-the-release-tag.md) | Accepted 2026-12-26 |

## Implemented (79)

| ID | Title | Shipped in |
|----|-------|------------|
| 103 | [Stepping Through Changes — Stop at the Ends, Start From What's on Screen](./done/103-stepping-through-changes.md) | Implemented — `0.204.0` |
| 104 | [Tabs You Can Tell Apart](./done/104-tabs-you-can-tell-apart.md) | Implemented — `0.205.0` |
| 101 | [Translation Groundwork — Whole Sentences, Plurals, Catalogs and a Pseudo-Language](./done/101-translation-groundwork.md) | Implemented — `0.200.0`–`0.202.0` |
| 102 | [Messages That Need Attention Are Heard — Errors and Warnings Take Focus](./done/102-messages-that-need-attention-are-heard.md) | Implemented — `0.201.0` |
| 100 | [Bidirectional Text in Diffs — Show the Invisible, Keep Each Line in Place](./done/100-bidirectional-text-in-diffs.md) | Implemented — `0.200.0` |
| 099 | [Quieter Close Buttons, a Title Bar That Follows the Theme, and Ignore Lists as Badges](./done/099-quieter-controls-and-ignore-lists.md) | Implemented — `0.199.0` |
| 098 | [Layout Checks in CI — Every Size, Language and Theme, on Every Push](./done/098-layout-checks-in-ci.md) | Implemented — `0.199.0` |
| 097 | [Readable for Everyone — Text Size, Contrast and Visible Controls](./done/097-readable-for-everyone.md) | Implemented — `0.197.0`, `0.198.0` |
| 096 | [One Program — the App and Its Commands](./done/096-one-program-the-app-and-its-commands.md) | Implemented — `0.196.0` |
| 094 | [Headless Comparison for Scripts and AI Agents](./done/094-headless-comparison-for-scripts-and-agents.md) | Implemented — `0.195.0` |
| 093 | [Crate Boundaries — a Read-Only Engine, Its Outputs, and Everything That Writes](./done/093-crate-boundaries.md) | Implemented — `0.195.0` |
| 092 | [Comparison Reports — HTML and Unified Diff, for Files and Folders](./done/092-comparison-reports.md) | Implemented — `0.194.0` |
| 091 | [Portable and Private Modes, and a Windows Program That Runs by Copying](./done/091-portable-and-private-modes.md) | Implemented — `0.193.0` |
| 090 | [Replaced Lines in the Red–Green-Safe Palette](./done/090-replaced-lines-in-the-red-green-safe-palette.md) | Implemented — `0.192.0` |
| 088 | [A Colour-Vision Setting with a Red–Green-Safe Palette](./done/088-colour-vision-palette.md) | Implemented — `0.191.0` |
| 089 | [One Bar at the Top, and a Window Title That Says What Is Open](./done/089-one-bar-at-the-top.md) | Implemented — `0.191.0` |
| 087 | [Keyboard Access to Tabs and Compare Profiles](./done/087-keyboard-access-to-tabs-and-profiles.md) | Implemented — `0.190.0` |
| 080 | [Tiered Directory Comparison in the Explorer](./done/080-explorer-tiered-directory-comparison.md) | Implemented — `0.175.0` |
| 082 | [Write-Path Integrity](./done/082-write-path-integrity.md) | Implemented — B5, `ad2f162` |
| 086 | [Stable Hunk Identity, and an Amendment to RFC-015 Rule 4](./done/086-stable-hunk-identity.md) | Implemented — `77666ec` |
| 084 | [Patch Export Conformance](./done/084-patch-export-conformance.md) | Implemented — `e2dd55d` |
| 083 | [Text Encoding Breadth — UTF-16, BOM, and Override](./done/083-text-encoding-breadth.md) | Implemented — `bc3fd7f` |
| 085 | [Spreadsheet (.xlsx) Comparison Resumption](./done/085-spreadsheet-comparison-resumption.md) | Implemented — `d492557` |
| 060 | [Global Keyboard Scope and Modal/Input Safety](./done/060-global-keyboard-scope-and-modal-input-safety.md) | Implemented — guards ship; regression tests deferred |
| 061 | [Explorer Pane Focus and Keyboard Completeness](./done/061-explorer-pane-focus-and-keyboard-completeness.md) | Implemented — fully (v0.145.2 + pane-focus model) |
| 063 | [Trust, Clarity, and Calm UI Hardening](./done/063-trust-clarity-and-calm-ui-hardening.md) | Implemented — as a triage record; per-item delivery unaudited |
| 072 | [UI Component Extraction (Phase 4)](./done/072-ui-component-extraction.md) | Implemented — layer + threshold; extraction ongoing by design |
| 000 | [RFC lifecycle policy](./done/000-rfc-lifecycle-policy.md) | Implemented |
| 001 | [Core Extraction and Domain Model](./done/001-core-extraction-and-domain-model.md) | v0.23.0 |
| 002 | [Diff Engine: `similar` v3 + Normalized Diff Model](./done/002-similar-v3-diff-engine.md) | v0.23.0 |
| 003 | [Dioxus Application Shell and State Runtime](./done/003-dioxus-application-shell.md) | v0.23.0 |
| 005 | [Explorer Workspace and Paired Directory Workflow](./done/005-explorer-workspace.md) | v0.25.0 |
| 006 | [Diff/Merge Workspace and Merge Transaction Model](./done/006-diff-merge-workspace.md) | v0.26.0 |
| 007 | [Save, Session, and File Safety Policy](./done/007-save-session-file-safety.md) | v0.27.0 |
| 008 | [Directory Comparison and Background Job Model](./done/008-directory-comparison-background-jobs.md) | v0.58.0 + v0.68.0 (runner UI deferred) |
| 009 | [Settings, Theme, Localization, and Accessibility](./done/009-settings-theme-localization-accessibility.md) | v0.60.0 (settings dialog UI deferred) |
| 011 | [Workspace Session Persistence](./done/011-workspace-session-persistence.md) | v0.56.0 (tab list restore deferred to schema v2) |
| 012 | [Text Encoding, Newline, and Binary Policy](./done/012-text-encoding-newline-binary-policy.md) | v0.50.0 + v0.69.0 (footer display UI deferred) |
| 013 | [Large File, Performance, and Virtualization Strategy](./done/013-large-file-performance-virtualization.md) | v0.46.0 + v0.59.0 (row virtualization UI deferred) |
| 014 | [Search, Filter, and Navigation](./done/014-search-filter-navigation.md) | v0.43.0 (explorer filter UI deferred) |
| 015 | [Undo/Redo Transaction Log](./done/015-undo-redo-transaction-log.md) | v0.47.0 (history panel UI deferred) |
| 017 | [Error Taxonomy and Diagnostics UX](./done/017-error-taxonomy-diagnostics-ux.md) | v0.67.0 (diagnostics panel UI deferred) |
| 019 | [Command Registry, Keyboard Shortcuts, and Command Palette](./done/019-command-shortcut-palette-accessibility.md) | v0.63.0 (command palette UI deferred) |
| 020 | [Developer Architecture, CI, and Test Gates](./done/020-developer-architecture-ci-test-gates.md) | v0.48.0 + v0.73.0 |
| 021 | [Document and Result Buffer Model](./done/021-document-and-result-buffer-model.md) | v0.28.0 |
| 022 | [Directory Merge and Batch Operations](./done/022-directory-merge-and-batch-operations.md) | v0.52.0 (batch preview UI deferred) |
| 023 | [Atomic File Operations, Backup, and Restore](./done/023-atomic-file-operations-backup-restore.md) | v0.44.0 (restore picker UI deferred) |
| 024 | [Diff Visual Semantics and Decoration Contract](./done/024-diff-visual-semantics-decoration-contract.md) | v0.61.0 (renderer wiring deferred) |
| 027 | [Report Export and Session Evidence](./done/027-report-export-and-session-evidence.md) | v0.49.0 (HTML export dialog deferred) |
| 028 | [Preferences, Profiles, and Compare Options](./done/028-preferences-profiles-and-compare-options.md) | v0.50.0 + v0.66.0 (toolbar selector UI deferred) |
| 029 | [Integration with External Tools and Open With](./done/029-integration-with-external-tools-and-open-with.md) | v0.55.0 + v0.70.0 (settings UI deferred) |
| 031 | [Release Channel, Migration, and Data Compatibility](./done/031-release-channel-migration-and-data-compatibility.md) | v0.51.0 |
| 032 | [Text Editing Operation Model and Editor Truth Boundary](./done/032-text-editing-operation-model-and-editor-truth-boundary.md) | v0.62.0 (EditBuffer dispatch deferred) |
| 033 | [Three-Way Merge Model](./done/033-three-way-merge-model.md) | v0.40.0 (conflict workspace UI deferred) |
| 034 | [Conflict Resolution Workspace](./done/034-conflict-resolution-workspace.md) | v0.64.0 (workspace UI deferred) |
| 035 | [Scroll Sync, Line Mapping, and Diff Decoration Engine](./done/035-scroll-sync-line-mapping-and-diff-decoration-engine.md) | v0.61.0 (scroll-sync wiring deferred) |
| 036 | [Live Reload, File Watcher, and External Modification Handling](./done/036-live-reload-file-watcher-and-external-modification-handling.md) | v0.53.0 + v0.71.0 (platform watcher deferred) |
| 037 | [Scalable Directory Compare Index and Incremental Refresh](./done/037-scalable-directory-compare-index-and-incremental-refresh.md) | Partially implemented (v0.42.0 + v0.58.0); index model removed 0.181.0 (F157); persistent index not planned in this form |
| 038 | [VCS Context Integration Boundary](./done/038-vcs-context-integration-boundary.md) | v0.54.0 (UI panel and JJ provider deferred) |
| 039 | [Patch Export, Apply, and Review Workflow](./done/039-patch-export-apply-and-review-workflow.md) | v0.39.0 (export only; apply deferred) |
| 054 | [Explorer Tree-View and Interaction Model](./done/054-explorer-tree-view-and-interaction-model.md) | v0.36.0 |
| 055 | [Breadcrumb Path Navigation](./done/055-breadcrumb-path-navigation.md) | v0.36.0 |
| 056 | [Ignore Patterns for Files and Directories](./done/056-ignore-patterns-for-files-and-directories.md) | v0.36.0 |
| 057 | [Settings Dialog Layout Refinements](./done/057-settings-dialog-layout-refinements.md) | v0.36.0 |
| 058 | [Spreadsheet (`.xlsx`) Structural Diff and Adapter Contract](./done/058-spreadsheet-xlsx-structural-diff.md) | v0.57.0; rows aligned by content v0.183.0 (F132, amended) |
| 059 | [Explorer and Compare UI/UX Audit Remediation](./done/059-explorer-and-compare-uiux-audit-remediation.md) | v0.41.0 (UI keyboard items deferred) |
| 062 | [Safe Batch Copy UX and Restore Manifest Integration](./done/062-safe-batch-copy-ux-and-restore-manifest.md) | v0.145.3 |
| 064 | [Compare View — Per-Pane Scroll and All-Different Coloring](./done/064-compare-view-scroll-and-coloring-fixes.md) | v0.147.0 |
| 065 | [Asynchronous Comparison and Loading-State Tabs](./done/065-async-comparison-and-loading-state-tabs.md) | v0.148.0 |
| 066 | [Binary Comparison Policy — Off by Default](./done/066-binary-comparison-policy.md) | v0.149.0 |
| 067 | [Explorer Name-Pattern Filter and Filter Checkboxes](./done/067-explorer-name-filter-and-checkboxes.md) | v0.150.0 |
| 068 | [Explorer Unaligned (Compact) View Mode](./done/068-explorer-unaligned-compact-view-mode.md) | v0.151.0; default and scroll reversed v0.185.0 (F178, amended) |
| 069 | [Explorer Layout — Compare Action and Header/Footer](./done/069-explorer-layout-compare-action-and-header-footer.md) | v0.152.0 |
| 070 | [Font Family Selector in Settings](./done/070-font-family-selector.md) | v0.152.0 |
| 071 | [UI Module Structural Redesign (Rust 2024 Hierarchy)](./done/071-ui-module-structural-redesign.md) | v0.152.0–v0.158.0 |
| 073 | [Bridge Minimisation (Phase 5)](./done/073-bridge-minimisation.md) | v0.161.0 |
| 075 | [Async Compare Identity and Load Generations](./done/075-async-compare-identity-and-generation.md) | post-v0.164.0 stabilization |
| 076 | [Versioned Runtime Settings and Session Persistence](./done/076-versioned-runtime-persistence.md) | post-v0.165.1 stabilization |
| 077 | [Git Mergetool Save-Target Model](./done/077-mergetool-save-target-model.md) | post-v0.165.1 stabilization |

## Proposed (9)

These are the RFCs not yet accepted, all from the early design phase:

- **Editor-adapter track:** RFC-004, 016, 025 and 040.
- **Platform and packaging:** RFC-010 and 026. RFC-026 is substantially
  implemented, and its remaining items require GTK or are deferred.
- **Documentation:** RFC-030, substantially implemented.
- **Governance and roadmap:** RFC-041 and 042.

RFCs from the 2026 stabilization program and later are under **Accepted** or
**Implemented**, not here.

| ID | Title | Category | Progress |
|----|-------|----------|----------|
| 004 | [Editor Adapter and CodeMirror Bridge](./proposed/004-editor-adapter-and-codemirror-bridge.md) | Editor adapter | Not started — requires GTK/WebView |
| 010 | [Packaging, Diagnostics, QA, and Release Gates](./proposed/010-packaging-diagnostics-qa.md) | Platform/packaging | Not started — requires cross-platform CI |
| 016 | [Editor Bridge Security and Contract](./proposed/016-editor-bridge-security-and-contract.md) | Editor adapter | Blocked on RFC-004 |
| 025 | [Editor Adapter Prototype and Kill Switch](./proposed/025-editor-adapter-prototype-and-kill-switch.md) | Editor adapter | Blocked on RFC-004 |
| 026 | [Cross-Platform WebView and Linux Desktop Compatibility](./proposed/026-cross-platform-webview-and-linux-desktop-compatibility.md) | Platform/packaging | **Partially shipped** — PlatformInfo, --diagnostics, troubleshooting.md |
| 030 | [User Documentation, Onboarding, and Help System](./proposed/030-user-documentation-onboarding-and-help-system.md) | Documentation | **Substantially shipped** — 18 doc files; in-app help panel deferred |
| 040 | [Editor Adapter Verification Harness and Golden Corpus](./proposed/040-editor-adapter-verification-harness-and-golden-corpus.md) | Editor adapter | Blocked on RFC-004 |
| 041 | [v1.0 Product Stabilization and RFC Governance](./proposed/041-v1-product-stabilization-and-rfc-governance.md) | Governance | 12/16 checklist items done; 4 require GTK or deferred |
| 042 | [Roadmap and RFC Execution Plan](./proposed/042-roadmap-and-rfc-execution-plan.md) | Governance | Living document — pre-GTK verification phase |

## Archive (1)

| ID | Title | Reason |
|----|-------|--------|
| 018 | [Migration Compatibility and Parity Plan](./archive/018-migration-compatibility-parity-plan.md) | Withdrawn — migration complete; superseded by delivered implementation |

## Notes

- [acceptance-test-corpus-plan](./notes/acceptance-test-corpus-plan.md)
- [core-completion-summary-v0.72](./notes/core-completion-summary-v0.72.md)
- [editor-adapter-risk-register](./notes/editor-adapter-risk-register.md)
- [editor-risk-decision-record](./notes/editor-risk-decision-record.md)
- [endringer-evaluation-v0.22.0](./notes/endringer-evaluation-v0.22.0.md)
- [feature-completion-scope-control](./notes/feature-completion-scope-control.md)
- [implementation-checklist](./notes/implementation-checklist.md)
- [implementation-gate-checklist-v0.2](./notes/implementation-gate-checklist-v0.2.md)
- [known-ui-issues](./notes/known-ui-issues.md)
- [modern-diff-merge-tools-feature-candidates](./notes/modern-diff-merge-tools-feature-candidates.md)
- [post-v1-theme-candidates-evaluation](./notes/post-v1-theme-candidates-evaluation.md)
- [proposed-rfc-backlog-writeup-v0.40](./notes/proposed-rfc-backlog-writeup-v0.40.md)
- [release-readiness-checklist-v0.3](./notes/release-readiness-checklist-v0.3.md)
- [rfc-cross-reference-matrix](./notes/rfc-cross-reference-matrix.md)
- [rfc-dependency-map-v0.2](./notes/rfc-dependency-map-v0.2.md)
- [roadmap-v0.2-refinement](./notes/roadmap-v0.2-refinement.md)
- [roadmap-v0.3-feature-completion](./notes/roadmap-v0.3-feature-completion.md)
- [roadmap-v0.4-winmerge-class-hardening](./notes/roadmap-v0.4-winmerge-class-hardening.md)
- [sheets-diff-v2-migration](./notes/sheets-diff-v2-migration.md)
- [sheets-diff-v2-questions](./notes/sheets-diff-v2-questions.md)
- [v0.4-implementation-gate-checklist](./notes/v0.4-implementation-gate-checklist.md)
- [winmerge-parity-risk-matrix](./notes/winmerge-parity-risk-matrix.md)

## Developer handoffs

Handoffs inherit the lifecycle state of their matching RFC and do not override
RFC design decisions. This list is every file under `handoffs/`.

- [RFC-023 amended, F279: a restore manifest is never replaced (handoff 160)](./handoffs/023-atomic-file-operations-backup-restore/160-rfc023-f279-manifest-never-replaced.md)
- [RFC-060 keyboard ownership tests (handoff 020)](./handoffs/060-global-keyboard-scope-and-modal-input-safety/020-rfc060-keyboard-ownership-tests.md)
- [RFC-069 promise, F263: the filter row above the path bars (handoff 149)](./handoffs/069-explorer-layout-compare-action-and-header-footer/149-rfc069-f263-the-filter-row-above-the-path-bars.md)
- [RFC-074 F23 workflow linting handoff](./handoffs/074-v1-release-stabilization-program/f23-workflow-linting-handoff.md)
- [RFC-074 F32 compare view alignment handoff](./handoffs/074-v1-release-stabilization-program/f32-compare-view-alignment-handoff.md)
- [RFC-074 F57 render check readiness and recut handoff](./handoffs/074-v1-release-stabilization-program/f57-render-check-readiness-and-recut-handoff.md)
- [RFC-074 F61 F62 session persistence handoff](./handoffs/074-v1-release-stabilization-program/f61-f62-session-persistence-handoff.md)
- [RFC-074 M2-A release mechanics handoff](./handoffs/074-v1-release-stabilization-program/m2a-release-mechanics-handoff.md)
- [RFC-074 M4-A residual correctness handoff](./handoffs/074-v1-release-stabilization-program/m4a-residual-correctness-handoff.md)
- [RFC-074 M4-B gate integrity handoff](./handoffs/074-v1-release-stabilization-program/m4b-gate-integrity-handoff.md)
- [RFC-074 M4-C1 dispositions and matrix freeze handoff](./handoffs/074-v1-release-stabilization-program/m4c1-dispositions-and-matrix-freeze-handoff.md)
- [RFC-074 M4-C2 documentation and code truth handoff](./handoffs/074-v1-release-stabilization-program/m4c2-documentation-and-code-truth-handoff.md)
- [RFC-074 M4-C3 audit cadence and cleanup handoff](./handoffs/074-v1-release-stabilization-program/m4c3-audit-cadence-and-cleanup-handoff.md)
- [RFC-074 M4-C4 matrix freeze handoff](./handoffs/074-v1-release-stabilization-program/m4c4-matrix-freeze-handoff.md)
- [RFC-074 R0 stabilization baseline handoff](./handoffs/074-v1-release-stabilization-program/r0-stabilization-baseline-handoff.md)
- [RFC-075 implementation handoff](./handoffs/075-async-compare-identity-and-generation/implementation-handoff.md)
- [RFC-076 convergence cleanup handoff](./handoffs/076-versioned-runtime-persistence/convergence-cleanup-handoff.md)
- [RFC-076 implementation handoff](./handoffs/076-versioned-runtime-persistence/implementation-handoff.md)
- [RFC-076 recovery UI and docs handoff](./handoffs/076-versioned-runtime-persistence/recovery-ui-and-docs-handoff.md)
- [RFC-076 amended, F248: the two settings migrations come out (handoff 158)](./handoffs/076-versioned-runtime-persistence/158-rfc076-f248-migrations-removed.md)
- [RFC-077 implementation handoff](./handoffs/077-mergetool-save-target-model/implementation-handoff.md)
- [RFC-078 acceptance handoff](./handoffs/078-platform-runtime-acceptance/acceptance-handoff.md)
- [RFC-078 M5 defect fixes handoff](./handoffs/078-platform-runtime-acceptance/m5-defect-fixes-handoff.md)
- [RFC-078 M5-A harness and launch cases handoff](./handoffs/078-platform-runtime-acceptance/m5a-harness-and-launch-cases-handoff.md)
- [RFC-078 M5-B interaction cases handoff](./handoffs/078-platform-runtime-acceptance/m5b-interaction-cases-handoff.md)
- [RFC-078 M5-C visual navigation and assembly handoff](./handoffs/078-platform-runtime-acceptance/m5c-visual-navigation-and-assembly-handoff.md)
- [RFC-078 restart, B4 stage A: the plan (handoff 144)](./handoffs/078-platform-runtime-acceptance/144-rfc078-b4-stage-a-the-plan.md)
- [RFC-078 restart, B4 stage B: the harnesses and a rehearsal (handoff 146)](./handoffs/078-platform-runtime-acceptance/146-rfc078-b4-stage-b-harnesses-and-rehearsal.md)
- [RFC-078 promise, F262: sign the macOS app ad hoc (handoff 148)](./handoffs/078-platform-runtime-acceptance/148-rfc078-f262-sign-the-macos-app-ad-hoc.md)
- [RFC-079 store submission automation (handoff 030)](./handoffs/079-microsoft-store-submission-automation/030-rfc079-store-submission-automation.md)
- [RFC-079 amended: build the MSIX on every release, submit by hand (handoff 140)](./handoffs/079-microsoft-store-submission-automation/140-rfc079-build-the-msix-on-every-release.md)
- [RFC-105, Store submission from the release tag (handoff 157)](./handoffs/105-microsoft-store-submission-from-the-release-tag/157-rfc105-store-submission-from-the-release-tag.md)
- [RFC-105: the Store pre-flight says why it was refused (handoff 162)](./handoffs/105-microsoft-store-submission-from-the-release-tag/162-rfc105-preflight-says-why.md)
- [RFC-096: F281, a launch whose files weren't found says so (handoff 163)](./handoffs/096-one-program-the-app-and-its-commands/163-rfc096-f281-two-paths-not-found.md)
- [RFC-080 tier 1 (handoff 039)](./handoffs/080-explorer-tiered-directory-comparison/039-rfc080-tier1.md)
- [RFC-080 file row size cap (handoff 056)](./handoffs/080-explorer-tiered-directory-comparison/056-file-row-size-cap.md)
- [RFC-080 tier 2 (handoff 060)](./handoffs/080-explorer-tiered-directory-comparison/060-rfc080-tier2.md)
- [RFC-080 amended, F256 and F259: the automatic results are heard, and a failure says why (handoff 145)](./handoffs/080-explorer-tiered-directory-comparison/145-rfc080-f256-f259-results-heard-failures-explained.md)
- [RFC-080 amended, F276: Deep Compare's unreadable files say why (handoff 159)](./handoffs/080-explorer-tiered-directory-comparison/159-rfc080-f276-deep-compare-says-why.md)
- [RFC-081 AUR publication automation (handoff 029)](./handoffs/081-aur-publication-automation/029-rfc081-aur-publication-automation.md)
- [RFC-081 amended: retire the recipe-fix path (handoff 126)](./handoffs/081-aur-publication-automation/126-rfc081-retire-recipe-fix.md)
- [RFC-081 amended: the AUR publish follows the release tag (handoff 161)](./handoffs/081-aur-publication-automation/161-rfc081-aur-follows-the-tag.md)
- [RFC-083 encoding breadth (handoff 023)](./handoffs/083-text-encoding-breadth/023-rfc083-encoding-breadth.md)
- [RFC-084 patch conformance (handoff 024)](./handoffs/084-patch-export-conformance/024-rfc084-patch-conformance.md)
- [RFC-085 XLSX resumption (handoff 022)](./handoffs/085-spreadsheet-comparison-resumption/022-rfc085-xlsx-resumption.md)
- [RFC-086 stable hunk identity (handoff 025)](./handoffs/086-stable-hunk-identity/025-rfc086-stable-hunk-identity.md)
- [RFC-087 every tab and profile by keyboard (handoff 077)](./handoffs/087-keyboard-access-to-tabs-and-profiles/077-rfc087-every-tab-and-profile-by-keyboard.md)
- [RFC-088 and RFC-089, a colour-vision setting and one bar at the top (handoff 078)](./handoffs/088-colour-vision-palette/078-rfc088-colour-vision-and-one-bar.md)
- [RFC-089 *Settings* at the end of the tab bar (handoff 105)](./handoffs/089-one-bar-at-the-top/105-rfc089-settings-at-the-end-of-the-bar.md)
- [RFC-090 replaced lines stay distinct (handoff 080)](./handoffs/090-replaced-lines-in-the-red-green-safe-palette/080-rfc090-replaced-lines-stay-distinct.md)
- [RFC-091 carry it with you (handoff 081)](./handoffs/091-portable-and-private-modes/081-rfc091-carry-it-with-you.md)
- [RFC-091, F246: settings and the session back where they belong (handoff 130)](./handoffs/091-portable-and-private-modes/130-rfc091-f246-config-path.md)
- [RFC-091, F247: every place ForskScope writes, tested against the guide (handoff 131)](./handoffs/091-portable-and-private-modes/131-rfc091-f247-write-locations.md)
- [RFC-091, F265 and F266: the temporary folder is removed (handoff 150)](./handoffs/091-portable-and-private-modes/150-rfc091-f265-f266-the-temporary-folder-is-removed.md)
- [RFC-078, F268: the web view stays quiet while idle (handoff 151)](./handoffs/078-platform-runtime-acceptance/151-rfc078-f268-the-web-view-stays-quiet-while-idle.md)
- [RFC-091, F266 and F269: on Windows a watcher removes the temporary folder (handoff 152)](./handoffs/091-portable-and-private-modes/152-rfc091-f266-f269-a-watcher-removes-the-temporary-folder.md)
- [RFC-078, F270: the web view leaves Windows' account broker alone (handoff 153)](./handoffs/078-platform-runtime-acceptance/153-rfc078-f270-the-web-view-leaves-the-account-broker-alone.md)
- [RFC-092 comparison reports (handoff 084)](./handoffs/092-comparison-reports/084-rfc092-comparison-reports.md)
- [RFC-093 crate boundaries (handoff 086)](./handoffs/093-crate-boundaries/086-rfc093-crate-boundaries.md)
- [RFC-094 headless comparison (handoff 087)](./handoffs/094-headless-comparison-for-scripts-and-agents/087-rfc094-headless-comparison.md)
- [RFC-095 stage 1, screen readers in the sandbox (handoff 089)](./handoffs/095-flatpak-on-flathub/089-rfc095-flatpak-stage-1-screen-readers.md)
- [RFC-095 stage 2, the app as a Flatpak (handoff 090)](./handoffs/095-flatpak-on-flathub/090-rfc095-flatpak-stage-2-the-app.md)
- [RFC-095 §5, the listing's screenshots and icon (handoff 092)](./handoffs/095-flatpak-on-flathub/092-rfc095-flathub-listing-assets.md)
- [RFC-095 §5, the listing's screenshots retaken for `0.198.1` (handoff 100)](./handoffs/095-flatpak-on-flathub/100-rfc095-flathub-screenshots-for-0198.md)
- [RFC-095 §5, the listing and README screenshots for `0.202.0` (handoff 120)](./handoffs/095-flatpak-on-flathub/120-rfc095-screenshot-refresh.md)
- [RFC-095 §5, the desktop entry is validated and matches the window (handoff 155)](./handoffs/095-flatpak-on-flathub/155-rfc095-desktop-entry-matches-the-window.md)
- [RFC-096 one program (handoff 091)](./handoffs/096-one-program-the-app-and-its-commands/091-rfc096-one-program.md)
- [RFC-097 stage 1, text size (handoff 095)](./handoffs/097-readable-for-everyone/095-rfc097-stage-1-text-size.md)
- [RFC-097 stage 3, visible controls (handoff 097)](./handoffs/097-readable-for-everyone/097-rfc097-stage-3-visible-controls.md)
- [RFC-097 stage 2, theme, contrast and motion (handoff 098)](./handoffs/097-readable-for-everyone/098-rfc097-stage-2-theme-contrast-motion.md)
- [RFC-097 stage 1, F244: why re-applying the zoom works, and CSS zoom (handoff 127)](./handoffs/097-readable-for-everyone/127-rfc097-f244-why-and-css-zoom.md)
- [RFC-098 layout checks in CI (handoff 101)](./handoffs/098-layout-checks-in-ci/101-rfc098-layout-checks.md)
- [RFC-099 quieter controls (handoff 103)](./handoffs/099-quieter-controls-and-ignore-lists/103-rfc099-quieter-controls.md)
- [RFC-100 bidirectional text (handoff 108)](./handoffs/100-bidirectional-text-in-diffs/108-rfc100-bidirectional-text.md)
- [RFC-101 stage A, measurement (handoff 110)](./handoffs/101-translation-groundwork/110-rfc101-stage-a-measure.md)
- [RFC-101 stage B, catalogs (handoff 114)](./handoffs/101-translation-groundwork/114-rfc101-stage-b-catalogs.md)
- [RFC-101 stage C, the pseudo-language (handoff 118)](./handoffs/101-translation-groundwork/118-rfc101-stage-c-pseudo-language.md)
- [RFC-102 stage A, the list and Windows (handoff 115)](./handoffs/102-messages-that-need-attention-are-heard/115-rfc102-stage-a.md)
- [RFC-102 stage B, focus and the live region (handoff 116)](./handoffs/102-messages-that-need-attention-are-heard/116-rfc102-stage-b.md)
- [RFC-102 §3, F242: the Explorer's status on Windows (handoff 128)](./handoffs/102-messages-that-need-attention-are-heard/128-rfc102-f242-explorer-region.md)
- [RFC-103, stepping through changes, with F245 first (handoff 129)](./handoffs/103-stepping-through-changes/129-rfc103-stepping-through-changes.md)
- [RFC-104, tabs you can tell apart (handoff 134)](./handoffs/104-tabs-you-can-tell-apart/134-rfc104-tabs-you-can-tell-apart.md)
- [RFC-009 promise, F251: Tab stays inside an open dialog (handoff 135)](./handoffs/009-settings-theme-localization-accessibility/135-rfc009-f251-dialog-focus.md)
- [RFC-009 promise, F257: every Explorer row is heard (handoff 141)](./handoffs/009-settings-theme-localization-accessibility/141-rfc009-f257-explorer-rows-heard.md)
- [RFC-009 promise, F261: every drop-down has a name (handoff 147)](./handoffs/009-settings-theme-localization-accessibility/147-rfc009-f261-every-drop-down-named.md)
- [RFC-102 §3, F242 and F254: does the hidden region's shape decide what Windows hears? (handoff 137)](./handoffs/102-messages-that-need-attention-are-heard/137-rfc102-f242-f254-region-shape.md)
- [RFC-102 §3 and RFC-080 §6, F242: measure what the Explorer does announce (handoff 138)](./handoffs/102-messages-that-need-attention-are-heard/138-rfc102-f242-what-the-explorer-announces.md)

Only current, reviewed, implementation-useful companion documents for an RFC
belong here, and each directory corresponds to an existing RFC number (RFC-000
§ *Companion handoffs*, § *Optional CI invariants*). Handoffs for register
findings, review notes and in-progress coordination are working documents and
are kept outside the repository.
