use crate::config::AppConfig;
use crate::markdown::{is_markdown_path, is_markdown_title};
use crate::stats::{TextStats, compute_stats};
use gpui_kit::component::input::{EditorState, Position};
use gpui_kit::{App, Entity, Subscription, Window};
use std::path::PathBuf;

pub struct TabDocument {
    pub id: String,
    pub file_path: Option<PathBuf>,
    pub pending_save_dir: Option<PathBuf>,
    pub untitled_index: Option<usize>,
    pub custom_title: Option<String>,
    pub editor: Entity<EditorState>,
    pub dirty: bool,
    pub edit_revision: u64,
    pub last_disk_save_revision: u64,
    pub persisted_draft_hash: Option<u64>,
    pub stats: TextStats,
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
