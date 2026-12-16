# NotePad Design System

NotePad is built on **GPUI** (`gpui-kit` / `gpui-component`) with an editorial, calm, web-like desktop aesthetic designed for fast day-to-day writing on Linux.

## 1. Design Principles

- **Editorial Calm**: Generous writing margins, clean typography, and zero IDE clutter (line numbers and indentation guides are off by default and toggleable).
- **Clear Visual Hierarchy**: Distinct surfaces separate chrome (titlebar, vault sidebar, tab bar) from the active writing canvas.
- **Unambiguous Controls**: Single entry point for Settings, single New Tab triggers (`+` in TabBar, `New Note` in Vault, `Ctrl+N`), borderless inline filename rename, and zero overlapping/clipped elements.
- **Accessible Motion**: Center fade-in dialogs (`DialogEntrance::Fade`) and smooth sidebar transitions by default, with an **Animations** toggle backed by `ReduceMotionPreference`.

---

## 2. Theme Presets, Custom Accent & Theme Builder

Implemented in [src/themes.rs](file:///home/sabbu/Projects/NotePad/src/themes.rs) and applied via `Theme::change(...)` + `Theme::update(cx, ...)` so `Theme::colors`, `Theme::tokens`, scrollbars, and Base overlays stay synchronized.

### Built-in Presets
- **Light**: `Editorial Light` (`#FFFFFF` / `#F3F4F6`, `#2563EB` accent), `Warm Paper` (`#FBF7EE`), `Catppuccin Latte` (`#EFF1F5`)
- **Dark**: `Charcoal Grey` (`#1E1E1E` / `#171717`, neutral `R == G == B` palette with `#D4D4D4` accent), `Nord` (`#2E3440`), `Catppuccin Mocha` (`#1E1E2E`), `Gruvbox Dark` (`#282828`), `Dracula` (`#282A36`), `Tokyo Night` (`#1A1B26`)

### Custom Accent & Theme Builder
- **Custom Accent Colour**: Swatch picker (`Blue`, `Indigo`, `Violet`, `Rose`, `Amber`, `Emerald`, `Teal`, `Silver`) plus custom `#RRGGBB` hex override applied over any preset or custom theme, with automatic foreground contrast (`contrasting_fg`).
- **Custom Theme Builder**: Users can define, save, apply, and delete named custom themes (`CustomTheme`) with independent hex values for `background`, `sidebar`, `surface`, `border`, `foreground`, `muted_foreground`, and `accent`, plus Light/Dark base mode.

---

## 3. Typography, Radii & Corners

- **Editor Font**: Proportional system UI font by default for comfortable note-taking, with a **Monospace Font** switch (`cached_mono_font` resolved once at startup to eliminate toggle lag).
- **Default Font Size**: `16 px` (adjustable between `12 px` and `28 px`).
- **Consistent Corner Clipping**:
  - `radius`: `8 px` (buttons, inputs, sidebar rows, floating status pill top-left corner)
  - `radius_lg` / `window_radius`: `12 px` (client-decorated window frame and modal dialogs)
  - Both the root window container and `Dialog` surfaces apply `.rounded(...)` paired with `.overflow_hidden()` so inner backgrounds never bleed square pixels behind rounded borders.

---

## 4. Layout & Component Anatomy

### Unified Header (`TitleBar`, `46 px`)
- **Client-Side Decorations**: `WindowDecorations::Client` integrates Linux window controls directly into the header bar (`F11` toggles fullscreen via `window.toggle_fullscreen()`).
- **Event Isolation**: Left and right toolbar groups (`#tb-left-group`, `#tb-right-group`) stop click/mouse-down propagation so rapid double-clicks on buttons never bubble to `#title-bar`'s double-click maximize handler.
- **Inline Editable Filename**: Clicking the active filename opens a borderless `Input` (`appearance(false)`, `bordered(false)`, `focus_bordered(false)`) with a subtle bottom accent line. `Enter` or blur commits, `Escape` cancels.

### Vault Sidebar (`248 px`, collapsible via `Ctrl+B`)
- Displays the active Vault folder tree (expandable directories, New Note, New Folder, Refresh, right-click context menus).
- Scrollable area includes `pb_16` bottom clearance beneath a `28 px` vertical gradient fade (`transparent -> theme.sidebar`) above the pinned `Settings` row.

### Tab Bar (`TabVariant::Folder`)
- Seamless Chrome-style folder tabs (`tab_active == background`) with `.menu(false)` (no overflow down-arrow), **Middle-Click** to close, inline `×` close button, dirty dot, and double-click on empty tab-strip space to maximize/restore.

### Editor Canvas & Obsidian-Style Corner Status Pill
- Full-bleed `Editor` with `px_8 pt_5 pb_10` margins, soft wrap on, line numbers and indentation guides off by default (`show_line_numbers`, `show_indent_guides`).
- **Bottom-Right Floating Pill**: Anchored at the bottom-right corner of the editor pane (`rounded_tl(8 px)`, hairline top/left border) showing word count, char count, `Ln X, Col Y`, and auto-save status icon.
- **Optional File Path Pill**: Disabled by default (`show_status_bar_path = false`); toggleable in **Settings → Saving & Status**.

### Two-Column Settings Modal (`880 × 600 px`)
- Centered modal `Dialog` with `DialogEntrance::Fade`, `.p_0()`, `.overflow_hidden()`, top-right `×` close button, and no redundant bottom footer button.
- **Left Rail (`216 px`)**: `Appearance`, `Themes & Accent`, `Vault & Files`, `Saving & Status`, `Shortcuts`, and `About` pinned at the bottom.
- **Right Pane**: Section header with subtitle and scrollable body (`overflow_y_scrollbar()`).

---

## 5. Accessibility, Shortcuts & Motion

- **Editable Shortcuts** ([src/shortcuts.rs](file:///home/sabbu/Projects/NotePad/src/shortcuts.rs)): Every NotePad action can be re-bound live in **Settings → Shortcuts** via keystroke recording (`Escape` cancels) and persisted in `config.json` without clearing `gpui-component` internal bindings.
- **Reduced Motion**: **Settings → Appearance → Animations** toggles `set_reduce_motion_preference` (`Allow` vs `Reduce`), disabling springs, fade transitions, and sidebar reveal animations across the app.
