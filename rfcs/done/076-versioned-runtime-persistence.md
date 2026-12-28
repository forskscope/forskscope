# RFC 076: Versioned Runtime Settings and Session Persistence

**Status.** Implemented (Milestone M2-B)
**Amended 2026-12-28** (F248, at the end; accepted by the owner the same day): v0 support ends in `0.207.0`, and F246's relocation with it. Handoff 158.
**Amended by RFC-091 (shipped in `0.193.0`).** Where settings and session live is now resolved once at startup: installed (here), portable (`forskscope-data` beside the program, or `--data-dir`), or private (`--private`, nothing kept). See [RFC-091](../accepted/091-portable-and-private-modes.md).
**Note (0.189.0, F67).** `explorer_roots` below was never written with a value nor read, and was removed from `PersistedSessionV2` in 0.189.0. A file from an older build that still has the key loads unchanged. `active_tab` is now written and restored. See `CHANGELOG.md` 0.189.0.
**Tracks.** Release-stabilization audit finding B2.
**Touches.** Core persistence/settings/session models, UI settings/session
adapters, config-file migration, user-visible recovery, and runtime-path tests.

## Amendment — 2026-08-03: core-v1 support withdrawn

**The core schema-v1 migration path is removed from this RFC's scope.** Every
clause below that commits to importing, migrating, or testing core-v1 envelopes
is superseded by this amendment. UI schema v0 support is unaffected and remains
mandatory.

**Why.** v1 was specified in RFC-031, implemented in `forskscope-core`, and
never wired to the running application. Verified over the full history of the
UI crate:

```sh
git log -S "UserSettings"     -- crates/forskscope-ui/   # no commits
git log -S "WorkspaceSession" -- crates/forskscope-ui/   # no commits
```

`app_json_settings::ConfigManager` was the settings path from the earliest
architecture commits until RFC-076 patch 4 replaced it. No released version ever
produced a v1 file, so no user configuration of that shape can exist. Supporting
it costs a permanently public second settings model, a second session model, and
an envelope layer whose own documented contract is untrue — for a file that
cannot occur.

**Residual risk, bounded.** A hand-built v1 file would load as `Corrupt`:
preserved untouched, reported to the user, never overwritten. That is the same
handling any unrecognised file receives, so removal cannot cause data loss.

**Consequences.** The v1 DTOs, `migrate_from_v1`, and the RFC-031
`VersionedEnvelope`/`SchemaName`/`MigrationPolicy` types become removable, along
with `UserSettings` and `WorkspaceSession` and their companion types. A routing
input declaring `schema_version = 1` is `Corrupt`, not a migration candidate.
This is executed as the convergence-cleanup patch in the M2-B sequence.

Approved by the project owner, 2026-08-03.

## Summary

ForskScope will have one canonical persisted settings contract and one
canonical persisted session contract, both owned by `forskscope-core` and
wrapped in `VersionedEnvelope`. The UI may keep transient view state, but it
will not define an independent disk schema.

Existing production plain-JSON files will be imported as legacy UI schema v0.
The already-implemented core settings/session envelopes are schema v1 and will
be migrated rather than reinterpreted. The converged runtime schemas are v2.
Unknown future envelope versions will be rejected visibly and preserved
unchanged. Migration writes will use backup plus atomic replacement.

## Problem

The core contains tested versioned models, while the running UI serializes
duplicate `AppSettings` and `SessionState` structs directly through
`app_json_settings`. Consequently:

- core schema/migration tests do not exercise production persistence;
- future schemas and corrupt files can silently reset to defaults;
- UI fields and core fields can drift;
- the documented compatibility contract is not true for actual users.

## Goals

- Make core the canonical owner of settings/session disk schemas.
- Preserve every currently persisted UI setting during migration.
- Import the current plain JSON format without user intervention.
- Migrate existing core schema-v1 envelopes without treating them as v2.
- Reject unknown future schemas without overwriting them.
- Distinguish first run, legacy migration, corruption, and future-version cases.
- Test the exact repository/load/save path used by the application.
- Keep platform config-directory selection in the UI/infrastructure layer.

