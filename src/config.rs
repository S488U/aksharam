use crate::fs_util::atomic_write_if_changed;
use crate::shortcuts::ShortcutConfig;
use crate::themes::CustomTheme;
use anyhow::Result;
use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppThemeMode {
    Light,
    Dark,
}

impl Default for AppThemeMode {
    fn default() -> Self {
        Self::Light
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWindowState {
    pub maximized: bool,
    pub width: f32,
    pub height: f32,
}

impl Default for SavedWindowState {
    fn default() -> Self {
        Self {
            maximized: false,
            width: Self::DEFAULT_WIDTH,
            height: Self::DEFAULT_HEIGHT,
        }
    }
}

impl SavedWindowState {
    pub const MIN_WIDTH: f32 = 640.0;
    pub const MIN_HEIGHT: f32 = 460.0;
    pub const DEFAULT_WIDTH: f32 = 1160.0;
    pub const DEFAULT_HEIGHT: f32 = 760.0;

    /// Returns a clamped `(width, height)` falling back to defaults for non-finite values.
    pub fn sanitized_size(&self) -> (f32, f32) {
        let w = if self.width.is_finite() && self.width > 0.0 {
            self.width.max(Self::MIN_WIDTH)
        } else {
            Self::DEFAULT_WIDTH
        };
        let h = if self.height.is_finite() && self.height > 0.0 {
            self.height.max(Self::MIN_HEIGHT)
        } else {
            Self::DEFAULT_HEIGHT
        };
        (w, h)
    }

    /// Updates saved window state from observed geometry.
    /// Preserves the normal (unmaximized) size while maximized or fullscreen.
    /// Returns `true` if any persisted value changed.
    pub fn update_from_bounds(
        &mut self,
        maximized: bool,
        fullscreen: bool,
        width: f32,
        height: f32,
    ) -> bool {
        let mut changed = false;
        if !fullscreen && self.maximized != maximized {
            self.maximized = maximized;
            changed = true;
        }
        if !maximized && !fullscreen && width.is_finite() && height.is_finite() {
            let next_w = width.max(Self::MIN_WIDTH).round();
            let next_h = height.max(Self::MIN_HEIGHT).round();
            if (self.width - next_w).abs() >= 1.0 || (self.height - next_h).abs() >= 1.0 {
                self.width = next_w;
                self.height = next_h;
                changed = true;
            }
        }
        changed
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: AppThemeMode,
    /// Active built-in preset id (e.g. "editorial-light", "charcoal-grey", "nord", ...).
    pub theme_id: Option<String>,
    /// Optional hex accent override (e.g. "#2563EB").
    pub custom_accent: Option<String>,
    /// Name of active user-built custom theme, if selected.
    pub active_custom_theme: Option<String>,
    /// Saved custom themes built by the user.
    pub custom_themes: Vec<CustomTheme>,
    /// User-configured explicit default save directory (used if set, or as fallback).
    pub default_save_dir: Option<PathBuf>,
    /// Root folder for the Vault sidebar explorer. Falls back to default_save_dir / Documents.
    pub vault_dir: Option<PathBuf>,
    /// Most recent directory where the user saved a file.
    pub last_save_dir: Option<PathBuf>,
    /// When true, saving a file in a folder makes that folder the default for the next save.
    pub remember_last_save_dir: bool,
    /// Automatically save file-backed dirty tabs after idle typing.
    pub auto_save: bool,
    /// Debounce delay in milliseconds before auto-save writes to disk (reduces SSD wear).
    pub auto_save_delay_ms: u64,
    /// Restore open tabs and unsaved scratch notes on startup.
    pub restore_session: bool,
    /// Wrap long lines in the editor.
    pub word_wrap: bool,
    /// Show line numbers in the editor gutter.
    pub show_line_numbers: bool,
    /// Show indentation guide lines in the editor (off by default).
    pub show_indent_guides: bool,
    /// Use generous inner text padding in the editor canvas (on by default).
    pub editor_padding: bool,
    /// Show the left Vault sidebar.
    pub sidebar_open: bool,
    /// Use monospace font instead of proportional UI font.
    pub monospace_font: bool,
    /// Enable UI animations (can be turned off for accessibility / reduced motion).
    pub animations_enabled: bool,
    /// Show the file path and action hint in the editor bottom-left status area (off by default).
    pub show_status_bar_path: bool,
    /// Show file extensions (e.g. .md, .txt) in the Vault sidebar (off by default).
    pub show_file_extensions: bool,
    /// Show the unsaved/dirty status dot in tabs (on by default).
    pub show_tab_save_indicator: bool,
    /// Editor font size in pixels.
    pub font_size: f32,
    /// User-editable keyboard shortcut overrides.
    pub shortcuts: ShortcutConfig,
    /// Remembered window maximized state and normal (unmaximized) size.
    pub window_state: SavedWindowState,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: AppThemeMode::Light,
            theme_id: Some("editorial-light".to_string()),
            custom_accent: None,
            active_custom_theme: None,
            custom_themes: Vec::new(),
            default_save_dir: None,
            vault_dir: None,
            last_save_dir: None,
            remember_last_save_dir: true,
            auto_save: true,
            auto_save_delay_ms: 2500,
            restore_session: true,
            word_wrap: true,
            show_line_numbers: false,
            show_indent_guides: false,
            editor_padding: true,
            sidebar_open: true,
            monospace_font: false,
            animations_enabled: true,
            show_status_bar_path: false,
            show_file_extensions: false,
            show_tab_save_indicator: true,
            font_size: 16.0,
            shortcuts: ShortcutConfig::default(),
            window_state: SavedWindowState::default(),
        }
    }
}

impl AppConfig {
    pub fn effective_preset_id(&self) -> &str {
        if let Some(id) = &self.theme_id {
            return id.as_str();
        }
        match self.theme {
            AppThemeMode::Light => "editorial-light",
            AppThemeMode::Dark => "charcoal-grey",
        }
    }
    /// Resolves the directory to pre-select in Open/Save dialogs.
    ///
    /// Priority:
    /// 1. `last_save_dir` (when `remember_last_save_dir` is enabled and directory exists)
    /// 2. `default_save_dir` (user-configured default directory, if it exists)
    /// 3. `vault_dir` (active Vault folder, if it exists)
    /// 4. User's Documents directory, Home directory, or current working directory.
    pub fn preferred_save_dir(&self) -> PathBuf {
        if self.remember_last_save_dir
            && let Some(dir) = &self.last_save_dir
            && dir.is_dir()
        {
            return dir.clone();
        }
        if let Some(dir) = &self.default_save_dir
            && dir.is_dir()
        {
            return dir.clone();
        }
        if let Some(dir) = &self.vault_dir
            && dir.is_dir()
        {
            return dir.clone();
        }
        Self::system_fallback_dir()
    }

