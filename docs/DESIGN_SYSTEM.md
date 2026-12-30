# Aksharam Design System

Aksharam (`അ`) is built on **GPUI** (`gpui-kit` / `gpui-component`) with an editorial, calm, web-like desktop aesthetic designed for fast day-to-day writing (`Category: Editor`, `Type: Text Editor`).

## 1. Design Principles

- **Editorial Calm**: Generous writing margins, clean typography, and zero IDE clutter (line numbers and indentation guides are off by default and toggleable).
- **Clear Visual Hierarchy**: Distinct surfaces separate chrome (titlebar, vault sidebar, tab bar) from the active writing canvas.
- **Unambiguous Controls**: Single entry point for Settings, unified **Untitled** creation (explicit in Vault via *New Untitled* / *New Untitled Here*, implicit via `+` in TabBar or `Ctrl+N`), borderless inline filename rename, and zero overlapping/clipped elements.
- **Accessible Motion**: Center fade-in dialogs (`DialogEntrance::Fade`) and smooth sidebar transitions by default, with an **Animations** toggle backed by `ReduceMotionPreference`.

---

## 2. Theme Presets, Custom Accent & Theme Builder

Implemented in [src/themes.rs](../src/themes.rs) and applied via `Theme::change(...)` + `Theme::update(cx, ...)` so `Theme::colors`, `Theme::tokens` (including `slider_bar` and `slider_thumb`), scrollbars, and Base overlays stay synchronized.

### Built-in Presets
- **Light**: `Editorial Light` (`#FFFFFF` / `#F3F4F6`, `#2563EB` accent), `Warm Paper` (`#FBF7EE`), `Catppuccin Latte` (`#EFF1F5`)
- **Dark**: `Charcoal Grey` (`#1E1E1E` / `#171717`, neutral `R == G == B` palette with `#D4D4D4` accent), `Nord` (`#2E3440`), `Catppuccin Mocha` (`#1E1E2E`), `Gruvbox Dark` (`#282828`), `Dracula` (`#282A36`), `Tokyo Night` (`#1A1B26`)

### Custom Accent & Theme Builder
- **Custom Accent Colour**: Swatch picker (`Blue`, `Indigo`, `Violet`, `Rose`, `Amber`, `Emerald`, `Teal`, `Silver`), unified custom Aksharam color picker ([src/color_picker.rs](../src/color_picker.rs), `304 px` wide, `theme.background`/`theme.sidebar` chrome, zero tab switching: clickable `#RRGGBB` live preview banner → rounded pill H/S/L sliders via `SettingSlider` → quick-tone swatches, `POPUP_PRIORITY` layering, hand cursor everywhere, instant close), plus custom `#RRGGBB` hex override applied over any preset or custom theme, with automatic foreground contrast (`contrasting_fg`).
- **Custom Theme Builder**: Users can define, save, apply, and delete named custom themes (`CustomTheme`) with independent custom color pickers and `#RRGGBB` hex inputs (sharing one popover & 3 slider states) for `background`, `sidebar`, `surface`, `border`, `foreground`, `muted_foreground`, and `accent`, plus Light/Dark base mode.

---

## 3. Typography, Radii & Corners

- **Editor Font**: Proportional system UI font by default for comfortable note-taking, with a **Monospace Font** switch (`cached_mono_font` resolved once at startup to eliminate toggle lag).
- **Default Font Size**: `16 px` (adjustable between `12 px` and `28 px`).
- **Consistent Corner Clipping**:
  - `radius`: `6 px` (buttons, inputs, sidebar rows, floating status pill top-left corner)
  - `radius_lg` / `window_radius`: `8 px` (crisp client-decorated window frame and modal dialogs)
  - Root window corners (`TitleBar`, sidebar outer/inner/footer containers, editor canvas, corner status pill) and `SettingsView` rails (`rounded_tl/bl` + `rounded_tr/br` via `.content(...)`) apply matching corner radii so no child backgrounds bleed behind rounded borders.

---

## 4. Layout & Component Anatomy