## Non-goals

- Persist open document contents, merge buffers, undo history, or credentials.
- Introduce a database or background synchronization.
- Store platform config paths inside core.
- Redesign the Settings UI except for required recovery messages.
- Recover arbitrary malformed JSON. Corruption is reported and preserved.

## Ownership boundary

`forskscope-core` owns:

- schema names and versions;
- canonical serializable payloads;
- validation and default values;
- v0-to-current migration;
- future-schema rejection;
- load/save result taxonomy.

The UI/infrastructure layer owns:

- locating `settings.json` and `session.json`;
- presenting recovery choices;
- mapping canonical settings to Dioxus display choices when necessary;
- triggering persistence after deliberate changes.

The file repository accepts explicit paths, which keeps core tests isolated
from the host's real config directory.

## Canonical schemas

Use serde-backed payloads and envelope parsing. Add `serde` and `serde_json` to
`forskscope-core`; they are local serialization dependencies and introduce no
network data flow.

### Settings schema v2

Schema v2 is a superset of settings represented by either the shipping UI
model or the existing core `UserSettings` v1 model. This prevents convergence
from silently discarding core fields that are not yet wired to the UI.

```rust
pub struct PersistedSettingsV2 {
    pub theme: ThemeId,
    pub density: Density,
    pub language: LocaleId,
    pub diff_font_size: u32,
    pub ui_font_family: FontFamilySetting,
    pub diff_font_family: DiffFontFamilySetting,
    pub context_lines: usize,
    pub show_line_numbers: bool,
    pub wrap_long_lines: bool,
    pub last_left_dir: Option<PathBuf>,
    pub last_right_dir: Option<PathBuf>,
    pub profiles: Vec<PersistedDiffProfileV2>,
    pub active_profile: usize,
    pub ignore_extensions: String,
    pub ignore_dirs: String,
    pub explorer_compact: bool,
    pub enable_binary_comparison: bool,
    pub remember_explorer_dirs: bool,
    pub newline_policy: NewlinePolicy,
    pub performance: PerformanceLimits,
    pub restore_session: bool,
    pub recent_limit: usize,
}

pub enum DiffFontFamilySetting {
    SystemMono,
    SystemSans,
    SystemSerif,
    CourierNew,
    Consolas,
}

pub struct PersistedDiffProfileV2 {
    pub name: String,
    pub whitespace: WhitespaceMode,
    pub newlines: NewlineCompareMode,
    pub case: CaseSensitivity,
    pub inline_mode: InlineMode,
    pub algorithm: DiffAlgorithm,
    pub built_in: bool,
}
```

Before implementation, reconcile this payload with `UserSettings`. The chosen
end state is one public canonical domain type plus private version-specific
payload DTOs. Do not keep both a core `UserSettings` and a UI `AppSettings`
that each claim disk ownership. UI-only enums become projections of core types
or are removed after the runtime switch. The core domain must represent all
five currently selectable diff-font families; `CourierNew` and `Consolas`
cannot be normalized to `SystemMono` during migration. The existing core
appearance font and shipping UI diff font remain separate fields because they
have different documented scopes.

Validation normalizes invalid indexes/ranges without dropping otherwise valid
fields:

- font size: clamp to the supported UI range;
- context lines: clamp to the supported range;
- empty profile list: restore built-in defaults;
- active profile: clamp to a valid index;
- built-in profiles: recreate canonical built-ins, then append valid custom
  profiles without duplicate IDs/names according to the existing policy.

### Session schema v2

The canonical payload stores restorable path state, not live task identity or
unsaved content:

