# Aksharam Architecture

## Module Overview

- [src/brand.rs](../src/brand.rs): Centralized application identity (`Aksharam`, `aksharam`, `അ`, `io.github.s488u.aksharam`), classification (`Editor` / `Text Editor`), repository & issue links, theme-adaptive footer helper, and `env!("CARGO_PKG_VERSION")` single-source versioning.
- [src/main.rs](../src/main.rs): Application entry point, Windows release GUI subsystem & `SetCurrentProcessExplicitAppUserModelID`, `ThemeAwareAssets` (`icons/aksharam.png` + dark-mode thin stroke resolver), CLI flag handling (`--no-session`, `--version`, `--about`, `--help`, `--`, file args via `parse_cli_args`), single-instance forwarding by default, restored window maximized/normal size bounds (skipped for `--no-session`), and platform-appropriate window decorations (`None` on Windows with `TitleBar::title_bar_options()`, `WindowDecorations::Client` on Linux).
- [src/ipc.rs](../src/ipc.rs): Cross-platform single-instance IPC — Unix-domain socket on Linux/Unix (`$XDG_RUNTIME_DIR/aksharam/ipc.sock`) and nonce-authenticated loopback TCP on Windows (`%LOCALAPPDATA%\Aksharam\ipc.port`) — forwarding files opened from CLI/file manager into the existing main session window by default (bypassed when `--no-session` opens a separate simple window).
- [src/app.rs](../src/app.rs): Root `AksharamApp` state & UI, `SettingsView` modal (including reworked About screen with bug reporting), custom floating Find & Replace bar, inline header rename, animated Vault sidebar, dialog spam guards (`file_dialog_open`), and debounced config/session persistence.
- [src/themes.rs](../src/themes.rs): Built-in Light & Dark theme presets, custom accent color overrides, `CustomTheme` definitions, hex color parsing, crisp corner radii (`6 px`/`8 px`), fast scrollbar fade motion, and synchronized `Theme::update` application.
- [src/shortcuts.rs](../src/shortcuts.rs): `ShortcutAction` registry, user override map (`ShortcutConfig`), keystroke validation (`KeyBinding::load`), and safe runtime re-registration preserving framework bindings (`!starts_with("aksharam::")`).
- [src/config.rs](../src/config.rs): Persistent JSON configuration (`$XDG_CONFIG_HOME/Aksharam/config.json` with legacy `NotePad` read fallback), `is_first_run()` detection, managing theme preset/custom themes, accent override, Vault path, default/last save directories, auto-save timing, editor options (including clamped `editor_horizontal_padding`), animations, status path visibility, tab save-status indicator visibility (`show_tab_save_indicator`), file extension visibility (`show_file_extensions`), remembered window state (`window_state`: maximized + normal size), and shortcuts.
- [src/vault.rs](../src/vault.rs): Vault folder tree scanner (`scan_vault_tree`), display name extension formatting (`display_entry_name`), live filesystem watcher (`VaultWatcher`), vault search (`search_vault_entries`), filename validation (`validate_entry_name`), `resolve_implicit_save_dir` / `existing_untitled_indices_in_dir` vault-first Untitled targeting, `build_sidebar_rows` / `rename_stem_selection_len` inline sidebar create/rename helpers, drag-and-drop move (`move_entry`), and safe rename helpers.
- [src/session.rs](../src/session.rs): Low-wear session manifest and per-tab draft storage (`$XDG_DATA_HOME/Aksharam/session.json` + `drafts/<id>.txt` with automatic legacy migration), plus `SessionStore::disabled()` for isolated `--no-session` windows (collapsed sidebar, never reads or modifies persisted session or `sidebar_open`).
- [src/editor_tab.rs](../src/editor_tab.rs): Per-tab document state (`TabDocument`) wrapping GPUI `EditorState`, `pending_save_dir` deferred target folder, `lowest_unused_untitled_index` / `occupied_untitled_index` gap-reclaiming `Untitled-N` numbering, `display_label` extension-aware tab/header formatting, dirty revision tracking, custom scratch titles, and live stats.
- [src/markdown.rs](../src/markdown.rs): Lightweight live syntax styling and link detection for `.md` files.
- [src/edge_scrollbar.rs](../src/edge_scrollbar.rs) & [src/window_controls.rs](../src/window_controls.rs): Edge-hugging scrollbar, overflow-aware editor bottom fade helper (`editor_bottom_fade_alpha`), platform titlebar control selector (`titlebar_controls_mode`: native `TitleBar` controls with `WindowControlArea` on Windows, Fitts-law `EdgeWindowControls` on Linux CSD), and window control geometry helpers.
- [src/setting_slider.rs](../src/setting_slider.rs): Reusable `SettingSlider` component combining `gpui-component`'s `Slider`, a fixed-width value readout, and an optional Reset action.
- [src/stats.rs](../src/stats.rs): Zero-allocation `Rope` word, character, line, and cursor coordinate computation.
- [src/fs_util.rs](../src/fs_util.rs): Atomic temp-file + `fs::rename` writes and FNV-1a content hashing to avoid redundant SSD writes.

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
3. **Unified Untitled Creation (Explicit vs Implicit)**: Creating an Untitled file explicitly inside a folder (e.g. *New Untitled Here*) immediately writes `<dir>/Untitled-<N>.txt` on disk even if empty. Implicit Untitled tabs (`Ctrl+N`, `+`, startup empty tab) capture the currently focused vault location (`pending_save_dir`, using a focused folder, a focused file's parent folder, or the vault root) at creation time and stay ephemeral while empty and unrenamed; they save automatically (and on `Ctrl+S`) once non-empty or renamed without opening a system dialog. The system save dialog is reserved for **Save As** (`Ctrl+Shift+S`).
4. **Revision & Hash Gating**: File-backed tabs only write when `edit_revision != last_disk_save_revision`; clean file-backed tabs are not duplicated into `drafts/`, and dirty/untitled drafts skip writes when `content_hash` matches `persisted_draft_hash`.
5. **Atomic Writes & Clean Exit**: Writes go through sibling `.tmp` + `sync_all()` + `rename()`, and pending state flushes synchronously on `Ctrl+Q` and `on_window_should_close`.

## Windows Support & Packaging

- **Window Controls & Subsystem**: Uses `gpui-component`'s built-in `TitleBar` window controls (`WindowControlArea::Min / Max / Close`, enabling Windows 11 Snap Layouts) via `titlebar_controls_mode`, hides the release console window via `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`, and sets `AppUserModelID = io.github.s488u.aksharam` via `SetCurrentProcessExplicitAppUserModelID` to match the installer shortcut.
- **Resources & Manifest** ([build.rs](../build.rs), [packaging/windows/aksharam.manifest](../packaging/windows/aksharam.manifest)): Embeds the `.ico` icon, PE `VERSIONINFO` populated from `Cargo.toml`, Common Controls v6, Per-Monitor DPI v2 scaling, and long-path awareness.
- **Installer** ([packaging/windows/aksharam.iss](../packaging/windows/aksharam.iss)): Per-user Inno Setup 6 installer (`%LOCALAPPDATA%\Programs\Aksharam\`, no admin prompt required) creating the Start Menu shortcut, optional Desktop shortcut, optional Explorer *"Open with Aksharam"* context menu, optional `.txt`/`.md` associations, and a clean uninstaller.
- **CI & Local Testing**: [.github/workflows/windows-ci.yml](../.github/workflows/windows-ci.yml) runs `cargo test --locked`, builds the release binary, validates embedded PE `VersionInfo`, compiles the Inno Setup installer, and runs a silent install/uninstall smoke test on `windows-latest`. [.github/workflows/release.yml](../.github/workflows/release.yml) publishes both `setup` and `portable` `.exe` artifacts. On Linux, downloaded `.exe` builds can be smoke-tested manually with `wine Aksharam-<ver>-portable-windows-x86_64.exe` (note: GPU/Direct3D support in Wine varies by system).
