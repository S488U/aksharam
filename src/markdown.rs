use gpui_kit::base::input::{
    FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, InputHighlighterFactory,
};
use gpui_kit::{
    Context, FontStyle, FontWeight, HighlightStyle, Hsla, SharedString, StrikethroughStyle,
    UnderlineStyle, Window, px,
};
use ropey::Rope;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

pub fn is_markdown_path(path: Option<&Path>) -> bool {
    path.and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "md" | "markdown"))
}

pub fn is_markdown_title(title: &str) -> bool {
    let lower = title.trim().to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct SpanStyle {
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    marker: bool,
    accent: bool,
    quote: bool,
    code: bool,
    link: bool,
    heading: bool,
}

#[derive(Clone, Debug)]
struct ParsedLine {
    start_byte: usize,
    end_byte: usize,
    spans: Vec<(Range<usize>, SpanStyle)>,
}

/// Lightweight per-line Markdown highlighter active only for `.md` / `.markdown` notes.
pub struct MarkdownHighlighter {
    lines: Vec<ParsedLine>,
}

impl MarkdownHighlighter {
    pub fn new() -> Self {
        Self { lines: Vec::new() }
    }

    fn reparse(&mut self, text: &Rope) {
        self.lines.clear();
        let line_count = text.len_lines(ropey::LineType::LF);
        self.lines.reserve(line_count);

        let mut offset = 0usize;
        for row in 0..line_count {
            let line_slice = text.line(row, ropey::LineType::LF);
            let raw = line_slice.to_string();
            let line_len = raw.len();
            let trimmed_end_len = raw.trim_end_matches(['\r', '\n']).len();
            let content = &raw[..trimmed_end_len];
            let spans = parse_markdown_line(content, offset);
            self.lines.push(ParsedLine {
                start_byte: offset,
                end_byte: offset + line_len,
                spans,
            });
            offset += line_len;
        }
    }
}

pub fn markdown_highlighter_factory() -> InputHighlighterFactory {
    Rc::new(|language: &str| {
        if matches!(language.to_ascii_lowercase().as_str(), "markdown" | "md") {
            Some(Box::new(MarkdownHighlighter::new()) as Box<dyn InputHighlighter>)
        } else {
            None
        }
    })
}

impl InputHighlighter for MarkdownHighlighter {
    fn language(&self) -> SharedString {
        "markdown".into()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        _window: &mut Window,
        _cx: &mut Context<gpui_kit::component::input::EditorState>,
    ) {
        self.reparse(text);
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        if range.start >= range.end || self.lines.is_empty() {
            return vec![(range.clone(), HighlightStyle::default())];
        }

        let start_idx = self
            .lines
            .partition_point(|l| l.end_byte <= range.start)
            .min(self.lines.len().saturating_sub(1));

        let mut out = Vec::new();
        let mut cursor = range.start;

        for line in &self.lines[start_idx..] {
            if line.start_byte >= range.end {
                break;
            }
            for (span_range, style_kind) in &line.spans {
                let s = span_range.start.max(range.start);
                let e = span_range.end.min(range.end);
                if s >= e {
                    continue;
                }
                if cursor < s {
                    out.push((cursor..s, HighlightStyle::default()));
                }
                out.push((s..e, resolve_span_style(*style_kind, resolver)));
                cursor = e;
            }
        }

        if cursor < range.end {
            out.push((cursor..range.end, HighlightStyle::default()));
        }
        out
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        Vec::new()
    }
}

pub struct MarkdownStyleResolver {
    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    pub accent: Hsla,
    pub surface: Hsla,
}

impl MarkdownStyleResolver {
    pub fn shared(
        foreground: Hsla,
        muted_foreground: Hsla,
        accent: Hsla,
        surface: Hsla,
    ) -> Arc<dyn HighlightStyleResolver> {
        Arc::new(Self {
            foreground,
            muted_foreground,
            accent,
            surface,
        })
    }
}

impl HighlightStyleResolver for MarkdownStyleResolver {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        match name {
            "md.marker" => Some(HighlightStyle {
                color: Some(self.muted_foreground.opacity(0.6)),
                ..Default::default()
            }),
            "md.accent" => Some(HighlightStyle {
                color: Some(self.accent),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            }),
            "md.heading" => Some(HighlightStyle {
                color: Some(self.foreground),
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            }),
            "md.quote" => Some(HighlightStyle {
                color: Some(self.muted_foreground),
                font_style: Some(FontStyle::Italic),
                ..Default::default()
            }),
            "md.strike" => Some(HighlightStyle {
                color: Some(self.muted_foreground.opacity(0.8)),
                strikethrough: Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(self.muted_foreground.opacity(0.8)),
                }),
                ..Default::default()
            }),
            "md.code" => Some(HighlightStyle {
                background_color: Some(self.surface.opacity(0.75)),
                ..Default::default()
            }),
            "md.link" => Some(HighlightStyle {
                color: Some(self.accent),
                underline: Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(self.accent),
                    wavy: false,
                }),
                ..Default::default()
            }),
            _ => None,
        }
    }
}

