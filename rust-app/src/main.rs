#![windows_subsystem = "windows"]

use eframe::egui;
use egui::{
    text::{LayoutJob, TextFormat},
    Align, CentralPanel, Color32, Context, CornerRadius, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Galley, Id, LayerId, Layout, Margin, Pos2, Rect,
    RichText, ScrollArea, Sense, Shape, SidePanel, Stroke, StrokeKind, TextEdit, TextureHandle,
    TextureOptions, TextureWrapMode, Ui, Vec2, ViewportCommand, WindowLevel,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const FOLDERS: [&str; 4] = ["今日必做", "工作记录", "灵感速记", "资料整理"];
// 五套主题配色，取自 EastNexus-Dev/smartisan-notes 的 CSS 变量
// （暖白纸感 / 深夜便签 / iPhone 备忘录 / Bear 极简 / 电报）
#[derive(Clone, Copy)]
struct Theme {
    name: &'static str,
    bg: Color32,               // 纸面
    surface: Color32,          // 卡片、输入面
    surface_variant: Color32,  // 侧栏、次级面
    on_bg: Color32,            // 正文
    on_surface: Color32,       // 次级正文
    on_surface_variant: Color32, // 弱化文字
    primary: Color32,          // 主色（填充）
    accent: Color32,           // 可读的强调文字色
    on_primary: Color32,
    secondary: Color32,
    outline: Color32,
    #[allow(dead_code)]
    divider: Color32,
    date_text: Color32,
    search_bg: Color32,
    desk: Color32,
    is_dark: bool,
}

const THEMES: [Theme; 5] = [
    Theme {
        name: "暖白纸感",
        bg: Color32::from_rgb(255, 248, 240),
        surface: Color32::from_rgb(255, 255, 255),
        surface_variant: Color32::from_rgb(245, 237, 227),
        on_bg: Color32::from_rgb(44, 44, 44),
        on_surface: Color32::from_rgb(51, 51, 51),
        on_surface_variant: Color32::from_rgb(136, 136, 136),
        primary: Color32::from_rgb(232, 168, 73),
        accent: Color32::from_rgb(186, 112, 27),
        on_primary: Color32::from_rgb(255, 255, 255),
        secondary: Color32::from_rgb(107, 158, 107),
        outline: Color32::from_rgb(224, 213, 200),
        divider: Color32::from_rgb(237, 229, 218),
        date_text: Color32::from_rgb(176, 160, 140),
        search_bg: Color32::from_rgb(240, 232, 222),
        desk: Color32::from_rgb(231, 225, 213),
        is_dark: false,
    },
    Theme {
        name: "深夜便签",
        bg: Color32::from_rgb(26, 26, 26),
        surface: Color32::from_rgb(36, 36, 36),
        surface_variant: Color32::from_rgb(42, 42, 42),
        on_bg: Color32::from_rgb(232, 232, 232),
        on_surface: Color32::from_rgb(224, 224, 224),
        on_surface_variant: Color32::from_rgb(136, 136, 136),
        primary: Color32::from_rgb(240, 176, 64),
        accent: Color32::from_rgb(240, 176, 64),
        on_primary: Color32::from_rgb(26, 26, 26),
        secondary: Color32::from_rgb(107, 170, 107),
        outline: Color32::from_rgb(58, 58, 58),
        divider: Color32::from_rgb(51, 51, 51),
        date_text: Color32::from_rgb(119, 119, 119),
        search_bg: Color32::from_rgb(42, 42, 42),
        desk: Color32::from_rgb(14, 14, 14),
        is_dark: true,
    },
    Theme {
        name: "iPhone 备忘录",
        bg: Color32::from_rgb(242, 242, 247),
        surface: Color32::from_rgb(255, 255, 255),
        surface_variant: Color32::from_rgb(248, 248, 248),
        on_bg: Color32::from_rgb(28, 28, 30),
        on_surface: Color32::from_rgb(51, 51, 51),
        on_surface_variant: Color32::from_rgb(142, 142, 147),
        primary: Color32::from_rgb(0, 122, 255),
        accent: Color32::from_rgb(0, 102, 221),
        on_primary: Color32::from_rgb(255, 255, 255),
        secondary: Color32::from_rgb(52, 199, 89),
        outline: Color32::from_rgb(229, 229, 234),
        divider: Color32::from_rgb(229, 229, 234),
        date_text: Color32::from_rgb(142, 142, 147),
        search_bg: Color32::from_rgb(229, 229, 234),
        desk: Color32::from_rgb(224, 224, 232),
        is_dark: false,
    },
    Theme {
        name: "Bear 极简",
        bg: Color32::from_rgb(250, 250, 250),
        surface: Color32::from_rgb(255, 255, 255),
        surface_variant: Color32::from_rgb(245, 245, 245),
        on_bg: Color32::from_rgb(45, 45, 45),
        on_surface: Color32::from_rgb(51, 51, 51),
        on_surface_variant: Color32::from_rgb(153, 153, 153),
        primary: Color32::from_rgb(212, 88, 90),
        accent: Color32::from_rgb(192, 69, 72),
        on_primary: Color32::from_rgb(255, 255, 255),
        secondary: Color32::from_rgb(94, 172, 207),
        outline: Color32::from_rgb(235, 235, 235),
        divider: Color32::from_rgb(238, 238, 238),
        date_text: Color32::from_rgb(170, 170, 170),
        search_bg: Color32::from_rgb(240, 240, 240),
        desk: Color32::from_rgb(233, 233, 233),
        is_dark: false,
    },
    Theme {
        name: "电报",
        bg: Color32::from_rgb(255, 255, 255),
        surface: Color32::from_rgb(255, 255, 255),
        surface_variant: Color32::from_rgb(245, 245, 245),
        on_bg: Color32::from_rgb(0, 0, 0),
        on_surface: Color32::from_rgb(26, 26, 26),
        on_surface_variant: Color32::from_rgb(119, 119, 119),
        primary: Color32::from_rgb(0, 136, 204),
        accent: Color32::from_rgb(0, 102, 153),
        on_primary: Color32::from_rgb(255, 255, 255),
        secondary: Color32::from_rgb(80, 168, 80),
        outline: Color32::from_rgb(224, 224, 224),
        divider: Color32::from_rgb(238, 238, 238),
        date_text: Color32::from_rgb(153, 153, 153),
        search_bg: Color32::from_rgb(245, 245, 245),
        desk: Color32::from_rgb(238, 240, 242),
        is_dark: false,
    },
];

fn theme_at(i: usize) -> &'static Theme {
    &THEMES[i.min(THEMES.len() - 1)]
}

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

