# NotePad Architecture

## Module Overview

- [src/main.rs](file:///home/sabbu/Projects/NotePad/src/main.rs): Application entry point, `AllAssets` registration, `WindowDecorations::Client` setup, and CLI file argument forwarding.
- [src/app.rs](file:///home/sabbu/Projects/NotePad/src/app.rs): Root `NotePadApp` state & UI, keyboard shortcuts, `SettingsView` modal, inline header rename, Vault sidebar rendering, and debounced persistence loop.
- [src/config.rs](file:///home/sabbu/Projects/NotePad/src/config.rs): Persistent JSON configuration (`$XDG_CONFIG_HOME/notepad/config.json`) managing theme, Vault path, default/last save directories, auto-save timing, editor typography, animations, and status bar visibility.
- [src/vault.rs](file:///home/sabbu/Projects/NotePad/src/vault.rs): Vault folder tree scanner (`scan_vault_tree`), filename validation (`validate_entry_name`), unique note creation, and safe rename helpers.
- [src/session.rs](file:///home/sabbu/Projects/NotePad/src/session.rs): Low-wear session manifest and per-tab draft storage (`$XDG_DATA_HOME/notepad/session.json` + `drafts/<id>.txt`).
- [src/editor_tab.rs](file:///home/sabbu/Projects/NotePad/src/editor_tab.rs): Per-tab document state (`TabDocument`) wrapping GPUI `EditorState`, dirty revision tracking, custom scratch titles, and live stats.
- [src/stats.rs](file:///home/sabbu/Projects/NotePad/src/stats.rs): Zero-allocation `Rope` word, character, line, and cursor coordinate computation.
- [src/fs_util.rs](file:///home/sabbu/Projects/NotePad/src/fs_util.rs): Atomic temp-file + `fs::rename` writes and FNV-1a content hashing to avoid redundant SSD writes.

## Smart Save Folder Priority

`AppConfig::preferred_save_dir()` resolves the initial directory for Save/Save As dialogs in order:
1. `last_save_dir` (when `remember_last_save_dir` is enabled and the folder exists)
2. `default_save_dir` (user-configured fallback folder)
3. `vault_dir` (active Vault folder)
4. System `Documents` / `Home` directory

Whenever a file is saved or opened, `record_saved_file_dir` updates `last_save_dir` so consecutive saves stay in the active folder without re-browsing.

## SSD-Friendly Auto-Save & Session Persistence

1. **Debounced Timer**: Typing bumps `persistence_epoch` and schedules a background timer (`auto_save_delay_ms`, default `2500 ms`) instead of writing per keystroke.
2. **Revision Check**: File-backed tabs only write to disk when `edit_revision != last_disk_save_revision`.
3. **Content-Hash Drafts**: Clean file-backed tabs do not copy contents into `drafts/`. Dirty or untitled tabs hash their content (`content_hash`) and skip disk writes when the hash matches `persisted_draft_hash`.
4. **Atomic Writes & Clean Exit**: Writes go through sibling `.tmp` + `sync_all()` + `rename()`, and pending state flushes cleanly on `Ctrl+Q` and `on_window_should_close`.