    /// Resolves the root folder displayed in the Vault sidebar.
    pub fn active_vault_dir(&self) -> PathBuf {
        if let Some(dir) = &self.vault_dir
            && dir.is_dir()
        {
            return dir.clone();
        }
        if let Some(dir) = &self.default_save_dir
            && dir.is_dir()
        {
            return dir.clone();
        }
        Self::system_fallback_dir()
    }

    pub fn system_fallback_dir() -> PathBuf {
        if let Some(user_dirs) = UserDirs::new() {
            if let Some(docs) = user_dirs.document_dir()
                && docs.is_dir()
            {
                return docs.to_path_buf();
            }
            if user_dirs.home_dir().is_dir() {
                return user_dirs.home_dir().to_path_buf();
            }
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    /// Updates `last_save_dir` from a saved file path's parent directory.
    /// Returns `true` if `last_save_dir` changed.
    pub fn record_saved_file_dir(&mut self, file_path: &Path) -> bool {
        let Some(parent) = file_path.parent() else {
            return false;
        };
        if !parent.as_os_str().is_empty() && parent.is_dir() {
            let parent_buf = parent.to_path_buf();
            if self.last_save_dir.as_ref() != Some(&parent_buf) {
                self.last_save_dir = Some(parent_buf);
                return true;
            }
        }
        false
    }

    pub fn config_file_path() -> PathBuf {
        if let Some(proj) = ProjectDirs::from(
            crate::brand::XDG_QUALIFIER,
            crate::brand::XDG_ORG,
            crate::brand::XDG_APP,
        ) {
            return proj.config_dir().join("config.json");
        }
        PathBuf::from(".aksharam_config.json")
    }

    fn legacy_config_file_path() -> Option<PathBuf> {
        ProjectDirs::from(
            crate::brand::LEGACY_XDG_QUALIFIER,
            crate::brand::LEGACY_XDG_ORG,
            crate::brand::LEGACY_XDG_APP,
        )
        .map(|proj| proj.config_dir().join("config.json"))
    }

    pub fn is_first_run() -> bool {
        let current = Self::config_file_path();
        let legacy = Self::legacy_config_file_path();
        Self::is_first_run_in(&current, legacy.as_deref())
    }

    pub fn is_first_run_in(current: &Path, legacy: Option<&Path>) -> bool {
        !current.exists() && !legacy.is_some_and(Path::exists)
    }

    pub fn load() -> Self {
        let path = Self::config_file_path();
        if path.exists() {
            return Self::load_from(&path);
        }
        if let Some(legacy) = Self::legacy_config_file_path()
            && legacy.exists()
        {
            return Self::load_from(&legacy);
        }
        Self::default()
    }

    pub fn load_from(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) -> Result<bool> {
        let path = Self::config_file_path();
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<bool> {
        let bytes = serde_json::to_vec_pretty(self)?;
        atomic_write_if_changed(path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aksharam_cfg_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn preferred_save_dir_respects_last_and_default_priority() {
        let root = temp_dir("priority");
        let default_dir = root.join("default");
        let last_dir = root.join("last");
        fs::create_dir_all(&default_dir).unwrap();
        fs::create_dir_all(&last_dir).unwrap();

        let mut cfg = AppConfig {
            default_save_dir: Some(default_dir.clone()),
            last_save_dir: None,
            remember_last_save_dir: true,
            ..Default::default()
        };
        assert_eq!(cfg.preferred_save_dir(), default_dir);

        let file_in_last = last_dir.join("note.txt");
        assert!(cfg.record_saved_file_dir(&file_in_last));
        assert_eq!(cfg.preferred_save_dir(), last_dir);

        // When remember_last_save_dir is turned off, falls back to explicit default.
        cfg.remember_last_save_dir = false;
        assert_eq!(cfg.preferred_save_dir(), default_dir);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn config_round_trip_skips_redundant_writes() {
        let root = temp_dir("roundtrip");
        let cfg_path = root.join("config.json");
        let cfg = AppConfig {
            theme: AppThemeMode::Light,
            auto_save: false,
            show_tab_save_indicator: false,
            animations_enabled: false,
            font_size: 16.5,
            ..Default::default()
        };
        assert!(cfg.save_to(&cfg_path).unwrap());
        assert!(!cfg.save_to(&cfg_path).unwrap());

        let loaded = AppConfig::load_from(&cfg_path);
        assert_eq!(loaded, cfg);

        // Older configs missing show_tab_save_indicator default to true.
        let legacy_cfg: AppConfig = serde_json::from_str("{}").unwrap();
        assert!(legacy_cfg.show_tab_save_indicator);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn saved_window_state_preserves_normal_size_across_maximize_and_fullscreen() {
        let mut state = SavedWindowState::default();
        assert_eq!(state.sanitized_size(), (1160.0, 760.0));

        assert!(state.update_from_bounds(false, false, 1440.4, 900.2));
        assert!(!state.maximized);
        assert_eq!(state.sanitized_size(), (1440.0, 900.0));

        // Subpixel jitter does not trigger a write.
        assert!(!state.update_from_bounds(false, false, 1440.2, 900.1));

        // Maximizing preserves normal restore dimensions.
        assert!(state.update_from_bounds(true, false, 1920.0, 1080.0));
        assert!(state.maximized);
        assert_eq!(state.sanitized_size(), (1440.0, 900.0));

        // Fullscreen does not clobber maximized state or normal size.
        assert!(!state.update_from_bounds(false, true, 1920.0, 1080.0));
        assert!(state.maximized);
        assert_eq!(state.sanitized_size(), (1440.0, 900.0));

        // Non-finite or tiny sizes sanitize safely.
        let bad = SavedWindowState {
            maximized: false,
            width: f32::NAN,
            height: 100.0,
        };
        assert_eq!(
            bad.sanitized_size(),
            (SavedWindowState::DEFAULT_WIDTH, SavedWindowState::MIN_HEIGHT)
        );
    }

    #[test]
    fn is_first_run_in_checks_current_and_legacy_config_paths() {
        let root = temp_dir("first_run");
        let current = root.join("config.json");
        let legacy = root.join("legacy.json");

        assert!(AppConfig::is_first_run_in(&current, Some(&legacy)));
        assert!(AppConfig::is_first_run_in(&current, None));

        fs::write(&legacy, "{}").unwrap();
        assert!(!AppConfig::is_first_run_in(&current, Some(&legacy)));

        fs::remove_file(&legacy).unwrap();
        fs::write(&current, "{}").unwrap();
        assert!(!AppConfig::is_first_run_in(&current, Some(&legacy)));

        let _ = fs::remove_dir_all(&root);
    }
}