```rust
pub struct PersistedSessionV2 {
    pub tabs: Vec<PersistedComparePairV2>,
    pub active_tab: Option<usize>,
    pub explorer_roots: Option<PersistedDirectoryPairV2>,
}

pub struct PersistedComparePairV2 {
    pub left: PathBuf,
    pub right: PathBuf,
}

pub struct PersistedDirectoryPairV2 {
    pub left: PathBuf,
    pub right: PathBuf,
}
```

`active_tab` is a validated ordering hint, not a durable identity. RFC-075's
`CompareTabId` and `LoadGeneration` are runtime concurrency tokens and are
always freshly allocated on restore. Existing core-v1 `SessionId`/`TabId`
values are accepted by the v1 migration DTO but are not copied into v2. Dirty
flags, merge buffers, and mergetool output targets are not restored because the
session file has no content needed to reconstruct them safely. CLI startup
arguments continue to take precedence over session restore.

This deliberately narrows the runtime session domain to restorable paths. The
RFC-011 status note and core documentation must be amended to record that its
v1 identity-rich model is a legacy migration input, while v2 is the canonical
runtime persistence contract.

## Envelope contract

Each file uses:

```json
{
  "schema_name": "settings",
  "schema_version": 2,
  "app_version": "0.x.y",
  "created_unix": 0,
  "updated_unix": 0,
  "payload": {}
}
```

Replace or harden the current hand-written JSON field extraction so escaped
strings, nested payloads, and unfamiliar fields are handled by a real JSON
parser. Unknown fields in a known schema are ignored. An unknown schema name or
newer version is not treated as defaults.

## Load result taxonomy

```rust
pub enum PersistenceLoad<T> {
    Missing { defaults: T },
    Current { value: T },
    MigratedLegacy { value: T, source_backup_required: bool },
    MigratedVersion { value: T, from: u32 },
    FutureVersion { schema: String, version: u32 },
    Corrupt { detail: PersistenceError },
}
```

User-facing behavior:

- `Missing`: start with defaults; no warning.
- `Current`: load normally.
- `MigratedLegacy`/`MigratedVersion`: load the migrated value; show a single
  informational notice after the migration is durably written.
- `FutureVersion`: do not overwrite; show an incompatibility dialog offering
  Exit, Continue with temporary defaults, or choose a different config file
  location if that capability is later approved. Continuing must not save over
  the future file.
- `Corrupt`: preserve the file; offer temporary defaults and reveal/copy the
  path. Any reset is an explicit confirmed action that creates a backup.

## Migration inputs and routing

Parse the top-level object once with `serde_json`, then route without guessing:

| Input | Detection | Action |
|---|---|---|
| UI settings/session v0 | no `schema_name`; exact legacy DTO matches | migrate to v2 |
| ~~Core settings envelope v1~~ | ~~`schema_name = settings`, version 1~~ | **Superseded by the 2026-08-03 amendment — version 1 is `Corrupt`, not a migration candidate** |
| ~~Core session envelope v1~~ | ~~`schema_name = session`, version 1~~ | **Superseded by the 2026-08-03 amendment — version 1 is `Corrupt`, not a migration candidate** |
| Current envelope v2 | matching schema name and version 2 | validate and load |
| Future envelope | matching schema name and version greater than 2 | preserve and return `FutureVersion` |
| Wrong schema name or malformed recognized input | any | preserve and return `Corrupt`/schema mismatch |

Unversioned legacy detection occurs only when the top-level object lacks
`schema_name`. Deserialize exact legacy DTOs corresponding to the current UI
structs:

- `LegacyAppSettingsV0`;
- `LegacySessionStateV0` with `tabs: Vec<(String, String)>`.

Do not infer a legacy format from partially matching arbitrary JSON. A failure
to deserialize a recognized legacy candidate is `Corrupt`, not defaults.

Core-v1 migration rules are explicit:

- settings preserve appearance, diff, file, performance, and locale fields;
- the single v1 core compare profile becomes the selected v2 profile and
  canonical built-ins are added without replacing its values;
