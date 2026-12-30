use crate::config::AppConfig;
use crate::markdown::{is_markdown_path, is_markdown_title};
use crate::stats::{TextStats, compute_stats};
use gpui_kit::component::input::{EditorState, Position};
use gpui_kit::{App, Entity, Subscription, Window};
use std::collections::HashSet;
use std::path::PathBuf;

/// Parses the canonical positive numeric suffix from an `"Untitled-<N>"` title.
pub(crate) fn parse_untitled_title_index(title: &str) -> Option<usize> {
    let suffix = title.strip_prefix("Untitled-")?;
    if suffix.is_empty()
        || suffix.starts_with('0')
        || !suffix.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    suffix.parse().ok()
}

/// Returns the lowest positive `Untitled-<N>` index not present in `used`.
pub fn lowest_unused_untitled_index(used: impl IntoIterator<Item = usize>) -> usize {
    let used: HashSet<usize> = used.into_iter().filter(|&n| n >= 1).collect();
    (1..).find(|n| !used.contains(n)).unwrap_or(1)
}

pub struct TabDocument {
    pub id: String,
    pub file_path: Option<PathBuf>,
    pub pending_save_dir: Option<PathBuf>,
    pub untitled_index: Option<usize>,
    pub custom_title: Option<String>,
    pub editor: Entity<EditorState>,
    pub dirty: bool,
    pub deferred_load: bool,
    pub suppress_change: bool,
    pub edit_revision: u64,
    pub last_disk_save_revision: u64,
    pub persisted_draft_hash: Option<u64>,
    pub stats: TextStats,
    pub last_bottom_fade_alpha: f32,
    pub _subscription: Subscription,
    pub _observe_subscription: Subscription,
}

impl TabDocument {
    pub fn display_title(&self) -> String {
        if let Some(path) = &self.file_path {
            return path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Untitled")
                .to_string();
        }
        if let Some(custom) = &self.custom_title
            && !custom.trim().is_empty()
        {
            return custom.clone();
        }
        match self.untitled_index {
            Some(n) => format!("Untitled-{n}"),
            None => "Untitled".to_string(),
        }
    }

    pub fn display_label(&self, show_extensions: bool) -> String {
        crate::vault::display_entry_name(&self.display_title(), false, show_extensions)
    }

    /// Returns the `Untitled-<N>` number currently occupied by this tab, if any.
    pub fn occupied_untitled_index(&self) -> Option<usize> {
        if self.file_path.is_some() {
            return None;
        }
        if let Some(custom) = self.custom_title.as_deref().filter(|s| !s.trim().is_empty()) {
            return parse_untitled_title_index(custom);
        }
        self.untitled_index.filter(|&n| n >= 1)
    }

    pub fn suggested_save_name(&self) -> String {
        if let Some(path) = &self.file_path
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return name.to_string();
        }
        let title = self.display_title();
        if title.contains('.') {
            title
        } else {
            format!("{title}.txt")
        }
    }

    pub fn refresh_stats(&mut self, cx: &App) {
        let state = self.editor.read(cx);
        let pos = state.cursor_position();
        self.stats = compute_stats(state.text(), pos.line as usize, pos.character as usize);
    }

    pub fn refresh_cursor(&mut self, cx: &App) {
        let pos = self.editor.read(cx).cursor_position();
        self.stats.cursor_line = pos.line as usize + 1;
        self.stats.cursor_col = pos.character as usize + 1;
    }

    pub fn bottom_fade_alpha(&self, cx: &App) -> f32 {
        let state = self.editor.read(cx);
        crate::edge_scrollbar::editor_bottom_fade_alpha(
            state.content_height_f64(),
            f64::from(f32::from(state.input_bounds().size.height)),
            state.scroll_y_f64(),
        )
    }

    pub fn text_string(&self, cx: &App) -> String {
        self.editor.read(cx).value().to_string()
    }

    pub fn cursor_position(&self, cx: &App) -> (usize, usize) {
        let pos = self.editor.read(cx).cursor_position();
        (pos.line as usize, pos.character as usize)
    }

    pub fn set_cursor_position(&self, line: usize, col: usize, window: &mut Window, cx: &mut App) {
        self.editor.update(cx, |editor, cx| {
            editor.set_cursor_position(Position::new(line as u32, col as u32), window, cx);
        });
    }

    pub fn apply_editor_config(&self, config: &AppConfig, window: &mut Window, cx: &mut App) {
        self.editor.update(cx, |editor, cx| {
            editor.set_soft_wrap(config.word_wrap, window, cx);
            editor.set_line_number(config.show_line_numbers, window, cx);
            editor.set_indent_guides(config.show_indent_guides, window, cx);
        });
    }

    pub fn mark_clean_on_disk(&mut self) {
        self.dirty = false;
        self.last_disk_save_revision = self.edit_revision;
    }

    pub fn is_markdown(&self) -> bool {
        is_markdown_path(self.file_path.as_deref())
            || (self.file_path.is_none()
                && self.custom_title.as_deref().is_some_and(is_markdown_title))
    }

    pub fn sync_markdown_mode(&self, cx: &mut App) {
        let lang = if self.is_markdown() {
            "markdown"
        } else {
            "plaintext"
        };
        let needs_update = self.editor.read(cx).language_name().as_ref() != lang;
        if needs_update {
            self.editor.update(cx, |editor, cx| {
                editor.set_highlighter(lang, cx);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowest_unused_untitled_index_reclaims_gaps_and_handles_empty() {
        assert_eq!(lowest_unused_untitled_index([]), 1);
        assert_eq!(lowest_unused_untitled_index([0]), 1);
        assert_eq!(lowest_unused_untitled_index([1, 2, 3]), 4);
        assert_eq!(lowest_unused_untitled_index([1, 3, 4]), 2);
        assert_eq!(lowest_unused_untitled_index([75]), 1);
        assert_eq!(lowest_unused_untitled_index([2, 3]), 1);
    }

    #[test]
    fn parse_untitled_title_index_matches_canonical_names_only() {
        assert_eq!(parse_untitled_title_index("Untitled-1"), Some(1));
        assert_eq!(parse_untitled_title_index("Untitled-42"), Some(42));
        assert_eq!(parse_untitled_title_index("Untitled-0"), None);
        assert_eq!(parse_untitled_title_index("Untitled-01"), None);
        assert_eq!(parse_untitled_title_index("Untitled"), None);
        assert_eq!(parse_untitled_title_index("Untitled-1.txt"), None);
        assert_eq!(parse_untitled_title_index("Notes"), None);
    }
}
