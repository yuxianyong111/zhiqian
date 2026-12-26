//! 导出：把便签写成 Markdown 或独立 HTML 文件。
//!
//! 只做“把已有内容原样交出去”这件事，不改动原笔记。
//! Markdown 导出就是复制文件正文；HTML 导出复用 `markdown` 模块的块解析，
//! 生成一个自带样式、双击即可在浏览器打开的单文件。

use crate::markdown::{self, Align as MdAlign, Block, BlockKind};
use std::fs;
use std::path::{Path, PathBuf};

/// 导出格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Html,
}

impl ExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::Html => "html",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "Markdown (.md)",
            ExportFormat::Html => "网页 (.html)",
        }
    }
}

/// 文件名里不能出现的字符替换掉，避免导出失败。
pub fn safe_file_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if (c as u32) < 32 => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "便签".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// 行内 Markdown 的最小渲染：`**粗体**`、`*斜体*`、`` `代码` ``、`[文字](链接)`。
/// 先转义 HTML，再把标记替换成标签，避免把用户写的尖括号当标签执行。
fn inline_html(text: &str) -> String {
    let escaped = escape_html(text);
    let mut out = String::with_capacity(escaped.len());
    let chars: Vec<char> = escaped.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // 行内代码
        if chars[i] == '`' {
            if let Some(close) = chars[i + 1..].iter().position(|c| *c == '`') {
                let inner: String = chars[i + 1..i + 1 + close].iter().collect();
                out.push_str("<code>");
                out.push_str(&inner);
                out.push_str("</code>");
                i += close + 2;
                continue;
            }
        }
        // 链接
        if chars[i] == '[' {
            if let Some(close) = chars[i + 1..].iter().position(|c| *c == ']') {
                let after = i + 1 + close;
                if chars.get(after + 1) == Some(&'(') {
                    if let Some(paren) = chars[after + 2..].iter().position(|c| *c == ')') {
                        let label: String = chars[i + 1..after].iter().collect();
                        let href: String = chars[after + 2..after + 2 + paren].iter().collect();
                        out.push_str(&format!("<a href=\"{}\">{}</a>", href, label));
                        i = after + 2 + paren + 1;
                        continue;
                    }
                }
            }
        }
        // 粗体
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            if let Some(close) = (i + 2..chars.len().saturating_sub(1))
                .find(|j| chars[*j] == '*' && chars.get(j + 1) == Some(&'*'))
            {
                let inner: String = chars[i + 2..close].iter().collect();
                out.push_str("<strong>");
                out.push_str(&inner);
                out.push_str("</strong>");
                i = close + 2;
                continue;
            }
        }
        // 斜体（单个星号，且后面不是星号）
        if chars[i] == '*' && chars.get(i + 1) != Some(&'*') {
            if let Some(close) = (i + 1..chars.len()).find(|j| chars[*j] == '*') {
                if close > i + 1 {
                    let inner: String = chars[i + 1..close].iter().collect();
                    out.push_str("<em>");
                    out.push_str(&inner);
                    out.push_str("</em>");
                    i = close + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn render_blocks(blocks: &[Block], out: &mut String, list_open: &mut Option<String>) {
    let close_list = |out: &mut String, open: &mut Option<String>| {
        if let Some(tag) = open.take() {
            out.push_str(&format!("</{}>\n", tag));
        }
    };
    for block in blocks {
        match &block.kind {
            BlockKind::Heading { level, text } => {
                close_list(out, list_open);
                let lv = (*level).clamp(1, 6);
                out.push_str(&format!("<h{lv}>{}</h{lv}>\n", inline_html(text)));
            }
            BlockKind::Paragraph(text) => {
                close_list(out, list_open);
                if text.trim().is_empty() {
                    continue;
                }
                out.push_str(&format!("<p>{}</p>\n", inline_html(text)));
            }
            BlockKind::List { marker, task, text } => {
                let ordered = marker.trim_end_matches('.').chars().all(|c| c.is_ascii_digit())
                    && marker.trim_end_matches('.').len() > 0;
                let tag = if ordered { "ol" } else { "ul" };
                if list_open.as_deref() != Some(tag) {
                    close_list(out, list_open);
                    out.push_str(&format!("<{tag}>\n"));
                    *list_open = Some(tag.to_string());
                }
                let body = inline_html(text);
                match task {
                    Some(done) => {
                        let checked = if *done { " checked" } else { "" };
                        out.push_str(&format!(
                            "<li class=\"task\"><input type=\"checkbox\" disabled{checked}> {body}</li>\n"
                        ));
                    }
                    None => out.push_str(&format!("<li>{body}</li>\n")),
                }
            }
            BlockKind::Quote(lines) => {
                close_list(out, list_open);
                out.push_str("<blockquote>\n");
                for line in lines {
                    out.push_str(&format!("<p>{}</p>\n", inline_html(line)));
                }
                out.push_str("</blockquote>\n");
            }
            BlockKind::Code { lang, lines } => {
                close_list(out, list_open);
                let cls = if lang.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{}\"", escape_html(lang))
                };
                out.push_str(&format!("<pre><code{cls}>"));
                out.push_str(&escape_html(&lines.join("\n")));
                out.push_str("</code></pre>\n");
            }
            BlockKind::Table { header, aligns, rows } => {
                close_list(out, list_open);
                out.push_str("<table>\n<thead>\n<tr>");
                for (i, cell) in header.iter().enumerate() {
                    let al = match aligns.get(i) {
                        Some(MdAlign::Center) => " style=\"text-align:center\"",
                        Some(MdAlign::Right) => " style=\"text-align:right\"",
                        _ => "",
                    };
                    out.push_str(&format!("<th{al}>{}</th>", inline_html(cell)));
                }
                out.push_str("</tr>\n</thead>\n<tbody>\n");
                for row in rows {
                    out.push_str("<tr>");
                    for (i, cell) in row.iter().enumerate() {
                        let al = match aligns.get(i) {
                            Some(MdAlign::Center) => " style=\"text-align:center\"",
                            Some(MdAlign::Right) => " style=\"text-align:right\"",
                            _ => "",
                        };
                        out.push_str(&format!("<td{al}>{}</td>", inline_html(cell)));
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</tbody>\n</table>\n");
            }
            BlockKind::Rule => {
                close_list(out, list_open);
                out.push_str("<hr>\n");
            }
            BlockKind::Blank => {
                close_list(out, list_open);
            }
        }
    }
    close_list(out, list_open);
}

/// 把一条便签渲染成可独立打开的 HTML 文档。
pub fn note_to_html(title: &str, content: &str) -> String {
    let blocks = markdown::parse_blocks(content);
    let mut body = String::new();
    let mut open: Option<String> = None;
    render_blocks(&blocks, &mut body, &mut open);
    format!(
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
  :root {{ color-scheme: light; }}
  body {{
    margin: 0; padding: 48px 24px 96px;
    background: #f6f1e7;
    font-family: "Kaiti SC", "STKaiti", "KaiTi", "PingFang SC", "Microsoft YaHei", serif;
    color: #2b2621;
    line-height: 1.9;
    font-size: 16px;
  }}
  main {{ max-width: 720px; margin: 0 auto; background: #fffdf8;
         padding: 56px 56px 72px; border-radius: 4px;
         box-shadow: 0 2px 24px rgba(80, 60, 30, .10); }}
  h1, h2, h3, h4, h5, h6 {{ line-height: 1.45; margin: 1.6em 0 .6em; }}
  h1 {{ font-size: 1.9em; }}
  h2 {{ font-size: 1.5em; }}
  h3 {{ font-size: 1.25em; }}
  p {{ margin: .7em 0; }}
  ul, ol {{ padding-left: 1.6em; margin: .7em 0; }}
  li {{ margin: .3em 0; }}
  li.task {{ list-style: none; margin-left: -1.4em; }}
  blockquote {{ margin: 1em 0; padding: .4em 1em; border-left: 3px solid #c8b48a;
                background: #f7f2e8; color: #55504a; }}
  blockquote p {{ margin: .3em 0; }}
  code {{ background: #f0ebe1; padding: .1em .35em; border-radius: 3px;
          font-family: Consolas, "Cascadia Mono", monospace; font-size: .92em; }}
  pre {{ background: #f0ebe1; padding: 14px 16px; border-radius: 6px; overflow-x: auto; }}
  pre code {{ background: none; padding: 0; }}
  table {{ border-collapse: collapse; width: 100%; margin: 1em 0; }}
  th, td {{ border-bottom: 1px solid #e2d9c9; padding: 8px 10px; text-align: left; }}
  th {{ font-weight: normal; border-bottom-width: 2px; }}
  hr {{ border: none; border-top: 1px solid #e2d9c9; margin: 2em 0; }}
  a {{ color: #a2703a; }}
</style>
</head>
<body>
<main>
{body}</main>
</body>
</html>
"#,
        title = escape_html(title),
        body = body
    )
}

/// 把一个便签内容写到 `dir/stem.ext`，重名时自动加序号。
pub fn export_one(
    dir: &Path,
    stem: &str,
    content: &str,
    format: ExportFormat,
) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let base = safe_file_stem(stem);
    let mut candidate = dir.join(format!("{}.{}", base, format.ext()));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{}-{}.{}", base, n, format.ext()));
        n += 1;
        if n > 9999 {
            break;
        }
    }
    let body = match format {
        ExportFormat::Markdown => content.to_string(),
        ExportFormat::Html => note_to_html(&base, content),
    };
    fs::write(&candidate, body)?;
    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_stem_drops_illegal_characters() {
        assert_eq!(safe_file_stem("早会/记录:2026"), "早会_记录_2026");
        assert_eq!(safe_file_stem("   "), "便签");
        assert_eq!(safe_file_stem("a*b?c"), "a_b_c");
    }

    #[test]
    fn html_escapes_and_renders_common_markup() {
        let html = note_to_html("标题", "# 标题\n\n**加粗** 与 <script>\n\n- [x] 已完成\n");
        assert!(html.contains("<h1>标题</h1>"));
        assert!(html.contains("<strong>加粗</strong>"));
        assert!(html.contains("&lt;script&gt;"), "尖括号必须转义");
        assert!(!html.contains("<script>"));
        assert!(html.contains("type=\"checkbox\" disabled checked"));
    }

    #[test]
    fn export_writes_file_and_avoids_overwrite() {
        let dir = std::env::temp_dir().join(format!("zhiqian-export-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let a = export_one(&dir, "早会", "# 早会\n", ExportFormat::Markdown).unwrap();
        assert!(a.ends_with("早会.md"));
        assert_eq!(fs::read_to_string(&a).unwrap(), "# 早会\n");
        let b = export_one(&dir, "早会", "# 早会\n", ExportFormat::Markdown).unwrap();
        assert_ne!(a, b, "同名再导出不能覆盖原文件");
        let c = export_one(&dir, "早会", "# 早会\n", ExportFormat::Html).unwrap();
        assert!(c.ends_with("早会.html"));
        let _ = fs::remove_dir_all(&dir);
    }
}