- session file/directory roots become their corresponding v2 path state;
- any parseable v1 diff/binary/XLSX tab paths are preserved as compare pairs;
- v1 IDs, timestamps, error-tab messages, and dirty summaries are not carried
  forward because they are not sufficient to restore unsaved content safely;
- every deliberate discard is asserted in migration tests and documented in
  the RFC-011 compatibility note.

Field precedence is source-specific rather than “last value wins”:

| v2 field group | UI-v0 source | Core-v1 source |
|---|---|---|
| theme, locale, diff font size | matching active UI fields | appearance/locale fields |
| UI/diff font families | exact five-way UI diff-font value; UI font defaults | core appearance font; diff font defaults to the corresponding system family |
| profiles | every UI profile plus selected index | one exact selected core profile plus canonical built-ins |
| display/diff behavior | context and explorer fields; other fields default | density, line-number, wrapping, newline, and performance fields |
| file/session policy | remembered directories, ignores, binary, remember flag | restore-session and recent-limit fields |

A field absent from one source receives the canonical default; it is never
allowed to overwrite a value actually represented by that source.

On first durable rewrite:

1. read and validate the legacy source;
2. write `<name>.migration-tmp` in the same directory;
3. flush according to the selected save contract;
4. copy original to `<name>.pre-v2.bak` without overwriting an existing backup;
5. atomically replace the original where the platform supports it;
6. retain the backup path in the success result for diagnostics.

The implementation must reuse or generalize core safe-file primitives rather
than creating an unrelated unsafe writer.

## Repository API

Introduce explicit-path repositories, for example:

```rust
pub struct SettingsRepository { path: PathBuf }
pub struct SessionRepository { path: PathBuf }

impl SettingsRepository {
    pub fn load(&self) -> Result<PersistenceLoad<UserSettings>, PersistenceError>;
    pub fn save(&self, value: &UserSettings) -> Result<PersistenceSave, PersistenceError>;
}
```

The UI creates repositories from the platform config directory. Production
code no longer calls `ConfigManager<AppSettings>` or
`ConfigManager<SessionState>` directly.

## UI integration

- Replace UI-owned serializable settings with the canonical core type or a
  non-serializing view adapter.
- Route every deliberate settings change through one persistence service.
- Session save/restore uses `SessionRepository`.
- Failed saves are visible and do not masquerade as success.
- Temporary-default mode carries a `persistence_write_disabled` flag so later
  effects cannot overwrite a future/corrupt source accidentally.
- Restore continues to skip a pair only when both paths are absent, matching
  current behavior.

## Test design

### Core schema tests

- settings/session current envelope round-trip;
- legacy v0 fixtures import every field exactly;
- existing core-v1 settings fixtures migrate every represented field;
- existing core-v1 session fixtures preserve all restorable path state;
- future version returns `FutureVersion` and leaves bytes unchanged;
- unknown schema name is rejected;
- malformed JSON returns `Corrupt` and leaves bytes unchanged;
- unknown fields in current payload are tolerated;
- invalid ranges/indexes normalize predictably;
- migration backup is created and original bytes are preserved there;
- failed migration write leaves original intact.

Commit sanitized fixture files representing the exact current plain JSON shape.
They must contain only temporary test paths, never real user paths.

### Runtime-path tests

- application settings loader consumes a legacy fixture and returns the same
  user-visible settings;
- UI persistence writes an envelope, not plain `AppSettings` JSON;
- session restore reads the envelope and opens only eligible path pairs;
- future schema selects temporary defaults with writes disabled;
- explicit reset creates a backup before replacement.

These tests must call the functions used by `App`, not only lower-level core
parsers.

## Compatibility

- Existing plain settings/session files from every released version are
  supported as UI schema v0. This is the only legacy format users can have and
  its support is mandatory.
- ~~Existing core settings/session envelope fixtures remain supported as schema
  v1 migration inputs~~ — **withdrawn by the 2026-08-03 amendment**; no released
  version ever wrote one.
