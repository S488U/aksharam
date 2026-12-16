# NotePad Architecture

## Module Overview

- [src/main.rs](file:///home/sabbu/Projects/NotePad/src/main.rs): Application entry point, `AllAssets` registration, `WindowDecorations::Client` setup, and CLI file argument forwarding.
- [src/app.rs](file:///home/sabbu/Projects/NotePad/src/app.rs): Root `NotePadApp` state & UI, `SettingsView` modal, custom floating Find & Replace bar, inline header rename, animated Vault sidebar, dialog spam guards (`file_dialog_open`), and debounced config/session persistence.
- [src/themes.rs](file:///home/sabbu/Projects/NotePad/src/themes.rs): Built-in Light & Dark theme presets, custom accent color overrides, `CustomTheme` definitions, hex color parsing, crisp corner radii (`6 px`/`8 px`), fast scrollbar fade motion (`650 ms` idle + `220 ms` exit), and synchronized `Theme::update` application.
- [src/shortcuts.rs](file:///home/sabbu/Projects/NotePad/src/shortcuts.rs): `ShortcutAction` registry, user override map (`ShortcutConfig`), keystroke validation (`KeyBinding::load`), and safe runtime re-registration preserving framework bindings.
- [src/config.rs](file:///home/sabbu/Projects/NotePad/src/config.rs): Persistent JSON configuration (`$XDG_CONFIG_HOME/notepad/config.json`) managing theme preset/custom themes, accent override, Vault path, default/last save directories, auto-save timing, editor options (wrap, line numbers, indent guides, editor margins), animations, status path visibility, and shortcuts.
- [src/vault.rs](file:///home/sabbu/Projects/NotePad/src/vault.rs): Vault folder tree scanner (`scan_vault_tree`), filename validation (`validate_entry_name`), conflict-free deferred note naming (`next_unique_note_name`, `unique_target_path`), drag-and-drop move (`move_entry`), and safe rename helpers.
- [src/session.rs](file:///home/sabbu/Projects/NotePad/src/session.rs): Low-wear session manifest and per-tab draft storage (`$XDG_DATA_HOME/notepad/session.json` + `drafts/<id>.txt`).
- [src/editor_tab.rs](file:///home/sabbu/Projects/NotePad/src/editor_tab.rs): Per-tab document state (`TabDocument`) wrapping GPUI `EditorState`, `pending_save_dir` deferred target folder, dirty revision tracking, custom scratch titles, and live stats.
- [src/stats.rs](file:///home/sabbu/Projects/NotePad/src/stats.rs): Zero-allocation `Rope` word, character, line, and cursor coordinate computation.
- [src/fs_util.rs](file:///home/sabbu/Projects/NotePad/src/fs_util.rs): Atomic temp-file + `fs::rename` writes and FNV-1a content hashing to avoid redundant SSD writes.

## Smart Save Folder Priority

`AppConfig::preferred_save_dir()` resolves the initial directory for Save/Save As dialogs in order:
1. `last_save_dir` (when `remember_last_save_dir` is enabled and the folder exists)
2. `default_save_dir` (user-configured fallback folder)
3. `vault_dir` (active Vault folder)
4. System `Documents` / `Home` directory

Whenever a file is saved or opened, `record_saved_file_dir` updates `last_save_dir` so consecutive saves stay in the active folder without re-browsing.

## SSD-Friendly Persistence & Non-Blocking UI

1. **Debounced Config Writes**: UI toggles update in-memory state immediately and schedule `schedule_config_save` (`350 ms` debounce on a background executor) so `sync_all()` never stalls UI switches such as Monospace Font or Theme.
2. **Debounced Session & Auto-Save**: Typing bumps `persistence_epoch` and schedules a background timer (`auto_save_delay_ms`, default `2500 ms`) instead of writing per keystroke.
3. **Deferred Empty-Note Creation**: Creating a Vault note opens a deferred in-memory tab (`pending_save_dir`) without writing an empty file to disk; a file is materialized only once non-empty data is written or the user explicitly renames it in the header.
4. **Revision & Hash Gating**: File-backed tabs only write when `edit_revision != last_disk_save_revision`; clean file-backed tabs are not duplicated into `drafts/`, and dirty/untitled drafts skip writes when `content_hash` matches `persisted_draft_hash`.
5. **Atomic Writes & Clean Exit**: Writes go through sibling `.tmp` + `sync_all()` + `rename()`, and pending state flushes synchronously on `Ctrl+Q` and `on_window_should_close`.