fn resolve_span_style(kind: SpanStyle, resolver: &dyn HighlightStyleResolver) -> HighlightStyle {
    let mut style = HighlightStyle::default();
    if kind.marker {
        if let Some(m) = resolver.style("md.marker") {
            style.color = m.color;
        }
    } else if kind.link {
        if let Some(l) = resolver.style("md.link") {
            style.color = l.color;
            style.underline = l.underline;
        }
    } else if kind.accent {
        if let Some(a) = resolver.style("md.accent") {
            style.color = a.color;
        }
    } else if kind.strikethrough {
        if let Some(st) = resolver.style("md.strike") {
            style.color = st.color;
            style.strikethrough = st.strikethrough;
        }
    } else if kind.quote {
        if let Some(q) = resolver.style("md.quote") {
            style.color = q.color;
        }
    } else if kind.heading
        && let Some(h) = resolver.style("md.heading")
    {
        style.color = h.color;
    }

    if kind.code
        && let Some(c) = resolver.style("md.code")
    {
        style.background_color = c.background_color;
    }
    if kind.bold || kind.heading || kind.accent {
        style.font_weight = Some(if kind.heading || kind.bold {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        });
    }
    if kind.italic || kind.quote {
        style.font_style = Some(FontStyle::Italic);
    }
    if kind.underline && !kind.link {
        style.underline = Some(UnderlineStyle {
            thickness: px(1.),
            color: style.color,
            wavy: false,
        });
    }
    if kind.strikethrough && style.strikethrough.is_none() {
        style.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.),
            color: style.color,
        });
    }
    style
}

fn parse_markdown_line(line: &str, base_offset: usize) -> Vec<(Range<usize>, SpanStyle)> {
    let mut spans: Vec<(Range<usize>, SpanStyle)> = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    if len == 0 {
        return spans;
    }

    let mut pos = 0usize;
    let mut base_style = SpanStyle::default();

    // Trim leading spaces for block detection
    let indent = bytes.iter().take_while(|&&b| b == b' ' || b == b'\t').count();
    let rest = &line[indent..];

    if indent <= 3 && rest.starts_with('#') {
        let hashes = rest.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes)
            && (rest.len() == hashes || rest.as_bytes()[hashes].is_ascii_whitespace())
        {
            let marker_end = (indent + hashes + usize::from(rest.len() > hashes)).min(len);
            spans.push((
                base_offset..base_offset + marker_end,
                SpanStyle {
                    marker: true,
                    bold: true,
                    ..Default::default()
                },
            ));
            pos = marker_end;
            base_style.heading = true;
            base_style.bold = true;
        }
    } else if indent <= 3 && rest.starts_with('>') {
        let marker_end = (indent + 1 + usize::from(rest.as_bytes().get(1) == Some(&b' '))).min(len);
        spans.push((
            base_offset + indent..base_offset + marker_end,
            SpanStyle {
                accent: true,
                bold: true,
                ..Default::default()
            },
        ));
        pos = marker_end;
        base_style.quote = true;
        base_style.italic = true;
    } else if let Some(list_end) = detect_list_prefix(rest) {
        let abs_start = indent;
        let abs_end = indent + list_end;
        let prefix = &rest[..list_end];
        if let Some(check_rel) = prefix.find("[x]").or_else(|| prefix.find("[X]")) {
            spans.push((
                base_offset + abs_start..base_offset + abs_start + check_rel,
                SpanStyle {
                    accent: true,
                    ..Default::default()
                },
            ));
            spans.push((
                base_offset + abs_start + check_rel..base_offset + abs_end,
                SpanStyle {
                    accent: true,
                    bold: true,
                    ..Default::default()
                },
            ));
            base_style.strikethrough = true;
        } else {
            spans.push((
                base_offset + abs_start..base_offset + abs_end,
                SpanStyle {
                    accent: true,
                    ..Default::default()
                },
            ));
        }
        pos = abs_end;
    }

    parse_inline(&line[pos..], base_offset + pos, base_style, &mut spans);
    spans
}