- New files use schema v2. A file declaring schema version 1 is reported as
  `Corrupt`: preserved, never overwritten, never silently defaulted.
- Downgrading to v0.164 after migration may not understand the envelope; the
  `.pre-v2.bak` file provides recovery. Document this before release.
- Unknown future versions are never silently downgraded.

## Security and privacy

The schemas store local paths and preferences, not file content or secrets.
Migration must not print full paths in general logs. Diagnostics may show the
config file location only under the existing privacy policy. No network or
authentication surface is introduced.

## Implementation sequence

1. Add serde-backed envelope plus v0/v1/v2 payload DTOs and fixtures in core.
2. Implement routing, validation, both migration paths, and load taxonomy.
3. Implement explicit-path repositories and safe migration writes.
4. Add runtime adapter tests before changing `App`.
5. Migrate UI settings load/save and remove duplicate serialization ownership.
6. Migrate UI session load/save.
7. Converge the data model: remove the v1 path and the RFC-031 envelope types
   per the 2026-08-03 amendment, and drop the version suffix from the canonical
   module and types so a future schema version renames nothing. This precedes
   the recovery UI and documentation so neither is written against names and
   models that are about to change.
8. Add recovery UI and write-disable protection.
9. Update docs, requirements mapping, and threat model.

## Acceptance criteria

- The running app reads and writes versioned settings/session envelopes.
- Every current UI setting survives a legacy migration test.
- ~~Existing core-v1 settings/session envelopes migrate without schema
  reinterpretation~~ — **withdrawn by the 2026-08-03 amendment**. Replaced by:
  the v1 models, `migrate_from_v1`, and the RFC-031 envelope types are removed,
  and exactly one canonical persisted model per document remains in core.
- Future and corrupt schemas are preserved and visibly reported.
- No production path calls plain `ConfigManager<AppSettings/SessionState>`.
- Runtime-path tests exercise the same functions invoked at startup/effects.
- Migration backup/atomicity behavior is tested on Linux and exercised during
  RFC-078 on Windows and macOS.
- Core and UI no longer contain competing persisted settings/session models.
- RFC-011 and core documentation distinguish legacy persisted IDs from
  RFC-075's fresh runtime-only compare/load identity.

## Implementation outcome

Implemented across six reviewed patches:

- **Patch 1** (`5054000`) added the serde-backed envelope and v0/v1/v2 payload
  DTOs, migration routing, and the `PersistenceLoad` taxonomy in core.
- **Patch 2** (`b710e7f`) added the explicit-path `SettingsRepository`/
  `SessionRepository` and the atomic backup-then-write migration commit.