#[derive(Serialize, Deserialize, Clone)]
struct Note {
    path: String,
    name: String,
    folder: String,
    content: String,
    color: usize,
    updated_at: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn notes_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
    let docs = PathBuf::from(&home).join("Documents");
    if docs.is_dir() {
        docs.join("纸签笔记")
    } else {
        PathBuf::from(&home).join("纸签笔记")
    }
}

fn colors_file() -> PathBuf {
    notes_dir().join(".zhiqian_colors.json")
}

fn load_colors() -> HashMap<String, usize> {
    fs::read_to_string(colors_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_colors(map: &HashMap<String, usize>) {
    if let Ok(s) = serde_json::to_string_pretty(map) {
        let _ = fs::write(colors_file(), s);
    }
}

fn safe_path(rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
        return None;
    }
    let normalized = rel.replace('\\', "/");
    if normalized.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
        return None;
    }
    Some(notes_dir().join(&normalized))
}

fn seed_content() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "今日必做/今日必做.md",
            "# 今日必做\n\n- [x] 梳理今天的工作主线，先定最重要的三件事\n- [ ] 完成数据要素相关材料整理\n- [ ] 回复待办消息，把悬而未决的事项收口\n- [ ] 下班前留 15 分钟，写明天的第一步\n\n> 便签里的 `- [ ]` 就是待办，点一下行首方框即可勾选，直接写回 md 文件。\n\n---\n\n随手记一句：把最难的那件事放在精力最好的时段。\n",
        ),
        (
            "工作记录/工作日志模板.md",
            "# 工作记录\n\n## 上午\n- \n\n## 下午\n- \n\n## 待跟进\n- [ ] \n\n> 按日期复制或新建便签，文件名即日期，搜索时一眼能找到。\n",
        ),
        (
            "灵感速记/关于笔记方式的一点想法.md",
            "# 关于笔记方式的一点想法\n\n工具越轻，越容易坚持。\n\n真正好用的笔记软件不该让人先学会一套操作：打开就写，关掉就存，文件就是普通的 `.md`，哪天不用了也能直接拿走。\n\n- 想记工作内容 → 按日期开一张\n- 想记一闪而过的念头 → 一键新建，不分类也没关系\n- 想整理资料 → 标题分级、引用、待办、代码块够用了\n\n**不追求功能全，只追求打开得快、写得顺、放得久。**\n",
        ),
        (
            "资料整理/Markdown 常用写法速查.md",
            "# Markdown 常用写法速查\n\n## 标题\n`# 一级` · `## 二级` · `### 三级`\n\n## 列表与待办\n- 普通条目\n- [ ] 未完成\n- [x] 已完成\n\n## 引用与强调\n> 引用一段话，适合放摘录和结论\n\n**加粗**  *斜体*  `行内代码`\n\n---\n\n```\n代码块保持原样，适合贴配置、字段、SQL\n```\n\n所有内容都直接对应 md 原文，不绑定私有数据库。\n",
        ),
    ]
}

fn chrono_lite_date() -> String {
    let secs = now_ms() / 1000;
    let days = (secs / 86400) as i64;
    let mut year = 1970i64;
    let mut rem = days;
    loop {
        let len = if leap(year) { 366 } else { 365 };
        if rem < len {
            break;
        }
        rem -= len;
        year += 1;
    }
    let mut month = 1;
    for m in 1..=12 {
        let len = month_days(year, m);
        if rem < len {
            month = m;
            break;
        }
        rem -= len;
    }
    format!("{}-{:02}-{:02}", year, month, rem + 1)
}
fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}
fn month_days(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if leap(y) { 29 } else { 28 },
        _ => 30,
    }
}

fn init_dir() {
    let root = notes_dir();
    let _ = fs::create_dir_all(&root);
    for f in FOLDERS {
        let _ = fs::create_dir_all(root.join(f));
    }
    let has_md = fs::read_dir(&root)
        .map(|rd| {
            rd.flatten()
                .any(|e| e.path().is_file() && e.path().extension().and_then(|s| s.to_str()) == Some("md"))
        })
        .unwrap_or(false);
    if !has_md {
        for (rel, content) in seed_content() {
            let p = root.join(rel);
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(p, content);
        }
    }
}

fn read_note(rel: &str, colors: &HashMap<String, usize>) -> Option<Note> {
    let full = safe_path(rel)?;
    let content = fs::read_to_string(&full).ok()?;
    let updated_at = fs::metadata(&full)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let folder = rel.split('/').next().unwrap_or("灵感速记").to_string();
    let name = Path::new(rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("未命名")
        .to_string();
    Some(Note {
        path: rel.to_string(),
        name,
        folder,
        content,
        color: *colors.get(rel).unwrap_or(&0),
        updated_at,
    })
}

fn list_notes() -> Vec<Note> {
    let colors = load_colors();
    let mut out = Vec::new();
    fn walk(dir: &Path, root: &Path, colors: &HashMap<String, usize>, out: &mut Vec<Note>) {
        if let Ok(rd) = fs::read_dir(dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.starts_with('.') {
                    continue;
                }
                if p.is_dir() {
                    walk(&p, root, colors, out);
                } else if p.extension().and_then(|s| s.to_str()) == Some("md") {
                    if let Ok(rel) = p.strip_prefix(root) {
                        let rel = rel.to_string_lossy().replace('\\', "/");
                        if let Some(n) = read_note(&rel, colors) {
                            out.push(n);
                        }
                    }
                }
            }
        }
    }
    let root = notes_dir();
    walk(&root, &root, &colors, &mut out);
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    out
}

fn clean_filename(s: &str) -> String {
    s.chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn unique_path(folder: &str, title: &str) -> (String, PathBuf) {
    let clean = clean_filename(title);
    let base = if clean.is_empty() { "未命名便签".to_string() } else { clean };
    let cand = format!("{}/{}.md", folder, base);
    let p = notes_dir().join(&cand);
    if !p.exists() {
        return (cand, p);
    }
    for i in 2..999 {
        let cand = format!("{}/{} {}.md", folder, base, i);
        let p = notes_dir().join(&cand);
        if !p.exists() {
            return (cand, p);
        }
    }
    (cand.clone(), notes_dir().join(&cand))
}

fn create_note(folder: &str, title: &str, content: &str) -> Option<Note> {
    let folder = if FOLDERS.contains(&folder) { folder } else { "灵感速记" };
    let _ = fs::create_dir_all(notes_dir().join(folder));
    let (rel, full) = unique_path(folder, title);
    fs::write(&full, content).ok()?;
    read_note(&rel, &load_colors())
}

fn first_line_md(md: &str) -> String {
    md.lines()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().trim_start_matches('#').trim().to_string())
        .unwrap_or_else(|| "未命名便签".into())
}

