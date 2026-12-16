use gpui_kit::{Action, App, KeyBinding};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutAction {
    NewTab,
    OpenFile,
    SaveFile,
    SaveFileAs,
    CloseTab,
    NextTab,
    PrevTab,
    FindInTab,
    ReplaceInTab,
    ToggleSidebar,
    ToggleTheme,
    ToggleWordWrap,
    ToggleLineNumbers,
    ToggleIndentGuides,
    ToggleFullscreen,
    OpenSettings,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    QuitApp,
}

impl ShortcutAction {
    pub const ALL: &'static [Self] = &[
        Self::NewTab,
        Self::OpenFile,
        Self::SaveFile,
        Self::SaveFileAs,
        Self::CloseTab,
        Self::NextTab,
        Self::PrevTab,
        Self::FindInTab,
        Self::ReplaceInTab,
        Self::ToggleSidebar,
        Self::ToggleTheme,
        Self::ToggleWordWrap,
        Self::ToggleLineNumbers,
        Self::ToggleIndentGuides,
        Self::ToggleFullscreen,
        Self::OpenSettings,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::ZoomReset,
        Self::QuitApp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NewTab => "New Tab",
            Self::OpenFile => "Open File",
            Self::SaveFile => "Save",
            Self::SaveFileAs => "Save As",
            Self::CloseTab => "Close Tab",
            Self::NextTab => "Next Tab",
            Self::PrevTab => "Previous Tab",
            Self::FindInTab => "Find",
            Self::ReplaceInTab => "Find & Replace",
            Self::ToggleSidebar => "Toggle Vault Sidebar",
            Self::ToggleTheme => "Toggle Dark / Light",
            Self::ToggleWordWrap => "Toggle Word Wrap",
            Self::ToggleLineNumbers => "Toggle Line Numbers",
            Self::ToggleIndentGuides => "Toggle Indent Guides",
            Self::ToggleFullscreen => "Toggle Fullscreen",
            Self::OpenSettings => "Open Settings",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::ZoomReset => "Reset Zoom",
            Self::QuitApp => "Quit",
        }
    }

    pub fn default_binding(self) -> &'static str {
        match self {
            Self::NewTab => "ctrl-n",
            Self::OpenFile => "ctrl-o",
            Self::SaveFile => "ctrl-s",
            Self::SaveFileAs => "ctrl-shift-s",
            Self::CloseTab => "ctrl-w",
            Self::NextTab => "ctrl-tab",
            Self::PrevTab => "ctrl-shift-tab",
            Self::FindInTab => "ctrl-f",
            Self::ReplaceInTab => "ctrl-h",
            Self::ToggleSidebar => "ctrl-b",
            Self::ToggleTheme => "ctrl-shift-t",
            Self::ToggleWordWrap => "alt-z",
            Self::ToggleLineNumbers => "ctrl-shift-l",
            Self::ToggleIndentGuides => "ctrl-shift-i",
            Self::ToggleFullscreen => "f11",
            Self::OpenSettings => "ctrl-,",
            Self::ZoomIn => "ctrl-=",
            Self::ZoomOut => "ctrl--",
            Self::ZoomReset => "ctrl-0",
            Self::QuitApp => "ctrl-q",
        }
    }

    pub fn key_name(self) -> &'static str {
        match self {
            Self::NewTab => "new_tab",
            Self::OpenFile => "open_file",
            Self::SaveFile => "save_file",
            Self::SaveFileAs => "save_file_as",
            Self::CloseTab => "close_tab",
            Self::NextTab => "next_tab",
            Self::PrevTab => "prev_tab",
            Self::FindInTab => "find_in_tab",
            Self::ReplaceInTab => "replace_in_tab",
            Self::ToggleSidebar => "toggle_sidebar",
            Self::ToggleTheme => "toggle_theme",
            Self::ToggleWordWrap => "toggle_word_wrap",
            Self::ToggleLineNumbers => "toggle_line_numbers",
            Self::ToggleIndentGuides => "toggle_indent_guides",
            Self::ToggleFullscreen => "toggle_fullscreen",
            Self::OpenSettings => "open_settings",
            Self::ZoomIn => "zoom_in",
            Self::ZoomOut => "zoom_out",
            Self::ZoomReset => "zoom_reset",
            Self::QuitApp => "quit_app",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ShortcutConfig {
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
}

impl ShortcutConfig {
    pub fn get(&self, action: ShortcutAction) -> String {
        self.overrides
            .get(action.key_name())
            .cloned()
            .unwrap_or_else(|| action.default_binding().to_string())
    }

    pub fn set(&mut self, action: ShortcutAction, binding: String) {
        if binding == action.default_binding() {
            self.overrides.remove(action.key_name());
        } else {
            self.overrides.insert(action.key_name().to_string(), binding);
        }
    }

    pub fn reset_all(&mut self) {
        self.overrides.clear();
    }
}

/// Validates and re-registers all `aksharam::*` keybindings while keeping GPUI Component's
/// built-in bindings (Input, Dialog, Menu, Sheet, etc.) intact.
pub fn apply_keybindings<F>(shortcuts: &ShortcutConfig, cx: &mut App, make_action: F)
where
    F: Fn(ShortcutAction) -> Box<dyn Action>,
{
    let framework_bindings: Vec<KeyBinding> = cx
        .key_bindings()
        .borrow()
        .bindings()
        .filter(|b| !b.action().name().starts_with("aksharam::"))
        .cloned()
        .collect();

    let mut notepad_bindings = Vec::new();
    for &action in ShortcutAction::ALL {
        let key_str = shortcuts.get(action);
        if let Ok(binding) = KeyBinding::load(&key_str, make_action(action), None, false, None, cx) {
            notepad_bindings.push(binding);
        }
    }

    // Secondary aliases for convenience (ctrl-pagedown / ctrl-pageup / ctrl-+).
    if let Ok(b) = KeyBinding::load(
        "ctrl-pagedown",
        make_action(ShortcutAction::NextTab),
        None,
        false,
        None,
        cx,
    ) {
        notepad_bindings.push(b);
    }
    if let Ok(b) = KeyBinding::load(
        "ctrl-pageup",
        make_action(ShortcutAction::PrevTab),
        None,
        false,
        None,
        cx,
    ) {
        notepad_bindings.push(b);
    }
    if let Ok(b) = KeyBinding::load(
        "ctrl-+",
        make_action(ShortcutAction::ZoomIn),
        None,
        false,
        None,
        cx,
    ) {
        notepad_bindings.push(b);
    }

    cx.clear_key_bindings();
    cx.bind_keys(framework_bindings);
    cx.bind_keys(notepad_bindings);
}

pub fn validate_keystroke_string(raw: &str, cx: &App, dummy_action: Box<dyn Action>) -> bool {
    KeyBinding::load(raw.trim(), dummy_action, None, false, None, cx).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_config_overrides_and_resets_cleanly() {
        let mut cfg = ShortcutConfig::default();
        assert_eq!(cfg.get(ShortcutAction::ToggleFullscreen), "f11");

        cfg.set(ShortcutAction::NewTab, "ctrl-t".to_string());
        assert_eq!(cfg.get(ShortcutAction::NewTab), "ctrl-t");

        cfg.set(ShortcutAction::NewTab, "ctrl-n".to_string());
        assert!(cfg.overrides.is_empty());

        cfg.set(ShortcutAction::ToggleFullscreen, "f12".to_string());
        cfg.reset_all();
        assert_eq!(cfg.get(ShortcutAction::ToggleFullscreen), "f11");
    }
}
