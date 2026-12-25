//! Pure Markdown helpers shared by the editor, the reading view and search:
//! list auto-continuation, URL paste, case-insensitive search, and a small
//! block parser used to render code blocks, tables and quotes nicely.

/// Horizontal alignment for table columns, taken from `:---:` separators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(String),
    List {
        /// Display marker: "•" for bullets, "1." for ordered items.
        marker: String,
        task: Option<bool>,
        text: String,
    },
    Quote(Vec<String>),
    Code {
        lang: String,
        lines: Vec<String>,
    },
    Table {
        header: Vec<String>,
        aligns: Vec<Align>,
        rows: Vec<Vec<String>>,
    },
    Rule,
    Blank,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    /// Zero-based source line range `[line_start, line_end)`.
    pub line_start: usize,
    pub line_end: usize,
}

fn strip_cr(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

fn is_fence(line: &str) -> Option<String> {
    let t = line.trim_start();
    let rest = t.strip_prefix("```")?;
    // Only a fence, not an inline triple-backtick span.
    if rest.contains("```") {
        return None;
    }
    Some(rest.trim().to_string())
}

fn split_table_row(line: &str) -> Vec<String> {
    let mut t = line.trim();
    if let Some(s) = t.strip_prefix('|') {
        t = s;
    }
    if let Some(s) = t.strip_suffix('|') {
        t = s;
    }
    t.split('|').map(|c| c.trim().to_string()).collect()
}

fn table_separator(line: &str, columns: usize) -> Option<Vec<Align>> {
    if !line.contains('-') || !line.contains('|') && columns > 1 {
        return None;
    }
    let cells = split_table_row(line);
    if cells.len() != columns || cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in &cells {
        let c = cell.trim();
        if c.is_empty() {
            return None;
        }
        let left = c.starts_with(':');
        let right = c.ends_with(':');
        let dashes = c.trim_start_matches(':').trim_end_matches(':');
        if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
            return None;
        }
        aligns.push(match (left, right) {
            (true, true) => Align::Center,
            (false, true) => Align::Right,
            _ => Align::Left,
        });
    }
    Some(aligns)
}

fn is_rule(line: &str) -> bool {
    let t = line.trim();
    if t.len() < 3 {
        return false;
    }
    let first = t.as_bytes()[0];
    matches!(first, b'-' | b'*' | b'_') && t.bytes().all(|b| b == first)
}

fn heading(line: &str) -> Option<(u8, String)> {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &line[hashes..];
    if rest.is_empty() {
        return Some((hashes as u8, String::new()));
    }
    if let Some(text) = rest.strip_prefix(' ') {
        return Some((hashes as u8, text.trim().to_string()));
    }
    None
}

/// Recognise a list item. Returns (display marker, task state, text).
fn list_item(line: &str) -> Option<(String, Option<bool>, String)> {
    for (prefix, checked) in [("- [ ] ", false), ("- [x] ", true), ("- [X] ", true)] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return Some(("•".into(), Some(checked), rest.to_string()));
        }
    }
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            return Some(("•".into(), None, rest.to_string()));
        }
    }
    let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=3).contains(&digits) {
        let rest = &line[digits..];
        if let Some(text) = rest.strip_prefix(". ") {
            return Some((format!("{}.", &line[..digits]), None, text.to_string()));
        }
        if let Some(text) = rest.strip_prefix(") ") {
            return Some((format!("{}.", &line[..digits]), None, text.to_string()));
        }
    }
    None
}