### Unified Header (`TitleBar`, `46 px`)
- **Client-Side Decorations**: `WindowDecorations::Client` integrates Linux window controls directly into the header bar (`F11` toggles fullscreen via `window.toggle_fullscreen()`).
- **Sidebar Toggle Icon**: Lucide `PanelLeftClose` / `PanelLeft` icon matching the rest of the toolbar icon set, with `.cursor_pointer()` across all interactive buttons, switches, and tabs.
- **Event Isolation**: Left and right toolbar groups (`#tb-left-group`, `#tb-right-group`) stop click/mouse-down propagation so rapid double-clicks on buttons never bubble to `#title-bar`'s double-click maximize handler.
- **Inline Editable Filename**: Clicking the active filename opens a borderless `Input` (`appearance(false)`, `bordered(false)`, `focus_bordered(false)`) with a subtle bottom accent line. `Enter` or blur commits, `Escape` cancels.

### Vault Sidebar (`248 px`, collapsible via `Ctrl+B`)
- Fluidly shrinks/expands width (`248 px <-> 0 px`, `220 ms` `ease_in_out_cubic`) alongside opacity inside an `overflow_hidden()` clipper so inner items never reflow awkwardly.
- Displays the active Vault folder tree (expandable directories, New Untitled, New Folder, Refresh, right-click context menus, and **drag-and-drop file/folder moving** into any folder or onto the Vault root header via `move_entry`). Dotfiles (such as `.env`, `.gitignore`, `.txt`, `.md`) and non-binary extensions (such as `file.env`) remain visible while hidden directories (`.git`, etc.), build folders (`node_modules`, `target`, `__pycache__`), atomic temp files, and known binary formats are skipped. File extensions (e.g. `.md`, `.txt`) are hidden by default across the Vault sidebar, tab bar, dragged tab preview, and title bar header (`show_file_extensions = false`) and can be toggled on in **Settings → Vault & Files**; directories, dotfiles, and on-disk names during rename remain intact. Like VS Code's Explorer, clicking a folder focuses it (subtle highlight) and clicking a file focuses its parent folder; sidebar header **New Untitled** / **New Folder** buttons and implicit `Untitled` tabs (`Ctrl+N` / `+`) all target that active folder, and clicking blank space in the sidebar clears focus back to the vault root. Creating files, creating folders, and renaming files/folders from the sidebar all happen **inline** inside a `32 px` row matching the tree indentation (`24 px` border-highlighted input; new files pre-fill `Untitled-<N>` without showing `.txt` and default to `.txt` when saved unless an explicit extension like `.md` is given, while manual rename shows the full on-disk filename with the stem pre-selected; `Enter` commits, `Escape` cancels, untouched/empty blur cancels without creating stray files). Expanding collapsed target folders and committing creates/renames update the sidebar tree synchronously in place so rows never blink or jump. Implicit `Untitled` tabs stay ephemeral while empty and unrenamed and auto-save directly to the captured folder once edited or renamed. The system save dialog is reserved for **Save As** (`Ctrl+Shift+S`).
- Scrollable area includes `pb_16` bottom clearance beneath a `28 px` vertical gradient fade (`transparent -> theme.sidebar`) above the pinned `Settings` row.

### Tab Bar (`TabVariant::Folder`)
- Seamless Chrome-style folder tabs (`tab_active == background`) with `.menu(false)` (no overflow down-arrow), **drag-and-drop tab reordering** (`DraggedTab`), **Middle-Click** to close, inline `×` close button, **Right-Click → Rename** (for both focused and unfocused tabs), optional dirty dot (`show_tab_save_indicator = true`, toggleable in **Settings → Saving & Status**), and double-click on empty tab-strip space to maximize/restore.