- **Patch 3** (`9abafab`, with review 037 N1's stale-caller-conflict guard)
  added the runtime adapters (`resolve_and_commit`) that durably commit a
  legacy migration and report `SettingsRuntimeOutcome`/`SessionRuntimeOutcome`.
- **Patch 4** (`2a26f09`, with review 041 C1's CLI-mode session-write-disable
  fix) switched `forskscope-ui` production load/save onto the new
  repositories, retiring `app_json_settings::ConfigManager`.
- **Patch 5** (`62c61f8`) executed the convergence cleanup committed to by the
  2026-08-03 amendment: the core-v1 DTOs, `migrate_from_v1`, and the RFC-031
  `VersionedEnvelope` types were removed, and `persist::v2` was renamed to
  `persist::schema` so a future schema version renames nothing.
- **Patch 6** added the recovery UI: blocking dialogs (not toasts) for
  `Incompatible`, `CorruptPreserved`, and `Migrated(Failed)`, with real
  behavior for all four `RecoveryDialogAction` variants — including a new
  `reset_with_backup` repository method that backs up a corrupt file under a
  distinct `.reset.bak` name before an explicit, user-confirmed reset — plus
  this threat-model, RFC-011, and user-documentation update.

This closes release-stabilization finding B2 and Milestone M2-B. Every
acceptance criterion above is met: the running app reads and writes versioned
envelopes exclusively through the core repositories; legacy UI-v0 settings and
session files migrate with a `.pre-v2.bak` backup; future-version and corrupt
files are preserved byte-identical and reported to the user rather than
silently defaulted; core and UI no longer contain competing persisted models.
It does not by itself make the v1/public release Go: RFC-077 and RFC-078,
integrated gates, platform evidence, and the final architecture decision
remain outstanding.

## Alternatives considered

### Wrap existing UI JSON without reconciling models

Rejected: it would preserve duplicate ownership and leave core tests detached
from production.

### Treat all parse failures as defaults

Rejected: it can silently erase future-version or corrupt user configuration.

### Delete and recreate on migration

Rejected: it violates reversibility and downgrade recovery.

### Database persistence

Rejected as unnecessary complexity for two small local documents.

## Dependencies

- Parent: RFC-074.
- May proceed independently of RFC-075 with coordinated ownership of UI state
  files.
- Platform migration behavior is accepted under RFC-078.

## Amendment, 2026-12-28: v0 support ends, and F246's relocation with it (F248)

**Status: accepted by the owner 2026-12-28:** Q1 yes, Q2 (a), Q3 yes, all as recommended. Handoff 158. For `0.207.0`. The owner had set
F248's removal for the first release on or after 2027-01-01 (2026-12-01, restated 2026-12-26),
and dropped that date gate on 2026-12-28: the release is cut when its content is ready.

**Why.** The owner's rule, now in `CONTRIBUTING.md`: every migration ships with its removal
condition and is removed in a named release, with a CHANGELOG line. The guide keeps a
manual-recovery note. Two migrations in this layer have reached their date:
- **The v0 import.** `settings/legacy.rs`, and the session's `migrate_from_v0`. In since
  `0.166.0` (2026-08-08).
- **F246's relocation,** `persist::schema::relocate`. In since `0.204.0` (2026-12-01).

**Who is affected.** Only people who skip every release that converted their files:
- **v0:** the last version they ran is `0.165.0` or earlier (2026-08-01 or before), and the
  next is `0.207.0` or later. Every version from `0.166.0` to `0.206.0` converts the file
  the first time it starts.
- **The relocation:** the last version they ran is `0.200.0`–`0.203.0`, and they skip
  `0.204.0`, `0.205.0` and `0.206.0`, a month of releases.

### The rule

1. **A file with no `schema_name` is no longer imported.**
   - It loads as `Corrupt`, with a new reason, `PersistenceError::Unversioned`.
   - It is not `UnrecognizedLegacyShape`, because the reason is known: a version this
     build no longer reads wrote the file.
   - Everything `Corrupt` already promises holds:
     - the file is kept byte for byte, never overwritten and never defaulted silently;
     - the existing recovery dialog appears;
     - changes are not saved unless the user resets, and a reset first keeps a backup.
2. **The dialog says why, in the user's language** (the message table below). This replaces
   the generic sentence for this one reason only. Every other `Corrupt` reason keeps
   today's wording.
3. **What comes out:**
   - the legacy DTOs (`LegacyAppSettingsV0`, `LegacySessionStateV0`);
   - the v0 migration functions;
   - `PersistenceLoad::MigratedLegacy`, with its one-time notice (*Your settings were
     upgraded…*) and its *could not be upgraded* dialog, for settings and session alike;
   - their tests.

   A v0 fixture stays, as the input to the new `Unversioned` test.
4. **F246's relocation comes out** (`persist::schema::relocate` and its startup call). This
   depends on Q2 below.
5. **Backups already made stay where they are.** Nothing deletes a `.pre-v2.bak` or a
   `.before-0.204` file.
6. **The record:**
   - `### Removed` lines in the CHANGELOG;
   - the guide's *Settings reset after upgrading to 0.200.0–0.203.0* entry, rewritten as
     manual steps: quit, then move `settings.json` and `session.json` up out of the second
     `forskscope` folder;
   - a new entry for a file from `0.165.0` or earlier: it isn't read, and it is kept. To
     keep those settings, run any version from `0.166.0` to `0.206.0` once, which converts
     the file, then upgrade.

### The message (RFC-101 catalog)

The title is unchanged (*Settings file could not be read* / *Session file could not be read*).
New body text, used only for `Unversioned`:

| | English | Japanese |
|---|---|---|
| Settings | `This settings file was written by ForskScope 0.165.0 or earlier, which this version no longer reads. It is kept unchanged. Changes you make this session will not be saved unless you reset it.` | `この設定ファイルは ForskScope 0.165.0 以前で書かれたもので、このバージョンでは読み込めません。ファイルはそのまま保持されています。リセットしない限り、このセッション中の変更は保存されません。` |
| Session | `This session file was written by ForskScope 0.165.0 or earlier, which this version no longer reads. It is kept unchanged. Changes you make this session will not be saved unless you reset it.` | `このセッションファイルは ForskScope 0.165.0 以前で書かれたもので、このバージョンでは読み込めません。ファイルはそのまま保持されています。リセットしない限り、このセッション中の変更は保存されません。` |

### Superseded

- *Compatibility*, first bullet. Plain files from every released version were supported
  as v0, and that support was "mandatory". Now they are supported from `0.166.0` through
  `0.206.0`. From `0.207.0` they are `Corrupt` (`Unversioned`), kept and reported.
- *Migration inputs and routing*, the v0 row. "Migrate to v2" becomes "`Corrupt`
  (`Unversioned`)".
- The 2026-08-03 amendment's sentence "UI schema v0 support is unaffected and remains
  mandatory" holds until `0.206.0`.

### Acceptance (added)

- **Before anything is removed (F248's precondition):** a runtime-path test, through the
  loaders `App` uses, feeds a settings file and a session file that today's code can't
  read (no `schema_name`, and not the legacy shape). Each must reach the recovery dialog,
  and each file's bytes must be unchanged after a start and a quit. This passes on today's
  code, which proves the path removal relies on. Unit tests alone are not enough here
  (*Runtime-path tests*, above).
- **The v0 test,** written before the removal and shown failing then, because today's code
  converts the file. A v0 settings file and a v0 session file must reach the dialog with
  `Unversioned` and the new text, in both languages, and their bytes must be unchanged.
  *(Corrected at acceptance: the proposal folded this into the precondition test, which
  can't pass before the removal.)*
- `cargo xtask i18n` passes, and the new keys exist in both catalogs.
- With Q2 (a), a test proves the app reads nothing from the doubled folder and writes
  nothing there.

### Questions for the owner

- **Q1. End v0 support in `0.207.0`, as above?** Recommended: yes.
- **Q2. F246's relocation.**
  - **(a) Remove it (recommended).** A file still in the doubled folder isn't looked at.
    The app starts as on a first run, with nothing said, and the CHANGELOG and the guide
    explain the move by hand. This is your 2026-12-01 rule as written. Those affected
    skipped three releases over a month.
  - **(b) Keep a notice only.** No move: when the doubled folder holds a file and the
    right folder holds none, a one-time notice names both paths. That is more code of the
    same kind, and it would need an end date of its own.
- **Q3. The message wording,** English and Japanese, as in the table.

### Consequences, recorded at acceptance

- **B4's P08** (`matrix-plan.md`) keeps its three choices (Exit, Continue, Reset). Only its
  first check changes in the Linux and macOS harnesses: a v0 file reaches the `Unversioned`
  dialog, with its bytes unchanged. Before, it converted the file and left a `.pre-v2.bak`
  copy. A P08 run is valid only against `0.207.0` or later.
- **`claims-inventory.md`** loses the claim that a doubled folder is moved back
  (`troubleshooting.md`). The rewritten entry is the new claim.