/// Split Markdown into renderable blocks. It is intentionally conservative:
/// anything it does not recognise becomes a plain paragraph line, so no text
/// is ever lost or hidden (unlike a full CommonMark parser with HTML).
pub fn parse_blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.split('\n').map(strip_cr).collect();
    let mut blocks = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if let Some(lang) = is_fence(line) {
            let start = i;
            i += 1;
            let mut code = Vec::new();
            let mut closed = false;
            while i < lines.len() {
                if is_fence(lines[i]).is_some() {
                    i += 1;
                    closed = true;
                    break;
                }
                code.push(lines[i].to_string());
                i += 1;
            }
            // An unclosed fence at EOF would otherwise show the trailing newline as an empty code line.
            let mut line_end = i;
            if !closed && code.last().map(|l| l.is_empty()).unwrap_or(false) {
                code.pop();
                line_end = i.saturating_sub(1);
            }
            blocks.push(Block {
                kind: BlockKind::Code { lang, lines: code },
                line_start: start,
                line_end,
            });
            continue;
        }

        if trimmed.is_empty() {
            blocks.push(Block { kind: BlockKind::Blank, line_start: i, line_end: i + 1 });
            i += 1;
            continue;
        }

        if trimmed.starts_with('>') {
            let start = i;
            let mut quoted = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim_start();
                let Some(rest) = t.strip_prefix('>') else { break };
                quoted.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
                i += 1;
            }
            blocks.push(Block {
                kind: BlockKind::Quote(quoted),
                line_start: start,
                line_end: i,
            });
            continue;
        }

        if line.contains('|') && i + 1 < lines.len() {
            let header = split_table_row(line);
            if !header.is_empty() {
                if let Some(aligns) = table_separator(lines[i + 1], header.len()) {
                    let start = i;
                    i += 2;
                    let mut rows = Vec::new();
                    while i < lines.len() {
                        let row_line = lines[i];
                        if row_line.trim().is_empty() || !row_line.contains('|') {
                            break;
                        }
                        if is_fence(row_line).is_some() || row_line.trim_start().starts_with('>') {
                            break;
                        }
                        let mut cells = split_table_row(row_line);
                        cells.resize(header.len(), String::new());
                        rows.push(cells);
                        i += 1;
                    }
                    blocks.push(Block {
                        kind: BlockKind::Table { header, aligns, rows },
                        line_start: start,
                        line_end: i,
                    });
                    continue;
                }
            }
        }

        if is_rule(line) {
            blocks.push(Block { kind: BlockKind::Rule, line_start: i, line_end: i + 1 });
            i += 1;
            continue;
        }

        if let Some((level, text)) = heading(line) {
            blocks.push(Block {
                kind: BlockKind::Heading { level, text },
                line_start: i,
                line_end: i + 1,
            });
            i += 1;
            continue;
        }

        if let Some((marker, task, text)) = list_item(line) {
            blocks.push(Block {
                kind: BlockKind::List { marker, task, text },
                line_start: i,
                line_end: i + 1,
            });
            i += 1;
            continue;
        }

        blocks.push(Block {
            kind: BlockKind::Paragraph(line.to_string()),
            line_start: i,
            line_end: i + 1,
        });
        i += 1;
    }
    blocks
}

