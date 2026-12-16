# NotePad Design System

NotePad is built on **GPUI** (`gpui-kit` / `gpui-component`) with an editorial, calm, web-like desktop aesthetic designed for fast day-to-day writing on Linux.

## 1. Design Principles

- **Editorial Calm**: Generous writing margins, clean typography, and zero IDE clutter (line numbers are off by default and toggleable).
- **Clear Visual Hierarchy**: Distinct surfaces separate chrome (titlebar, vault sidebar, tab bar) from the active writing canvas.
- **Unambiguous Controls**: Single entry point for Settings, borderless inline rename for the active filename, and zero overlapping/clipped elements.
- **Accessible Motion**: Smooth transitions by default with a first-class toggle (`Animations`) backed by `ReduceMotionPreference`.

---

## 2. Color Tokens

Themes are applied via `Theme::change(...)` followed by `Theme::update(cx, ...)` in `src/app.rs` (`apply_theme`) so `Theme::colors`, `Theme::tokens`, scrollbars, and Base overlays stay synchronized.

### Light Theme (Editorial Paper)

| Token | Hex | Role |
| :--- | :--- | :--- |
| `background` | `#FFFFFF` | Active editor canvas & right pane of Settings |
| `foreground` | `#18181B` | Primary ink text |
| `muted_foreground` | `#71717A` | Secondary labels, stats, icons |
| `title_bar` | `#F8F8FA` | Unified top header bar |
| `tab_bar` | `#F4F4F6` | Tab strip & floating status pill surface |
| `tab_active` | `#FFFFFF` | Selected folder tab (seamless with canvas) |
| `sidebar` | `#F3F4F6` | Vault explorer & Settings navigation rail |
| `sidebar_accent` | `#E5E7EB` | Active vault item & hover pill |
| `border` | `#E4E5EA` | 1px hairline dividers |
| `primary` | `#2563EB` | Active controls, indicators, primary buttons |

### Dark Theme (Neutral Charcoal Grey)

Designed with pure neutral greys (`R == G == B`) and zero midnight-blue tint.

| Token | Hex | Role |
| :--- | :--- | :--- |
| `background` | `#1E1E1E` | Active editor canvas & right pane of Settings |
| `foreground` | `#E5E5E5` | Primary text |
| `muted_foreground` | `#909090` | Secondary labels, stats, icons |
| `title_bar` | `#161616` | Unified top header bar |
| `tab_bar` | `#181818` | Tab strip & floating status pill surface |
| `tab_active` | `#1E1E1E` | Selected folder tab (seamless with canvas) |
| `sidebar` | `#171717` | Vault explorer & Settings navigation rail |
| `sidebar_accent` | `#272727` | Active vault item & hover pill |
| `border` | `#2E2E2E` | 1px hairline dividers |
| `primary` | `#D4D4D4` | Neutral silver primary accent (`#171717` foreground) |

---

## 3. Typography & Radii

- **Editor Font**: Proportional system UI font by default for comfortable note-taking, with an optional **Monospace Font** switch in Settings (`Appearance -> Monospace Font`).
- **Default Font Size**: `16 px` (adjustable between `12 px` and `28 px` via `Ctrl+=`, `Ctrl+-`, `Ctrl+0`, or Settings).
- **Corner Radii**:
  - `radius`: `8 px` (buttons, inputs, sidebar rows, floating status pill top-left corner)
  - `radius_lg` / `window_radius`: `12 px` (client-decorated window frame, modal dialogs)

---

## 4. Layout & Component Anatomy

### Unified Header (`TitleBar`, `46 px`)
- **Client-Side Decorations**: `WindowDecorations::Client` integrates Linux window controls directly into the header bar without a duplicate compositor titlebar.
- **Icon Sizing**: `17 px–18 px` Lucide icons inside `Medium` (`32 px`) hit targets.
- **Event Isolation**: Left and right toolbar groups (`#tb-left-group`, `#tb-right-group`) stop click/mouse-down propagation so rapid double-clicks on buttons (such as creating two tabs via New Tab) never bubble to `#title-bar`'s double-click maximize handler. Only double-clicking empty spacer regions maximizes/restores the window.
- **Inline Editable Filename**: Clicking the active filename opens a borderless single-line `Input` (`appearance(false)`, `bordered(false)`, `focus_bordered(false)`) with a subtle bottom accent line. `Enter` commits the rename on disk (or custom scratch title), and `Escape` cancels cleanly.

### Vault Sidebar (`248 px`, collapsible via `Ctrl+B`)
- **Vault Header (`40 px`)**: Displays the active Vault folder name (click to switch Vault) plus New Note, New Folder, and Refresh actions.
- **Tree Navigation**: Displays subdirectories (expand/collapse) and text files sorted folders-first, alphabetically. Right-click context menus support Open, New Note Here, New Subfolder, Rename, and Delete.
- **Gradient Fade Footer**: The scrollable tree carries `pb_16` bottom clearance and sits beneath an absolute bottom container (`#sb-settings`) topped with a `28 px` vertical gradient fade (`transparent -> theme.sidebar`) so scrolling items fade smoothly behind the Settings button instead of clipping abruptly.

### Tab Bar (`TabVariant::Folder`)
- Seamless Chrome-style folder tabs (`tab_active == background`) with no overflow down-arrow (`.menu(false)`).
- Supports **Middle-Click** to close any tab, inline `×` close button, dirty indicator dot, right-click context menu, and double-click on empty tab-strip space to maximize/restore.

### Editor Canvas & Obsidian-Style Corner Status Pill
- **Writing Canvas**: Full-bleed `Editor` with `px_8 pt_5 pb_10` padding, soft wrap enabled by default, and built-in Find/Replace (`Ctrl+F` / `Ctrl+H`).
- **Bottom-Right Floating Pill**: Anchored at the bottom-right corner of the editor pane (`rounded_tl(8 px)`, hairline top/left border), displaying word count, character count, `Ln X, Col Y`, and auto-save status icon without spanning under the sidebar.
- **Optional File Path Pill**: Disabled by default (`show_status_bar_path = false`) to keep the canvas clean; can be enabled under **Settings → Saving & Status**.

### Two-Column Settings Modal (`760 × 500 px`)
- Centered modal `Dialog` with `.p_0()` and `close_button(false)`.
- **Left Navigation Rail (`208 px`)**: Category tabs (`Appearance`, `Vault & Files`, `Saving & Status`, `Shortcuts`) with a `3 px` primary indicator bar and version footer.
- **Right Detail Pane**: Section header with subtitle and top-right `×` close button, hairline-separated setting rows (`setting_row`), and a bottom-right `Close` button.

---

## 5. Accessibility & Motion

- **Reduced Motion**: Controlled via **Settings → Appearance → Animations** (`AppConfig::animations_enabled`).
- Toggling this updates `gpui_kit::base::reduce_motion::set_reduce_motion_preference` (`Allow` vs `Reduce`), which automatically disables springs, sheet/dialog transitions, switch animations, and custom sidebar reveal animations across the application.