fn detect_list_prefix(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' ' {
        if rest.len() >= 6
            && matches!(rest.as_bytes()[2..6], [b'[', b' ' | b'x' | b'X', b']', b' '])
        {
            return Some(6);
        }
        return Some(2);
    }
    let digits = b.iter().take_while(|&&c| c.is_ascii_digit()).count();
    if digits > 0 && digits < 6 && b.len() > digits + 1 && matches!(b[digits], b'.' | b')') && b[digits + 1] == b' ' {
        return Some(digits + 2);
    }
    None
}

fn parse_inline(
    s: &str,
    base_offset: usize,
    base: SpanStyle,
    out: &mut Vec<(Range<usize>, SpanStyle)>,
) {
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    let flush_plain = |start: usize, end: usize, out: &mut Vec<(Range<usize>, SpanStyle)>| {
        if start < end && base != SpanStyle::default() {
            out.push((base_offset + start..base_offset + end, base));
        }
    };

    while i < len {
        // Inline code: `code`
        if bytes[i] == b'`'
            && let Some(rel_end) = s[i + 1..].find('`')
            && rel_end > 0
        {
            flush_plain(plain_start, i, out);
            let close = i + 1 + rel_end;
            out.push((
                base_offset + i..base_offset + i + 1,
                SpanStyle {
                    marker: true,
                    code: true,
                    ..base
                },
            ));
            out.push((
                base_offset + i + 1..base_offset + close,
                SpanStyle {
                    code: true,
                    ..base
                },
            ));
            out.push((
                base_offset + close..base_offset + close + 1,
                SpanStyle {
                    marker: true,
                    code: true,
                    ..base
                },
            ));
            i = close + 1;
            plain_start = i;
            continue;
        }

        // Bold+italic: ***text***
        if s[i..].starts_with("***")
            && let Some(rel_end) = s[i + 3..].find("***")
            && rel_end > 0
        {
            flush_plain(plain_start, i, out);
            let inner_start = i + 3;
            let inner_end = inner_start + rel_end;
            out.push((
                base_offset + i..base_offset + inner_start,
                SpanStyle { marker: true, ..base },
            ));
            let mut inner_style = base;
            inner_style.bold = true;
            inner_style.italic = true;
            parse_inline(&s[inner_start..inner_end], base_offset + inner_start, inner_style, out);
            out.push((
                base_offset + inner_end..base_offset + inner_end + 3,
                SpanStyle { marker: true, ..base },
            ));
            i = inner_end + 3;
            plain_start = i;
            continue;
        }

        // Bold: **text**
        if s[i..].starts_with("**")
            && let Some(rel_end) = s[i + 2..].find("**")
            && rel_end > 0
        {
            flush_plain(plain_start, i, out);
            let inner_start = i + 2;
            let inner_end = inner_start + rel_end;
            out.push((
                base_offset + i..base_offset + inner_start,
                SpanStyle { marker: true, ..base },
            ));
            let mut inner_style = base;
            inner_style.bold = true;
            parse_inline(&s[inner_start..inner_end], base_offset + inner_start, inner_style, out);
            out.push((
                base_offset + inner_end..base_offset + inner_end + 2,
                SpanStyle { marker: true, ..base },
            ));
            i = inner_end + 2;
            plain_start = i;
            continue;
        }

        // Underline: __text__ or <u>text</u>
        if s[i..].starts_with("__")
            && let Some(rel_end) = s[i + 2..].find("__")
            && rel_end > 0
        {
            flush_plain(plain_start, i, out);
            let inner_start = i + 2;
            let inner_end = inner_start + rel_end;
            out.push((
                base_offset + i..base_offset + inner_start,
                SpanStyle { marker: true, ..base },
            ));
            let mut inner_style = base;
            inner_style.underline = true;
            parse_inline(&s[inner_start..inner_end], base_offset + inner_start, inner_style, out);
            out.push((
                base_offset + inner_end..base_offset + inner_end + 2,
                SpanStyle { marker: true, ..base },
            ));
            i = inner_end + 2;
            plain_start = i;
            continue;
        }
        if s[i..].starts_with("<u>")
            && let Some(rel_end) = s[i + 3..].find("</u>")
        {
            flush_plain(plain_start, i, out);
            let inner_start = i + 3;
            let inner_end = inner_start + rel_end;
            out.push((
                base_offset + i..base_offset + inner_start,
                SpanStyle { marker: true, ..base },
            ));
            let mut inner_style = base;
            inner_style.underline = true;
            parse_inline(&s[inner_start..inner_end], base_offset + inner_start, inner_style, out);
            out.push((
                base_offset + inner_end..base_offset + inner_end + 4,
                SpanStyle { marker: true, ..base },
            ));
            i = inner_end + 4;
            plain_start = i;
            continue;
        }

        // Strikethrough: ~~text~~
        if s[i..].starts_with("~~")
            && let Some(rel_end) = s[i + 2..].find("~~")
            && rel_end > 0
        {
            flush_plain(plain_start, i, out);
            let inner_start = i + 2;
            let inner_end = inner_start + rel_end;
            out.push((
                base_offset + i..base_offset + inner_start,
                SpanStyle { marker: true, ..base },
            ));
            let mut inner_style = base;
            inner_style.strikethrough = true;
            parse_inline(&s[inner_start..inner_end], base_offset + inner_start, inner_style, out);
            out.push((
                base_offset + inner_end..base_offset + inner_end + 2,
                SpanStyle { marker: true, ..base },
            ));
            i = inner_end + 2;
            plain_start = i;
            continue;
        }

        // Markdown link: [label](url)
        if bytes[i] == b'['
            && let Some(close_bracket) = s[i + 1..].find("](")
        {
            let label_start = i + 1;
            let label_end = label_start + close_bracket;
            if let Some(close_paren) = s[label_end + 2..].find(')') {
                let url_start = label_end + 2;
                let url_end = url_start + close_paren;
                let label = &s[label_start..label_end];
                let url = &s[url_start..url_end];
                if !label.contains('\n') && !url.contains('\n') && !url.is_empty() {
                    flush_plain(plain_start, i, out);
                    out.push((
                        base_offset + i..base_offset + label_start,
                        SpanStyle { marker: true, ..base },
                    ));
                    out.push((
                        base_offset + label_start..base_offset + label_end,
                        SpanStyle {
                            link: true,
                            underline: true,
                            ..base
                        },
                    ));
                    out.push((
                        base_offset + label_end..base_offset + url_end + 1,
                        SpanStyle { marker: true, ..base },
                    ));
                    i = url_end + 1;
                    plain_start = i;
                    continue;
                }
            }
        }

        // Bare URL: https://... or http://...
        if (s[i..].starts_with("https://") || s[i..].starts_with("http://"))
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
        {
            let url_len = s[i..]
                .bytes()
                .take_while(|&b| !b.is_ascii_whitespace() && !matches!(b, b')' | b']' | b'>' | b'"' | b'\''))
                .count();
            if url_len > 8 {
                flush_plain(plain_start, i, out);
                out.push((
                    base_offset + i..base_offset + i + url_len,
                    SpanStyle {
                        link: true,
                        underline: true,
                        ..base
                    },
                ));
                i += url_len;
                plain_start = i;
                continue;
            }
        }

        // Italic: *text* (avoid matching list/space-after-star) or _text_ at word boundaries
        if bytes[i] == b'*'
            && bytes.get(i + 1).is_some_and(|&c| c != b'*' && !c.is_ascii_whitespace())
            && let Some(rel_end) = s[i + 1..].find('*')
            && rel_end > 0
            && !s.as_bytes()[i + rel_end].is_ascii_whitespace()
        {
            flush_plain(plain_start, i, out);
            let inner_start = i + 1;
            let inner_end = inner_start + rel_end;
            out.push((
                base_offset + i..base_offset + inner_start,
                SpanStyle { marker: true, ..base },
            ));
            let mut inner_style = base;
            inner_style.italic = true;
            parse_inline(&s[inner_start..inner_end], base_offset + inner_start, inner_style, out);
            out.push((
                base_offset + inner_end..base_offset + inner_end + 1,
                SpanStyle { marker: true, ..base },
            ));
            i = inner_end + 1;
            plain_start = i;
            continue;
        }
        if bytes[i] == b'_'
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric())
            && bytes.get(i + 1).is_some_and(|&c| c != b'_' && !c.is_ascii_whitespace())
            && let Some(rel_end) = s[i + 1..].find('_')
            && rel_end > 0
            && !s.as_bytes()[i + rel_end].is_ascii_whitespace()
            && bytes
                .get(i + 1 + rel_end + 1)
                .is_none_or(|&c| !c.is_ascii_alphanumeric())
        {
            flush_plain(plain_start, i, out);
            let inner_start = i + 1;
            let inner_end = inner_start + rel_end;
            out.push((
                base_offset + i..base_offset + inner_start,
                SpanStyle { marker: true, ..base },
            ));
            let mut inner_style = base;
            inner_style.italic = true;
            parse_inline(&s[inner_start..inner_end], base_offset + inner_start, inner_style, out);
            out.push((
                base_offset + inner_end..base_offset + inner_end + 1,
                SpanStyle { marker: true, ..base },
            ));
            i = inner_end + 1;
            plain_start = i;
            continue;
        }

        // Advance cleanly to next UTF-8 char boundary
        let ch_len = s[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }

    flush_plain(plain_start, len, out);
}