### Editor Canvas, Scrollbars & Floating Find/Replace
- Full-bleed edge-to-edge `BaseEditor` (`0 px` outer wrapper padding) so vertical and horizontal scrollbars sit flush against the pane edges, paired with internal `editor_paddings` (`20 px` top, `40 px` bottom, and configurable horizontal padding defaulting to `32 px`, clamped to `10 px..=160 px` in `2 px` steps via the reusable `SettingSlider` component in **Settings → Appearance → Horizontal Padding**), a full-width overflow-aware bottom gradient fade (`32 px` `transparent -> theme.background` rendered on the outer editor canvas beneath the status pills via `editor_bottom_fade_alpha`), and snappy `gpui_base::Theme` scrollbar fade (`650 ms` idle + `220 ms` exit).
- **Compact Floating Find & Replace Bar**: Custom top-right floating card (`#floating-find-bar`, `404 px` wide, `160 ms` `ease_out_cubic` fade-in) driven by `EditorState`'s headless search APIs (`set_search_query`, `next_search_match`, `previous_search_match`, `replace_current_search_match`, `replace_all_search_matches`) with live `N/M` count, `Aa` case toggle, `ab` whole-word toggle, prev/next arrows, and collapsible Replace row (`Enter`/`Shift+Enter`/`Escape`). `Ctrl+F` opens Find-only (collapsing Replace and focusing Find); `Ctrl+H` expands Replace and focuses Replace when a search query is already present or populated from selection (otherwise focusing Find). Toggling the Replace chevron moves focus to the newly revealed Replace input or back to Find.
- **Bottom-Right Floating Pill**: Anchored at the bottom-right corner of the editor pane (`rounded_tl(8 px)`, hairline top/left border) showing word count, char count, `Ln X, Col Y`, and auto-save status icon.
- **Optional File Path Pill**: Disabled by default (`show_status_bar_path = false`); toggleable in **Settings → Saving & Status**.

### First-Run Welcome Screen (Full-Window)
- Shown once on first launch when no `config.json` (or legacy `NotePad/config.json`) exists yet; skipped in `--no-session` and `--about` launches.
- Full-window calm canvas (minimal titlebar with Light/Dark theme toggle + window controls only; sidebar, tab bar, and editor stay hidden and `Documents` is not scanned until setup completes). Can only be exited through its explicit action buttons (**Create Vault**, **Open Vault**, or **Skip (use Documents)**).
- Uses a centered `468 px` layout with the `56 px` app icon header and two clear stacked option cards: **Create a new vault** (folder name input defaulting to `Aksharam`, live path preview, `Change...` parent picker, and primary **Create Vault**) and **Open an existing folder** (native folder picker showing the chosen path before confirming with **Open Vault**), plus **Skip (use Documents)** at the bottom.

### Two-Column Settings Modal (`880 × 580 px`)
- Centered modal `Dialog` with `DialogEntrance::Fade`, `.p_0()`, `.content(...)` zero-gap layout, top-right `×` close button, and no redundant bottom footer button.
- **Left Rail (`216 px`)**: `Appearance`, `Themes & Accent`, `Vault & Files`, `Saving & Status`, `Shortcuts`, and `About` pinned at the bottom.
- **Right Pane**: Section header with subtitle and scrollable body (`overflow_y_scrollbar()`).
- **About Section**: Non-scrolling layout with the standard Settings header (`About Aksharam` + `"App version, source links, and local paths."`), a centered identity block in the middle space (`64 px` app icon, `Aksharam` title, plain click-to-copy `Version <ver>` text, `APP_DESCRIPTION` tagline, and matched outlined **GitHub** and **Report a Bug** buttons), and bottom-anchored click-to-copy **Config File** and **Active Vault** path rows above a footer with underlined clickable **S488U** and **MIT License** links.

---

## 5. Accessibility, Shortcuts & Motion

- **Editable Shortcuts** ([src/shortcuts.rs](../src/shortcuts.rs)): Every Aksharam action (`aksharam::*`) can be re-bound live in **Settings → Shortcuts** via keystroke recording (`Escape` cancels) and persisted in `config.json` without clearing `gpui-component` internal bindings.
- **Reduced Motion**: **Settings → Appearance → Animations** toggles `set_reduce_motion_preference` (`Allow` vs `Reduce`), disabling springs, fade transitions, and sidebar reveal animations across the app.
