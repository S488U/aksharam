use gpui_kit::component::{Rope, RopeExt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextStats {
    pub words: usize,
    pub chars: usize,
    pub lines: usize,
    /// 1-based cursor line number.
    pub cursor_line: usize,
    /// 1-based cursor column number.
    pub cursor_col: usize,
}

/// Computes word, character, and line counts directly from a `Rope` without allocating
/// a flat `String`. `cursor_line` and `cursor_col` are 0-based LSP-style positions and
/// stored as 1-based display coordinates.
pub fn compute_stats(rope: &Rope, cursor_line_zero: usize, cursor_col_zero: usize) -> TextStats {
    let mut words = 0usize;
    let mut in_word = false;

    for chunk in rope.chunks() {
        for ch in chunk.chars() {
            if ch.is_whitespace() {
                in_word = false;
            } else if !in_word {
                in_word = true;
                words += 1;
            }
        }
    }

    TextStats {
        words,
        chars: rope.len_chars(),
        lines: rope.lines_len().max(1),
        cursor_line: cursor_line_zero + 1,
        cursor_col: cursor_col_zero + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_counts_empty_and_multiline_text() {
        let empty = Rope::from_str("");
        assert_eq!(
            compute_stats(&empty, 0, 0),
            TextStats {
                words: 0,
                chars: 0,
                lines: 1,
                cursor_line: 1,
                cursor_col: 1,
            }
        );

        let text = Rope::from_str("Hello, modern\nLinux   NotePad!\n");
        let stats = compute_stats(&text, 1, 6);
        assert_eq!(stats.words, 4);
        assert_eq!(stats.chars, text.len_chars());
        assert_eq!(stats.lines, 3);
        assert_eq!(stats.cursor_line, 2);
        assert_eq!(stats.cursor_col, 7);
    }
}