fn excerpt_md(md: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    for line in md.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("---") || t.starts_with("```") {
            continue;
        }
        let mut s = t.trim_start_matches(['>', ' ', '\t']).trim();
        s = s.trim_start_matches(['-', '*', ' ']).trim();
        if s.starts_with("[ ]") || s.starts_with("[x]") || s.starts_with("[X]") {
            s = s[3..].trim();
        }
        let cleaned = s.replace('`', "").replace('*', "").replace('#', "");
        let cleaned = cleaned.trim();
        if cleaned.is_empty() {
            continue;
        }
        parts.push(cleaned.to_string());
        if parts.len() >= 2 {
            break;
        }
    }
    let out = parts.join(" · ");
    if out.is_empty() { "点开开始写…".into() } else { out.chars().take(34).collect() }
}

fn human_time(ts: u64) -> String {
    let diff = now_ms().saturating_sub(ts);
    if diff < 60_000 { "刚刚".into() }
    else if diff < 3_600_000 { format!("{} 分钟前", diff / 60_000) }
    else if diff < 86_400_000 { format!("{} 小时前", diff / 3_600_000) }
    else { format!("{} 天前", diff / 86_400_000) }
}

fn setup_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let load = |p: &str| fs::read(p).ok().map(FontData::from_owned);
    if let Some(d) = load("C:/Windows/Fonts/simkai.ttf") {
        fonts.font_data.insert("kai".into(), Arc::new(d));
        fonts.families.insert(FontFamily::Name("kai".into()), vec!["kai".into(), "yahei".into()]);
    }
    if let Some(d) = load("C:/Windows/Fonts/msyh.ttc").or_else(|| load("C:/Windows/Fonts/simhei.ttf")) {
        fonts.font_data.insert("yahei".into(), Arc::new(d));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "yahei".into());
    }
    if let Some(d) = load("C:/Windows/Fonts/consola.ttf") {
        fonts.font_data.insert("consola".into(), Arc::new(d));
        fonts.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "consola".into());
    }
    ctx.set_fonts(fonts);
}

fn make_noise_texture(ctx: &Context, name: &str, seed: u32, alpha: u8) -> TextureHandle {
    let size = 128;
    let mut pixels = Vec::with_capacity(size * size * 4);
    let mut s = seed;
    for _ in 0..(size * size) {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        let v = (s >> 24) as u8;
        let a = if v > 170 { alpha } else { 0 };
        pixels.extend_from_slice(&[90, 70, 45, a]);
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([size, size], &pixels);
    ctx.load_texture(name, img, TextureOptions { wrap_mode: TextureWrapMode::Repeat, ..Default::default() })
}

fn kai(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("kai".into()))
}

fn push_inline(job: &mut LayoutJob, s: &str, mut fmt: TextFormat, base: FontId, mono: FontId, t: &Theme) {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if s[i..].starts_with("**") {
            if let Some(end) = s[i + 2..].find("**") {
                job.append(&s[i + 2..i + 2 + end], 0.0, TextFormat { font_id: base.clone(), color: t.on_bg, ..fmt.clone() });
                i += 4 + end;
                continue;
            }
        }
        if bytes[i] == b'`' {
            if let Some(end) = s[i + 1..].find('`') {
                job.append(&s[i + 1..i + 1 + end], 0.0, TextFormat {
                    font_id: mono.clone(),
                    color: t.accent,
                    background: rgba(t.on_bg, 26),
                    ..fmt.clone()
                });
                i += 2 + end;
                continue;
            }
        }
        if bytes[i] == b'*' {
            if let Some(end) = s[i + 1..].find('*') {
                job.append(&s[i + 1..i + 1 + end], 0.0, TextFormat {
                    font_id: kai(base.size),
                    color: t.on_surface_variant,
                    ..fmt.clone()
                });
                i += 2 + end;
                continue;
            }
        }
        let next = i + 1;
        let ch = s[i..].chars().next().unwrap();
        let end = i + ch.len_utf8();
        let _ = next;
        job.append(&s[i..end], 0.0, fmt.clone());
        i = end;
    }
    let _ = bytes;
}