/// Returns the HTTP(S) URL at `(line_idx, char_col)` if the cursor rests inside a Markdown
/// link `[label](url)` or bare `http(s)://...` link on that line.
pub fn url_at_position(line_text: &str, col_chars: usize) -> Option<String> {
    let byte_col = line_text
        .char_indices()
        .nth(col_chars)
        .map(|(idx, _)| idx)
        .unwrap_or(line_text.len());

    let mut i = 0usize;
    let bytes = line_text.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some(close_b) = line_text[i + 1..].find("](")
        {
            let url_start = i + 1 + close_b + 2;
            if let Some(close_p) = line_text[url_start..].find(')') {
                let url_end = url_start + close_p;
                let full_end = url_end + 1;
                if byte_col >= i && byte_col <= full_end {
                    let url = &line_text[url_start..url_end];
                    if url.starts_with("http://") || url.starts_with("https://") {
                        return Some(url.to_string());
                    }
                }
                i = full_end;
                continue;
            }
        }
        if line_text[i..].starts_with("https://") || line_text[i..].starts_with("http://") {
            let url_len = line_text[i..]
                .bytes()
                .take_while(|&b| !b.is_ascii_whitespace() && !matches!(b, b')' | b']' | b'>' | b'"' | b'\''))
                .count();
            if byte_col >= i && byte_col <= i + url_len {
                return Some(line_text[i..i + url_len].to_string());
            }
            i += url_len.max(1);
            continue;
        }
        i += line_text[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_extension_detection() {
        assert!(!is_markdown_path(None));
        assert!(!is_markdown_path(Some(Path::new("/tmp/note.txt"))));
        assert!(is_markdown_path(Some(Path::new("/tmp/notes.md"))));
        assert!(is_markdown_path(Some(Path::new("/tmp/README.MARKDOWN"))));
        assert!(!is_markdown_title("Untitled-1"));
        assert!(!is_markdown_title("notes.txt"));
        assert!(is_markdown_title("notes.md"));
    }

    #[test]
    fn parses_inline_and_block_markdown_without_overlaps() {
        let sample = "# Heading **bold**\n> quote *italic* ~~old~~ <u>under</u>\n- [x] done [site](https://example.com)";
        let rope = Rope::from_str(sample);
        let mut hl = MarkdownHighlighter::new();
        hl.reparse(&rope);

        for line in &hl.lines {
            let mut prev = 0usize;
            for (r, _) in &line.spans {
                assert!(r.start < r.end);
                assert!(r.start >= prev, "overlapping span {:?} after {}", r, prev);
                prev = r.end;
            }
        }
        assert_eq!(
            url_at_position("- [x] done [site](https://example.com)", 14),
            Some("https://example.com".to_string())
        );
    }
}