/// Case-insensitive (ASCII) search. Returns non-overlapping byte ranges.
pub fn find_matches(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let hay: Vec<(usize, char)> = haystack.char_indices().collect();
    let ndl: Vec<char> = needle.chars().map(|c| c.to_ascii_lowercase()).collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + ndl.len() <= hay.len() {
        if (0..ndl.len()).all(|k| hay[i + k].1.to_ascii_lowercase() == ndl[k]) {
            let start = hay[i].0;
            let last = hay[i + ndl.len() - 1];
            out.push((start, last.0 + last.1.len_utf8()));
            i += ndl.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Byte offset of a char index (clamped to `s.chars().count()`).
pub fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map(|(b, _)| b).unwrap_or(s.len())
}

/// Zero-based line number containing `char_idx`.
pub fn line_index_at_char(s: &str, char_idx: usize) -> usize {
    let byte = char_to_byte(s, char_idx);
    s[..byte].bytes().filter(|b| *b == b'\n').count()
}

fn is_plausible_url(text: &str) -> bool {
    let t = text.trim();
    if t.len() < 12 || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    rest.contains('.') && !rest.starts_with('.') && !rest.contains("[]")
}

/// Wrap clipboard text as a Markdown link when it is a single http(s) URL.
/// `range_chars` is the editor selection (collapsed when nothing is selected).
/// Returns the new content and the new selection (label selected on insert).
pub fn paste_url_into(
    content: &str,
    range_chars: (usize, usize),
    clipboard: &str,
) -> Option<(String, (usize, usize))> {
    let url = clipboard.trim();
    if !is_plausible_url(url) || url.contains('\n') {
        return None;
    }
    // Parentheses would terminate the link destination early; angle brackets keep them valid.
    let dest = if url.contains('(') || url.contains(')') {
        format!("<{}>", url)
    } else {
        url.to_string()
    };
    let chars: Vec<char> = content.chars().collect();
    let (a, b) = (range_chars.0.min(range_chars.1).min(chars.len()), range_chars.1.max(range_chars.0).min(chars.len()));
    let selected: String = chars[a..b].iter().collect();
    let selected_trim = selected.trim();
    let (label, select_label) = if selected_trim.is_empty() {
        ("链接文字".to_string(), true)
    } else {
        if selected_trim.contains('\n') {
            return None;
        }
        (selected_trim.to_string(), false)
    };
    let inserted = format!("[{}]({})", label, dest);
    let mut out = String::with_capacity(content.len() + inserted.len());
    out.extend(&chars[..a]);
    out.push_str(&inserted);
    out.extend(&chars[b..]);
    let end = a + inserted.chars().count();
    if select_label {
        let label_len = label.chars().count();
        Some((out, (a + 1, a + 1 + label_len)))
    } else {
        Some((out, (end, end)))
    }
}

fn list_prefix(line: &str) -> Option<(&str, Option<u32>)> {
    for prefix in ["- [ ] ", "- [x] ", "- [X] "] {
        if line.starts_with(prefix) {
            return Some((prefix, None));
        }
    }
    for prefix in ["- ", "* ", "+ "] {
        if line.starts_with(prefix) {
            return Some((prefix, None));
        }
    }
    let digits = line.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=3).contains(&digits) {
        let rest = &line[digits..];
        for sep in [". ", ") "] {
            if rest.starts_with(sep) {
                let prefix = &line[..digits + sep.len()];
                let n = line[..digits].parse::<u32>().ok()?;
                return Some((prefix, Some(n)));
            }
        }
    }
    None
}

/// After Enter inserted a newline (so `after_newline` is `before` + "\n" at the
/// cursor), continue the list on the previous line: tasks become `- [ ] `,
/// bullets repeat, ordered items increment. Pressing Enter on an empty list
/// item removes its marker instead ("exit the list").
/// Returns the new text and the new cursor char index, or `None` when the
/// previous line is not a list item.
pub fn apply_list_continuation(after_newline: &str, cursor_char: usize) -> Option<(String, usize)> {
    let byte = char_to_byte(after_newline, cursor_char);
    if byte == 0 || !after_newline[..byte].ends_with('\n') {
        return None;
    }
    let prev_nl = after_newline[..byte - 1].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let prev_end = byte - 1;
    let raw_prev = &after_newline[prev_nl..prev_end];
    let prev = raw_prev.strip_suffix('\r').unwrap_or(raw_prev);
    let (prefix, numbered) = list_prefix(prev)?;
    let rest = &prev[prefix.len()..];
    if rest.trim().is_empty() {
        // Exit the list: drop the marker from the previous line and keep the new empty line.
        let mut out = String::with_capacity(after_newline.len());
        out.push_str(&after_newline[..prev_nl]);
        out.push_str(&after_newline[prev_end..]);
        let new_cursor = cursor_char - prev.chars().count();
        return Some((out, new_cursor));
    }
    let marker = match numbered {
        Some(n) => format!("{}. ", n + 1),
        None if prefix.starts_with("- [") => "- [ ] ".to_string(),
        None => prefix.to_string(),
    };
    let mut out = String::with_capacity(after_newline.len() + marker.len());
    out.push_str(&after_newline[..byte]);
    out.push_str(&marker);
    out.push_str(&after_newline[byte..]);
    Some((out, cursor_char + marker.chars().count()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_cover_headings_lists_quotes_code_tables_and_rules() {
        let src = "# 标题\n\n- [ ] 待办\n- [x] 完成\n1. 第一\n2) 第二\n> 引用一\n> 引用二\n\n```rust\nfn main() {}\n```\n\n| 名称 | 数值 | 备注 |\n| :--- | ---: | :---: |\n| A | 1 | 中 |\n| B | 2 |\n\n---\n普通一行\n";
        let blocks = parse_blocks(src);
        assert_eq!(blocks[0].kind, BlockKind::Heading { level: 1, text: "标题".into() });
        assert_eq!(blocks[0].line_start, 0);
        assert_eq!(blocks[1].kind, BlockKind::Blank);
        assert_eq!(
            blocks[2].kind,
            BlockKind::List { marker: "•".into(), task: Some(false), text: "待办".into() }
        );
        assert_eq!(
            blocks[3].kind,
            BlockKind::List { marker: "•".into(), task: Some(true), text: "完成".into() }
        );
        assert_eq!(
            blocks[4].kind,
            BlockKind::List { marker: "1.".into(), task: None, text: "第一".into() }
        );
        assert_eq!(
            blocks[5].kind,
            BlockKind::List { marker: "2.".into(), task: None, text: "第二".into() }
        );
        assert_eq!(
            blocks[6].kind,
            BlockKind::Quote(vec!["引用一".into(), "引用二".into()])
        );
        assert_eq!(blocks[6].line_start, 6);
        assert_eq!(blocks[6].line_end, 8);
        assert_eq!(
            blocks[8].kind,
            BlockKind::Code { lang: "rust".into(), lines: vec!["fn main() {}".into()] }
        );
        assert_eq!((blocks[8].line_start, blocks[8].line_end), (9, 12));
        assert_eq!(
            blocks[10].kind,
            BlockKind::Table {
                header: vec!["名称".into(), "数值".into(), "备注".into()],
                aligns: vec![Align::Left, Align::Right, Align::Center],
                rows: vec![
                    vec!["A".into(), "1".into(), "中".into()],
                    vec!["B".into(), "2".into(), "".into()],
                ],
            }
        );
        assert_eq!(blocks[13].line_start, 19, "the final paragraph follows the rule");
        assert_eq!(blocks[12].kind, BlockKind::Rule);
        assert_eq!(blocks[13].kind, BlockKind::Paragraph("普通一行".into()));
    }

    #[test]
    fn blocks_keep_untitled_text_and_unclosed_code() {
        let blocks = parse_blocks("hello\n```\ncode without closing fence\n");
        assert_eq!(blocks[0].kind, BlockKind::Paragraph("hello".into()));
        assert_eq!(
            blocks[1].kind,
            BlockKind::Code { lang: "".into(), lines: vec!["code without closing fence".into()] }
        );
        assert_eq!(blocks[1].line_end, 3);
        // A pipe line without a separator row is just a paragraph.
        assert_eq!(
            parse_blocks("a | b\nc | d")[0].kind,
            BlockKind::Paragraph("a | b".into())
        );
        // Blank lines inside a quote are preserved as empty quote lines.
        let q = parse_blocks("> a\n>\n> b");
        assert_eq!(q[0].kind, BlockKind::Quote(vec!["a".into(), "".into(), "b".into()]));
    }

    #[test]
    fn search_is_case_insensitive_and_byte_indexed() {
        let s = "Rust 笔记 rust RUST 记事";
        let m = find_matches(s, "rust");
        assert_eq!(m.len(), 3);
        assert_eq!(&s[m[0].0..m[0].1], "Rust");
        assert_eq!(&s[m[1].0..m[1].1], "rust");
        assert_eq!(&s[m[2].0..m[2].1], "RUST");
        let cn = find_matches("数据要素 与 数据资产", "数据");
        assert_eq!(cn.len(), 2);
        assert_eq!(&"数据要素 与 数据资产"[cn[1].0..cn[1].1], "数据");
        assert!(find_matches("abc", "").is_empty());
        assert!(find_matches("abc", "zzz").is_empty());
        assert_eq!(find_matches("aaaa", "aa").len(), 2, "matches never overlap");
    }

    #[test]
    fn url_paste_wraps_selection_or_inserts_selectable_label() {
        // Collapsed cursor → placeholder label is selected so typing replaces it.
        let (out, sel) = paste_url_into("前面 后面", (3, 3), " https://example.com/a ").unwrap();
        assert_eq!(out, "前面 [链接文字](https://example.com/a)后面");
        let sel_text: String = out.chars().skip(sel.0).take(sel.1 - sel.0).collect();
        assert_eq!(sel_text, "链接文字");

        // Selected text becomes the link label and the caret lands after the link.
        let src = "看看 Rust 官网";
        let chars: Vec<char> = src.chars().collect();
        let a = chars.iter().take_while(|c| **c != 'R').count();
        let b = a + 4;
        let (out, sel) = paste_url_into(src, (a, b), "https://www.rust-lang.org").unwrap();
        assert_eq!(out, "看看 [Rust](https://www.rust-lang.org) 官网");
        assert_eq!(sel.0, sel.1);
        assert_eq!(sel.0, "看看 [Rust](https://www.rust-lang.org)".chars().count());

        // A reversed selection is normalised.
        let (out2, _) = paste_url_into("ab", (2, 0), "http://x.cn/p").unwrap();
        assert_eq!(out2, "[ab](http://x.cn/p)");

        // Parentheses stay valid inside angle brackets; non-URL clipboard is ignored.
        let (out3, _) = paste_url_into("", (0, 0), "https://a.cn/x_(1)").unwrap();
        assert_eq!(out3, "[链接文字](<https://a.cn/x_(1)>)");
        assert!(paste_url_into("abc", (1, 1), "普通文字").is_none());
        assert!(paste_url_into("abc", (1, 1), "https://a.cn/x y").is_none());
        assert!(paste_url_into("abc", (1, 1), "ftp://a.cn/file").is_none());
        assert!(paste_url_into("abc", (1, 1), "https://\n").is_none());
        // Multi-line selection falls back to normal paste.
        assert!(paste_url_into("a\nb", (0, 3), "https://a.cn").is_none());
    }

    #[test]
    fn enter_continues_tasks_bullets_and_numbers_and_exits_empty_items() {
        // Enter at the end of a task adds an unchecked task marker.
        let (out, cur) = apply_list_continuation("- [ ] 买牛奶\n", 10).unwrap();
        assert_eq!(out, "- [ ] 买牛奶\n- [ ] ");
        assert_eq!(cur, 16);
        // Completed tasks continue as unchecked.
        let (out, _) = apply_list_continuation("- [x] 完成\n", 9).unwrap();
        assert_eq!(out, "- [x] 完成\n- [ ] ");
        // Bullets repeat; ordered items increment.
        let (out, _) = apply_list_continuation("- 一\n", 4).unwrap();
        assert_eq!(out, "- 一\n- ");
        let (out, _) = apply_list_continuation("9. 九\n", 5).unwrap();
        assert_eq!(out, "9. 九\n10. ");
        // Enter on an empty task clears it and stays on the now-empty line.
        let (out, cur) = apply_list_continuation("前文\n- [ ] \n", 10).unwrap();
        assert_eq!(out, "前文\n\n");
        assert_eq!(cur, 4);
        // Splitting a list item in the middle moves the remainder to the new item.
        let src = "- [ ] 买牛奶和面包";
        let split = 9; // after "买牛奶"
        let mut typed: String = src.chars().take(split).collect();
        typed.push('\n');
        typed.extend(src.chars().skip(split));
        let (out, cur) = apply_list_continuation(&typed, split + 1).unwrap();
        assert_eq!(out, "- [ ] 买牛奶\n- [ ] 和面包");
        assert_eq!(cur, split + 1 + 6);
        // Not a list / cursor not at line start.
        assert!(apply_list_continuation("普通\n", 3).is_none());
        assert!(apply_list_continuation("- 一\nabc", 3).is_none());
        assert!(apply_list_continuation("# 标题\n", 4).is_none());
        // CRLF input keeps working.
        let (out, _) = apply_list_continuation("- [ ] 任务\r\n", 10).unwrap();
        assert_eq!(out, "- [ ] 任务\r\n- [ ] ");
    }

    #[test]
    fn line_index_helpers_handle_unicode() {
        let s = "第一行\n第二行\n第三";
        assert_eq!(line_index_at_char(s, 0), 0);
        assert_eq!(line_index_at_char(s, 3), 0);
        assert_eq!(line_index_at_char(s, 4), 1);
        assert_eq!(char_to_byte(s, 4), "第一行\n".len());
        assert_eq!(line_index_at_char(s, 8), 2);
        assert_eq!(line_index_at_char(s, 999), 2);
    }
}