fn md_galley(ctx: &Context, text: &str, wrap_width: f32, base_size: f32, hide_h1: bool, t: &Theme) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    let base = FontId::proportional(base_size);
    let mono = FontId::monospace(base_size * 0.84);
    let mut in_code = false;
    let mut first = true;
    for line in text.split_inclusive('\n') {
        let raw = line.trim_end_matches('\n');
        let nl = line.ends_with('\n');
        let mut fmt = TextFormat {
            font_id: base.clone(),
            color: t.on_bg,
            line_height: Some(base_size * 2.0),
            ..Default::default()
        };
        if first {
            first = false;
            if hide_h1 && raw.starts_with("# ") {
                let hidden = TextFormat {
                    font_id: base.clone(),
                    color: Color32::TRANSPARENT,
                    line_height: Some(1.0),
                    ..Default::default()
                };
                job.append(raw, 0.0, hidden.clone());
                if nl { job.append("\n", 0.0, hidden); }
                continue;
            }
        }
        if raw.trim_start().starts_with("```") {
            in_code = !in_code;
            fmt.font_id = mono.clone();
            fmt.color = t.date_text;
            fmt.background = rgba(t.on_bg, 20);
            job.append(raw, 0.0, fmt.clone());
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        if in_code {
            fmt.font_id = mono.clone();
            fmt.color = t.on_surface;
            fmt.background = rgba(t.on_bg, 20);
            job.append(raw, 0.0, fmt.clone());
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        if raw.trim() == "---" {
            fmt.color = Color32::TRANSPARENT;
            job.append(raw, 0.0, fmt.clone());
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        let mut head = None;
        for (prefix, level) in [("### ", 3), ("## ", 2), ("# ", 1)] {
            if raw.starts_with(prefix) {
                head = Some((level, prefix.len()));
                break;
            }
        }
        if let Some((level, plen)) = head {
            let size = match level { 1 => 26.0, 2 => 21.0, _ => 17.0 };
            let title_font = kai(size);
            job.append(&raw[..plen], 0.0, TextFormat {
                font_id: FontId::proportional(base_size * 0.8),
                color: rgba(t.accent, 90),
                line_height: Some(size * 1.6),
                ..Default::default()
            });
            push_inline(&mut job, &raw[plen..], TextFormat {
                font_id: title_font,
                color: if level == 3 { t.accent } else { t.on_bg },
                line_height: Some(size * 1.6),
                ..Default::default()
            }, FontId::new(size, FontFamily::Proportional), mono.clone(), t);
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        if raw.starts_with("> ") || raw == ">" {
            let plen = if raw.starts_with("> ") { 2 } else { 1 };
            job.append(&raw[..plen], 0.0, TextFormat { color: t.accent, ..fmt.clone() });
            push_inline(&mut job, &raw[plen..], TextFormat {
                font_id: kai(base_size * 1.05),
                color: t.on_surface_variant,
                ..fmt.clone()
            }, base.clone(), mono.clone(), t);
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        if let Some(rest) = raw.strip_prefix("- [ ] ") {
            job.append("- ", 0.0, TextFormat { color: t.date_text, ..fmt.clone() });
            job.append("[ ] ", 0.0, TextFormat { color: rgba(t.accent, 20), ..fmt.clone() });
            push_inline(&mut job, rest, fmt.clone(), base.clone(), mono.clone(), t);
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        if let Some(rest) = raw.strip_prefix("- [x] ").or_else(|| raw.strip_prefix("- [X] ")) {
            job.append("- ", 0.0, TextFormat { color: t.date_text, ..fmt.clone() });
            job.append("[x] ", 0.0, TextFormat { color: rgba(t.accent, 20), ..fmt.clone() });
            push_inline(&mut job, rest, TextFormat {
                color: t.date_text,
                strikethrough: Stroke::new(1.0, t.date_text),
                ..fmt.clone()
            }, base.clone(), mono.clone(), t);
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        if let Some(rest) = raw.strip_prefix("- ").or_else(|| raw.strip_prefix("* ")) {
            job.append(&raw[..2], 0.0, TextFormat { color: t.accent, ..fmt.clone() });
            push_inline(&mut job, rest, fmt.clone(), base.clone(), mono.clone(), t);
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        let numbered = raw.find(". ").filter(|&i| i <= 3 && raw[..i].chars().all(|c| c.is_ascii_digit()));
        if let Some(i) = numbered {
            job.append(&raw[..i + 2], 0.0, TextFormat { color: t.accent, ..fmt.clone() });
            push_inline(&mut job, &raw[i + 2..], fmt.clone(), base.clone(), mono.clone(), t);
            if nl { job.append("\n", 0.0, fmt); }
            continue;
        }
        push_inline(&mut job, raw, fmt.clone(), base.clone(), mono.clone(), t);
        if nl { job.append("\n", 0.0, fmt); }
    }
    job.wrap.max_width = wrap_width;
    ctx.fonts(|f| f.layout_job(job))
}

fn paint_paper(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    noise: &TextureHandle,
    lines: bool,
    tape: bool,
    fold: bool,
    t: &Theme,
) {
    let sh = [
        (8.0, 9.0, 0.04),
        (4.0, 4.0, 0.06),
        (1.0, 1.0, 0.07),
    ];
    let shadow_base = if t.is_dark { Color32::from_rgb(0, 0, 0) } else { Color32::from_rgb(64, 48, 28) };
    for (pad, dy, a) in sh {
        let r = rect.expand(pad).translate(Vec2::new(0.0, dy));
        painter.rect_filled(r, CornerRadius::same(4), rgba(shadow_base, (a * 255.0) as u8));
    }
    painter.rect_filled(rect, CornerRadius::same(3), color);
    painter.image(
        noise.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(rect.width() / 128.0, rect.height() / 128.0)),
        Color32::from_white_alpha(if t.is_dark { 10 } else { 20 }),
    );
    if lines {
        let mut y = rect.top() + 152.0;
        while y < rect.bottom() - 20.0 {
            painter.line_segment(
                [pos2(rect.left() + 40.0, y), pos2(rect.right() - 40.0, y)],
                Stroke::new(1.0, rgba(t.on_bg, 24)),
            );
            y += 36.0;
        }
    }
    if tape {
        let tw = 128.0;
        let cx = rect.center().x;
        let ty = rect.top() - 8.0;
        let poly = vec![
            pos2(cx - tw / 2.0 - 2.0, ty + 3.0),
            pos2(cx + tw / 2.0 - 2.0, ty),
            pos2(cx + tw / 2.0 + 2.0, ty + 25.0),
            pos2(cx - tw / 2.0 + 2.0, ty + 28.0),
        ];
        let tape_col = if t.is_dark {
            rgba(Color32::from_rgb(214, 208, 196), 34)
        } else {
            Color32::from_rgba_unmultiplied(232, 220, 192, 205)
        };
        painter.add(Shape::convex_polygon(poly, tape_col, Stroke::NONE));
    }
    if fold {
        let s = 28.0;
        let p = vec![
            pos2(rect.right() - s, rect.bottom()),
            pos2(rect.right(), rect.bottom() - s),
            pos2(rect.right(), rect.bottom()),
        ];
        let fold_fill = if t.is_dark { rgba(Color32::from_rgb(255, 255, 255), 26) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 160) };
        painter.add(Shape::convex_polygon(p.clone(), fold_fill, Stroke::NONE));
        let fold_line = if t.is_dark { rgba(Color32::from_rgb(255, 255, 255), 40) } else { Color32::from_rgba_unmultiplied(140, 122, 96, 55) };
        painter.line_segment([p[0], p[1]], Stroke::new(1.0, fold_line));
    }
    painter.rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, t.outline), StrokeKind::Inside);
}

fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

fn cut(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n {
        s.to_string()
    } else {
        let mut out: String = chars[..n].iter().collect();
        out.push('…');
        out
    }
}

struct App {
    notes: Vec<Note>,
    current: String,
    content: String,
    title_buf: String,
    search: String,
    tab: String,
    read_mode: bool,
    pinned: bool,
    dirty_since: Option<Instant>,
    last_saved: Instant,
    toast: Option<(String, Instant)>,
    noise: Option<TextureHandle>,
    desk_noise: Option<TextureHandle>,
    color_idx: usize,
    confirm_delete: bool,
}

impl App {
    fn new(ctx: &Context) -> Self {
        setup_fonts(ctx);
        init_dir();
        let noise = make_noise_texture(ctx, "paper_noise", 9871, 14);
        let desk_noise = make_noise_texture(ctx, "desk_noise", 12345, 20);
        let notes = list_notes();
        let current = notes
            .iter()
            .find(|n| n.folder == "今日必做")
            .or_else(|| notes.first())
            .map(|n| n.path.clone())
            .unwrap_or_default();
        let content = notes.iter().find(|n| n.path == current).map(|n| n.content.clone()).unwrap_or_default();
        let title_buf = first_line_md(&content);
        let color_idx = test_theme().unwrap_or_else(|| notes.iter().find(|n| n.path == current).map(|n| n.color).unwrap_or(0));
        let mut s = Self {
            notes,
            current,
            content,
            title_buf,
            search: String::new(),
            tab: "all".into(),
            read_mode: false,
            pinned: false,
            dirty_since: None,
            last_saved: Instant::now(),
            toast: None,
            noise: Some(noise),
            desk_noise: Some(desk_noise),
            color_idx,
            confirm_delete: false,
        };
        let _ = &mut s;
        s
    }

    fn theme(&self) -> &'static Theme {
        theme_at(self.color_idx)
    }

    fn current_note(&self) -> Option<&Note> {
        self.notes.iter().find(|n| n.path == self.current)
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn open(&mut self, path: &str) {
        self.save_now();
        if let Some(n) = self.notes.iter().find(|x| x.path == path) {
            self.current = n.path.clone();
            self.content = n.content.clone();
            self.title_buf = first_line_md(&n.content);
            self.color_idx = n.color;
            self.read_mode = false;
            self.dirty_since = None;
        }
    }

    fn save_now(&mut self) {
        if self.dirty_since.is_none() {
            return;
        }
        self.dirty_since = None;
        let title = first_line_md(&self.content);
        let old = self.current.clone();
        let mut path = old.clone();
        if let Some(note) = self.notes.iter_mut().find(|n| n.path == old) {
            note.content = self.content.clone();
            note.name = title.clone();
            note.updated_at = now_ms();
            if title != note.name {
                note.name = title.clone();
            }
        }
        if let Some(full) = safe_path(&path) {
            let _ = fs::write(&full, &self.content);
        }
        if let Some(note) = self.current_note() {
            let old_stem = Path::new(&path).file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if title != old_stem && !title.is_empty() {
                let folder = path.split('/').next().unwrap_or("灵感速记");
                let (new_rel, new_full) = unique_path(folder, &title);
                if let Some(old_full) = safe_path(&path) {
                    if fs::rename(&old_full, &new_full).is_ok() {
                        let mut colors = load_colors();
                        if let Some(c) = colors.remove(&path) {
                            colors.insert(new_rel.clone(), c);
                            save_colors(&colors);
                        }
                        path = new_rel;
                    }
                }
            }
            if let Some(note) = self.notes.iter_mut().find(|n| n.path == old) {
                note.path = path.clone();
                note.name = title;
            }
            self.current = path;
        }
        self.last_saved = Instant::now();
    }

    fn create(&mut self, folder: &str, title: &str, content: Option<String>) {
        self.save_now();
        let body = content.unwrap_or_else(|| format!("# {}\n\n", title));
        if let Some(n) = create_note(folder, title, &body) {
            let path = n.path.clone();
            self.notes.insert(0, n);
            self.open(&path);
            self.notify("已新建便签");
        }
    }

    fn delete_current(&mut self) {
        let path = self.current.clone();
        if let Some(full) = safe_path(&path) {
            let _ = fs::remove_file(full);
        }
        let mut colors = load_colors();
        colors.remove(&path);
        save_colors(&colors);
        self.notes.retain(|n| n.path != path);
        self.current = self.notes.first().map(|n| n.path.clone()).unwrap_or_default();
        self.content = self.current_note().map(|n| n.content.clone()).unwrap_or_default();
        self.title_buf = first_line_md(&self.content);
        self.color_idx = self.current_note().map(|n| n.color).unwrap_or(0);
        self.dirty_since = None;
        self.confirm_delete = false;
        self.notify("已删除便签");
    }

    fn toggle_task_line(&mut self, line_idx: usize) {
        let mut lines: Vec<String> = self.content.lines().map(|s| s.to_string()).collect();
        if line_idx >= lines.len() {
            return;
        }
        if let Some(rest) = lines[line_idx].strip_prefix("- [ ] ") {
            lines[line_idx] = format!("- [x] {}", rest);
        } else if let Some(rest) = lines[line_idx].strip_prefix("- [x] ") {
            lines[line_idx] = format!("- [ ] {}", rest);
        } else {
            return;
        }
        self.content = lines.join("\n");
        if !self.content.ends_with('\n') {
            self.content.push('\n');
        }
        self.title_buf = first_line_md(&self.content);
        self.dirty_since = Some(Instant::now());
    }

    fn render_sidebar(&mut self, ctx: &Context, ui: &mut Ui) {
        let width = ui.available_width();
        let t = self.theme();
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, t.surface_variant);
        ui.painter().line_segment(
            [pos2(width - 1.0, 0.0), pos2(width - 1.0, ui.available_height())],
            Stroke::new(1.0, t.outline),
        );

        // 顶部品牌与窗口按钮（可拖动）
        let top = ui.available_rect_before_wrap().intersect(Rect::from_min_max(
            pos2(0.0, 0.0),
            pos2(width, 38.0),
        ));
        if ui.interact(top, Id::new("drag_bar"), Sense::click_and_drag()).dragged() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(RichText::new("纸签").font(kai(21.0)).color(t.on_bg));
            ui.label(RichText::new("·").color(t.accent).size(15.0));
            ui.label(RichText::new(chrono_lite_date()).size(10.5).color(t.date_text));
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_sized([24.0, 24.0], egui::Button::new(RichText::new("×").size(16.0).color(t.on_surface_variant)).frame(false)).on_hover_text("关闭").clicked() {
                    self.save_now();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                let pin_col = if self.pinned { t.accent } else { t.on_surface_variant };
                if ui.add_sized([24.0, 24.0], egui::Button::new(RichText::new("↑").size(14.0).color(pin_col)).frame(false)).on_hover_text(if self.pinned { "取消置顶" } else { "窗口置顶" }).clicked() {
                    self.pinned = !self.pinned;
                    ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.pinned {
                        WindowLevel::AlwaysOnTop
                    } else {
                        WindowLevel::Normal
                    }));
                }
                if ui.add_sized([24.0, 24.0], egui::Button::new(RichText::new("—").size(13.0).color(t.on_surface_variant)).frame(false)).on_hover_text("最小化").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
            });
        });
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(RichText::new("随手记 · 慢慢整理").size(10.5).color(t.date_text));
        });
        ui.add_space(12.0);

        // 快捷入口（两行两列）
        let items = [("今日必做", "今日必做"), ("灵感速记", "灵感速记"), ("工作记录", "工作记录"), ("资料整理", "资料整理")];
        let mut quick_click: Option<&'static str> = None;
        for row in 0..2 {
            if row > 0 { ui.add_space(6.0); }
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let avail = ui.available_width() - 18.0;
                let bw = (avail - 8.0) / 2.0;
                for &(name, folder) in &items[row * 2..row * 2 + 2] {
                    let active = self.tab == folder;
                    let btn = egui::Button::new(RichText::new(name).size(11.5).color(if active { t.accent } else { t.on_surface_variant }))
                        .fill(if active { rgba(t.primary, 30) } else { rgba(t.surface, 210) })
                        .stroke(Stroke::new(1.0, t.outline))
                        .rounding(CornerRadius::same(5));
                    if ui.add_sized([bw, 32.0], btn).clicked() {
                        quick_click = Some(folder);
                    }
                    ui.add_space(8.0);
                }
            });
        }
        if let Some(folder) = quick_click {
            self.tab = folder.to_string();
            if folder == "今日必做" {
                if let Some(n) = self.notes.iter().find(|n| n.folder == folder).cloned() {
                    self.open(&n.path);
                }
            } else if folder == "灵感速记" {
                self.create("灵感速记", "灵感速记", None);
            }
        }
        ui.add_space(12.0);

        // 搜索
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            let w = (ui.available_width() - 18.0).max(120.0);
            ui.add_sized([w, 32.0], TextEdit::singleline(&mut self.search)
                .id_source("search_box")
                .hint_text("搜索便签内容…")
                .font(FontId::proportional(11.5))
                .frame(true)
                .margin(Margin::symmetric(9, 6))
                .desired_width((w - 34.0).max(80.0))
                .background_color(rgba(t.search_bg, 235))
                .text_color(t.on_bg));
        });
        ui.add_space(10.0);

        // 分类标签
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            for (key, label) in [("all", "全部"), ("工作记录", "工作"), ("灵感速记", "灵感"), ("资料整理", "资料")] {
                let on = self.tab == key;
                let b = egui::Button::new(RichText::new(label).size(10.5).color(if on { t.accent } else { t.date_text }))
                    .frame(false)
                    .fill(if on { rgba(t.primary, 36) } else { Color32::TRANSPARENT });
                if ui.add(b).clicked() {
                    self.tab = key.into();
                }
            }
        });
        ui.separator();

        // 便签栈
        let kw = self.search.trim().to_lowercase();
        let list: Vec<Note> = self.notes.iter()
            .filter(|n| (self.tab == "all" || n.folder == self.tab)
                && (kw.is_empty() || (n.content.to_lowercase().contains(&kw) || n.name.to_lowercase().contains(&kw))))
            .cloned()
            .collect();
        let noise = self.noise.clone();
        let current = self.current.clone();
        let mut picked: Option<String> = None;
        ScrollArea::vertical().max_height((ui.available_height() - 38.0).max(120.0)).show(ui, |ui| {
            ui.add_space(10.0);
            for (i, n) in list.iter().enumerate() {
                let avail = ui.available_width();
                let card_h = 98.0;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail - 32.0, card_h), Sense::click());
                let card_rect = Rect::from_min_size(pos2(rect.left() + 16.0, rect.top()), Vec2::new(rect.width(), card_h));
                let nt = theme_at(n.color);
                let paper = nt.bg;
                if let Some(ref tex) = noise {
                    paint_paper(ui.painter(), card_rect, paper, tex, false, true, true, nt);
                }
                if n.path == current {
                    ui.painter().rect_stroke(card_rect, CornerRadius::same(3), Stroke::new(1.4, t.accent), StrokeKind::Inside);
                }
                if resp.hovered() && n.path != current {
                    ui.painter().rect_stroke(card_rect, CornerRadius::same(3), Stroke::new(1.0, rgba(nt.on_surface_variant, 110)), StrokeKind::Inside);
                }
                if resp.clicked() {
                    picked = Some(n.path.clone());
                }
                let inner = Rect::from_min_max(
                    pos2(card_rect.left() + 12.0, card_rect.top() + 17.0),
                    pos2(card_rect.right() - 12.0, card_rect.bottom() - 10.0),
                );
                let mut child = ui.child_ui(inner, Layout::top_down(Align::LEFT), None);
                child.label(RichText::new(cut(&first_line_md(&n.content), 18)).font(kai(14.0)).color(nt.on_bg));
                child.add_space(2.0);
                child.label(RichText::new(cut(&excerpt_md(&n.content), 21)).size(10.0).color(nt.on_surface_variant));
                child.add_space(4.0);
                child.horizontal(|c| {
                    c.label(RichText::new(&n.folder).size(9.5).color(nt.date_text));
                    let done = n.content.matches("- [x]").count();
                    let total = done + n.content.matches("- [ ]").count();
                    if total > 0 {
                        c.label(RichText::new(format!("√ {}/{}", done, total)).size(9.5).color(nt.accent));
                    }
                    c.with_layout(Layout::right_to_left(Align::Center), |c| {
                        c.label(RichText::new(human_time(n.updated_at)).size(9.5).color(nt.date_text));
                    });
                });
                let _ = i;
                ui.add_space(10.0);
            }
        });
        if let Some(p) = picked {
            self.open(&p);
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label(RichText::new(format!("{} 张便签", self.notes.len())).size(10.0).color(t.date_text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add_sized([52.0, 22.0], egui::Button::new("目录").frame(false)).on_hover_text("打开笔记文件夹").clicked() {
                    let _ = Command::new("explorer").arg(notes_dir()).spawn();
                }
            });
        });
    }

    fn render_stage(&mut self, ctx: &Context, ui: &mut Ui) {
        let stage = ui.available_rect_before_wrap();
        let t = self.theme();
        let pad = 34.0;
        let paper = Rect::from_min_max(
            pos2(stage.left() + pad, stage.top() + pad + 4.0),
            pos2(stage.right() - pad, stage.bottom() - pad),
        );
        let color = t.bg;
        let noise = self.noise.clone();
        if let Some(ref tex) = noise {
            paint_paper(ui.painter(), paper, color, tex, false, true, true, t);
        }
        ui.painter().text(
            pos2(stage.left() + 20.0, 19.0),
            egui::Align2::LEFT_CENTER,
            "直接写 Markdown · 自动保存到本地 .md",
            FontId::proportional(10.5),
            rgba(t.date_text, 220),
        );
        let drag_top = Rect::from_min_max(pos2(stage.left(), 0.0), pos2(stage.right(), 38.0));
        if ui.interact(drag_top, Id::new("stage_drag"), Sense::click_and_drag()).dragged() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let content_rect = Rect::from_min_max(
            pos2(paper.left() + 44.0, paper.top() + 24.0),
            pos2(paper.right() - 44.0, paper.bottom() - 38.0),
        );
        let crumb = match self.current_note() {
            Some(n) if n.name == n.folder => format!("纸签  /  {}", n.folder),
            Some(n) => format!("纸签  /  {}  /  {}", n.folder, n.name),
            None => "纸签".to_string(),
        };
        let mut child = ui.child_ui(content_rect, Layout::top_down(Align::LEFT), None);
        child.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(crumb).size(9.5).color(t.date_text));
                ui.add_space(4.0);
                let tb = TextEdit::singleline(&mut self.title_buf)
                    .font(kai(27.0))
                    .text_color(t.on_bg)
                    .frame(false)
                    .desired_width(paper.width() - 210.0)
                    .margin(Margin::ZERO);
                if ui.add(tb).changed() {
                    let mut lines: Vec<&str> = self.content.lines().collect();
                    if lines.is_empty() {
                        lines.push("");
                    }
                    if lines[0].starts_with('#') {
                        lines[0] = "";
                    }
                    let new_content = format!("# {}\n{}", self.title_buf, lines.join("\n"));
                    self.content = new_content;
                    self.dirty_since = Some(Instant::now());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                ui.add_space(14.0);
                let del = if self.confirm_delete { "确认删除" } else { "删除" };
                if ui.add_sized([48.0, 26.0], egui::Button::new(RichText::new(del).size(10.5).color(if self.confirm_delete { t.accent } else { t.on_surface_variant })).frame(false))
                    .on_hover_text("删除便签").clicked() {
                    if self.confirm_delete {
                        self.delete_current();
                    } else {
                        self.confirm_delete = true;
                    }
                }
                if ui.add_sized([36.0, 26.0], egui::Button::new(RichText::new("目录").size(10.5).color(t.on_surface_variant)).frame(false)).on_hover_text("打开笔记目录").clicked() {
                    let _ = Command::new("explorer").arg(notes_dir()).spawn();
                }
                let mode_txt = if self.read_mode { "编辑" } else { "阅读" };
                if ui.add_sized([36.0, 26.0], egui::Button::new(RichText::new(mode_txt).size(10.5).color(if self.read_mode { t.accent } else { t.on_surface_variant })).frame(false))
                    .on_hover_text(if self.read_mode { "回到编辑 (Ctrl+E)" } else { "阅读视图 (Ctrl+E)" }).clicked() {
                    self.read_mode = !self.read_mode;
                }
            });
        });
        child.add_space(6.0);
        child.horizontal(|ui| {
            for (i, th) in THEMES.iter().enumerate() {
                let c = th.bg;
                let sz = 14.0;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(sz + 6.0, sz + 6.0), Sense::click());
                let dot = Rect::from_center_size(rect.center(), Vec2::new(sz, sz));
                ui.painter().circle_filled(dot.center(), sz / 2.0, c);
                ui.painter().circle_stroke(dot.center(), sz / 2.0, Stroke::new(1.0, rgba(th.on_surface_variant, 90)));
                if i == self.color_idx {
                    ui.painter().circle_stroke(dot.center(), sz / 2.0 + 2.5, Stroke::new(1.2, t.accent));
                }
                if resp.on_hover_text(th.name).clicked() {
                    self.color_idx = i;
                    let path = self.current.clone();
                    let mut colors = load_colors();
                    colors.insert(path.clone(), i);
                    save_colors(&colors);
                    if let Some(n) = self.notes.iter_mut().find(|n| n.path == path) {
                        n.color = i;
                    }
                }
                ui.add_space(2.0);
            }
            ui.add_space(6.0);
            ui.label(RichText::new(t.name).size(9.5).color(t.date_text));
        });
        child.add_space(8.0);
        child.painter().line_segment(
            [pos2(child.min_rect().left(), child.min_rect().bottom()), pos2(content_rect.right(), child.min_rect().bottom())],
            Stroke::new(1.0, t.outline),
        );
        child.add_space(6.0);

        let body_rect = Rect::from_min_max(
            pos2(content_rect.left(), child.min_rect().bottom() + 6.0),
            pos2(content_rect.right(), content_rect.bottom()),
        );
        let mut body = ui.child_ui(body_rect, Layout::top_down(Align::LEFT), None);
        let mut ly = body_rect.top() + 30.0;
        while ly < body_rect.bottom() - 4.0 {
            body.painter().line_segment(
                [pos2(body_rect.left(), ly), pos2(body_rect.right(), ly)],
                Stroke::new(1.0, rgba(t.on_bg, 20)),
            );
            ly += 30.0;
        }
        let read_mode = self.read_mode;
        let mut content = self.content.clone();
        let mut clicked_row: Option<usize> = None;
        let mut changed = false;

        ScrollArea::vertical().show(&mut body, |ui| {
            let (origin, g) = if read_mode {
                let origin = ui.cursor().min;
                let g = md_galley(ctx, &content, body_rect.width(), 15.0, true, t);
                ui.label(g.clone());
                (origin, g)
            } else {
                let resp = ui.add(
                    TextEdit::multiline(&mut content)
                        .frame(false)
                        .margin(Margin::ZERO)
                        .text_color(t.on_bg)
                        .desired_width(body_rect.width())
                        .min_size(Vec2::new(body_rect.width(), body_rect.height()))
                        .layouter(&mut |u, text, wrap| md_galley(u.ctx(), text.as_str(), wrap, 15.0, true, t)),
                );
                if resp.changed() {
                    changed = true;
                }
                let g = md_galley(ctx, &content, body_rect.width(), 15.0, true, t);
                (resp.rect.min, g)
            };
            let lines: Vec<&str> = content.lines().collect();
            for (row, line) in lines.iter().enumerate() {
                if row >= g.rows.len() {
                    continue;
                }
                let r = g.rows[row].rect();
                if line.trim() == "---" {
                    let y = origin.y + r.center().y;
                    ui.painter().line_segment(
                        [pos2(origin.x, y), pos2(origin.x + body_rect.width() - 6.0, y)],
                        Stroke::new(1.1, rgba(t.on_surface_variant, 110)),
                    );
                    continue;
                }
                if read_mode {
                    continue;
                }
                let is_task = line.starts_with("- [ ] ") || line.starts_with("- [x] ");
                if !is_task {
                    continue;
                }
                let box_rect = Rect::from_min_size(
                    pos2(origin.x + r.min.x + 14.0, origin.y + r.min.y + (r.height() - 15.0) / 2.0),
                    Vec2::new(15.0, 15.0),
                );
                let checked = line.starts_with("- [x] ");
                let painter = ui.painter();
                let unchecked_fill = if t.is_dark { rgba(Color32::from_rgb(255, 255, 255), 18) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 150) };
                painter.rect_filled(
                    box_rect,
                    CornerRadius::same(3),
                    if checked { t.primary } else { unchecked_fill },
                );
                painter.rect_stroke(box_rect, CornerRadius::same(3), Stroke::new(1.3, t.primary), StrokeKind::Inside);
                if checked {
                    painter.text(box_rect.center(), egui::Align2::CENTER_CENTER, "√", FontId::proportional(11.0), t.on_primary);
                }
                if ui.interact(box_rect, Id::new(("task", row)), Sense::click()).clicked() {
                    clicked_row = Some(row);
                }
            }
        });
        if changed {
            self.content = content;
            self.title_buf = first_line_md(&self.content);
            self.dirty_since = Some(Instant::now());
        }
        if let Some(row) = clicked_row {
            self.toggle_task_line(row);
        }

        // 底栏
        let foot = Rect::from_min_max(pos2(paper.left() + 44.0, paper.bottom() - 34.0), pos2(paper.right() - 44.0, paper.bottom() - 8.0));
        let paint = ui.painter();
        paint.line_segment([foot.left_top(), foot.right_top()], Stroke::new(1.0, t.outline));
        let saving = self.dirty_since.is_some();
        paint.circle_filled(pos2(foot.left() + 4.0, foot.center().y), 3.0, if saving { t.primary } else { t.secondary });
        paint.text(
            pos2(foot.left() + 14.0, foot.center().y),
            egui::Align2::LEFT_CENTER,
            if saving { "保存中…" } else { "已保存 · 直接编辑 .md 文件" },
            FontId::proportional(10.0),
            t.date_text,
        );
        paint.text(
            pos2(foot.right(), foot.center().y),
            egui::Align2::RIGHT_CENTER,
            "Ctrl+N 新建   Ctrl+K 搜索   Ctrl+E 阅读   Ctrl+S 保存",
            FontId::proportional(10.0),
            t.date_text,
        );
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // 背景桌面
        let t = self.theme();
        let screen = ctx.screen_rect();
        let bg = ctx.layer_painter(LayerId::background());
        bg.rect_filled(screen, CornerRadius::ZERO, t.desk);
        if let Some(ref tex) = self.desk_noise {
            bg.image(
                tex.id(),
                screen,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(screen.width() / 128.0, screen.height() / 128.0)),
                Color32::from_white_alpha(22),
            );
        }

        // 快捷键
        if ctx.input(|i| i.key_pressed(egui::Key::S) && i.modifiers.ctrl) {
            self.save_now();
            self.notify("已保存到 md 文件");
        }
        if ctx.input(|i| i.key_pressed(egui::Key::N) && i.modifiers.ctrl) {
            let folder = if self.tab == "all" { "灵感速记".to_string() } else { self.tab.clone() };
            self.create(&folder, "未命名便签", None);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::E) && i.modifiers.ctrl) {
            self.read_mode = !self.read_mode;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::K) && i.modifiers.ctrl) {
            ctx.memory_mut(|m| m.request_focus(Id::new("search_box")));
        }

        // 自动保存（450ms 防抖）
        if let Some(due) = self.dirty_since {
            if due.elapsed().as_millis() >= 450 {
                self.save_now();
            }
        }
        if self.confirm_delete && self.last_saved.elapsed().as_secs() >= 4 {
            self.confirm_delete = false;
        }

        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let full = ui.available_rect_before_wrap();
            let side_rect = Rect::from_min_max(full.min, pos2(full.left() + 286.0, full.bottom()));
            let stage_rect = Rect::from_min_max(pos2(full.left() + 286.0, full.top()), full.max);
            let mut side_ui = ui.child_ui(side_rect, Layout::top_down(Align::LEFT), None);
            let mut stage_ui = ui.child_ui(stage_rect, Layout::top_down(Align::LEFT), None);
            self.render_sidebar(ctx, &mut side_ui);
            self.render_stage(ctx, &mut stage_ui);
        });

        // 右下角新建按钮
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("fab"))
            .fixed_pos(pos2(screen.right() - 60.0, screen.bottom() - 58.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let btn = egui::Button::new(
                    RichText::new("+").size(25.0).color(t.on_primary),
                )
                .fill(t.primary)
                .stroke(Stroke::NONE)
                .rounding(CornerRadius::same(22))
                .min_size(Vec2::new(44.0, 44.0));
                if ui.add(btn).clicked() {
                    let folder = if self.tab == "all" { "灵感速记".to_string() } else { self.tab.clone() };
                    self.create(&folder, "未命名便签", None);
                }
            });

        // 提示条
        if let Some((msg, at)) = &self.toast {
            if at.elapsed().as_millis() < 2200 {
                let r = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 32.0), Vec2::new(180.0, 32.0));
                ctx.layer_painter(LayerId::new(egui::Order::Foreground, Id::new("toast")))
                    .rect_filled(r, CornerRadius::same(5), rgba(t.on_bg, 238));
                ctx.layer_painter(LayerId::new(egui::Order::Foreground, Id::new("toast")))
                    .text(r.center(), egui::Align2::CENTER_CENTER, msg, FontId::proportional(11.5), t.bg);
            } else {
                self.toast = None;
            }
        }
    }
}

// 仅用于无干扰截图验证：ZHIQIAN_TEST_THEME=0..4 启动时强制主题且不抢焦点
fn test_theme() -> Option<usize> {
    std::env::var("ZHIQIAN_TEST_THEME").ok().and_then(|s| s.trim().parse::<usize>().ok())
}

fn main() -> eframe::Result {
    init_dir();
    let options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1220.0, 800.0])
            .with_min_inner_size([860.0, 560.0])
            .with_decorations(false)
            .with_active(test_theme().is_none())
            .with_window_level(WindowLevel::Normal),
        ..Default::default()
    };
    eframe::run_native(
        "纸签",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)) as Box<dyn eframe::App>)),
    )
}
