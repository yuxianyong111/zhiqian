#![cfg_attr(not(test), windows_subsystem = "windows")]

mod clock;
mod diff;
mod single_instance;
mod storage;

use diff::{changed_count, diff_lines, DiffKind, DiffLine};
use eframe::egui;
use egui::{
    text::{LayoutJob, TextFormat},
    Align, Align2, CentralPanel, Color32, Context, CornerRadius, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Galley, Id, LayerId, Layout, Margin, Order, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextureHandle, TextureOptions,
    TextureWrapMode, Ui, Vec2, ViewportCommand, WindowLevel,
};
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use storage::{
    count_tasks, display_title, folder_of, set_title_in_content, stem_of, toggle_task_in_content,
    ExternalState, HistoryEntry, Note, Settings, Storage, TrashEntry,
};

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

/// Push the current palette into egui's own visuals so widgets, dialogs and
/// especially text-selection highlights stay readable in every theme.
fn apply_visuals(ctx: &Context, t: &Theme) {
    let mut v = if t.is_dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = t.bg;
    v.window_fill = t.surface;
    v.window_stroke = Stroke::new(1.0, t.outline);
    v.window_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = t.bg;
    v.faint_bg_color = t.surface_variant;
    v.hyperlink_color = t.accent;
    // 选中文字：用主色的浅透明底 + 原文字色，避免 egui 默认深青底配深色字看不清
    v.selection.bg_fill = if t.is_dark { rgba(t.primary, 90) } else { rgba(t.primary, 120) };
    v.selection.stroke = Stroke::new(1.0, t.accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.surface;
    w.noninteractive.weak_bg_fill = t.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, t.outline);
    w.noninteractive.fg_stroke = Stroke::new(1.0, t.on_bg);
    for (widget, fill, stroke) in [
        (&mut w.inactive, t.surface_variant, t.outline),
        (&mut w.hovered, rgba(t.primary, 46), t.accent),
        (&mut w.active, rgba(t.primary, 80), t.accent),
        (&mut w.open, rgba(t.primary, 46), t.accent),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, stroke);
        widget.fg_stroke = Stroke::new(1.0, t.on_bg);
    }
    ctx.set_visuals(v);
}

fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

fn setup_fonts(ctx: &Context) {
    ctx.set_fonts(build_fonts());
}

fn build_fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let load = |p: &str| fs::read(p).ok().map(FontData::from_owned);
    if let Some(d) = load("C:/Windows/Fonts/simkai.ttf") {
        fonts.font_data.insert("kai".into(), Arc::new(d));
        fonts.families.insert(FontFamily::Name("kai".into()), vec!["kai".into(), "yahei".into()]);
    }
    let mut has_yahei = false;
    if let Some(d) = load("C:/Windows/Fonts/msyh.ttc").or_else(|| load("C:/Windows/Fonts/simhei.ttf")) {
        fonts.font_data.insert("yahei".into(), Arc::new(d));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "yahei".into());
        has_yahei = true;
    }
    let mono = fonts.families.get_mut(&FontFamily::Monospace).unwrap();
    if let Some(d) = load("C:/Windows/Fonts/consola.ttf") {
        fonts.font_data.insert("consola".into(), Arc::new(d));
        mono.insert(0, "consola".into());
    }
    // 等宽字体不含中文字形：把雅黑挂到等宽字体族的末尾兜底，避免差异预览中的中文变成方框
    if has_yahei {
        mono.push("yahei".into());
    }
    fonts
}

/// 等宽字体族必须挂上中文字体兜底，否则差异预览/行内代码里的中文会显示成方框。
#[cfg(test)]
#[test]
fn monospace_family_has_cjk_fallback() {
    let fonts = build_fonts();
    if fonts.font_data.contains_key("yahei") {
        let mono = fonts.families.get(&FontFamily::Monospace).expect("monospace family");
        assert_eq!(mono.last().map(String::as_str), Some("yahei"));
    }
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

fn push_inline(job: &mut LayoutJob, s: &str, fmt: TextFormat, base: FontId, mono: FontId, t: &Theme) {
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

/// An external change that collides with unsaved editor content. While this is
/// present, autosave is paused and the editor is blocked by a modal dialog.
#[derive(Clone, Debug)]
struct Conflict {
    path: String,
    /// `None` means the file disappeared from disk.
    disk_content: Option<String>,
}

#[derive(Clone, Debug)]
struct RenameDialog {
    path: String,
    buf: String,
    error: Option<String>,
    focus: bool,
}

struct App {
    storage: Storage,
    notes: Vec<Note>,
    current: String,
    content: String,
    title_buf: String,
    search: String,
    read_mode: bool,
    pinned: bool,
    dirty_since: Option<Instant>,
    last_save_attempt: Instant,
    last_poll: Instant,
    last_error: Option<String>,
    toast: Option<(String, Instant)>,
    noise: Option<TextureHandle>,
    desk_noise: Option<TextureHandle>,
    theme_idx: usize,
    confirm_delete_until: Option<Instant>,
    conflict: Option<Conflict>,
    history_open: bool,
    history_entries: Vec<HistoryEntry>,
    history_selected: Option<String>,
    history_diff: Vec<DiffLine>,
    history_error: Option<String>,
    undo_delete: Option<(TrashEntry, Instant)>,
    settings_open: bool,
    rename: Option<RenameDialog>,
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
    if out.is_empty() {
        "点开开始写…".into()
    } else {
        out.chars().take(34).collect()
    }
}

impl App {
    fn new(ctx: &Context) -> Self {
        Self::from_storage(ctx, Storage::for_user())
    }

    fn from_storage(ctx: &Context, storage: Storage) -> Self {
        setup_fonts(ctx);
        let mut init_error = None;
        if let Err(e) = storage.initialize() {
            init_error = Some(format!("初始化失败：{}", e));
        }
        let noise = make_noise_texture(ctx, "paper_noise", 9871, 14);
        let desk_noise = make_noise_texture(ctx, "desk_noise", 12345, 20);
        let colors = storage.load_colors();
        let notes = storage.list_notes(&colors);
        let settings = storage.load_settings();
        let initial = notes.first().cloned();
        let mut current = String::new();
        let mut content = String::new();
        let mut title_buf = String::new();
        let mut theme_idx = settings.theme.min(THEMES.len() - 1);
        if let Some(n) = initial {
            current = n.path.clone();
            content = n.content.clone();
            title_buf = display_title(&content, &stem_of(&current));
        }
        if let Some(t) = test_theme().filter(|i| *i < THEMES.len()) {
            theme_idx = t;
        }
        let now = Instant::now();
        let mut app = Self {
            storage,
            notes,
            current,
            content,
            title_buf,
            search: String::new(),
            read_mode: false,
            pinned: false,
            dirty_since: None,
            last_save_attempt: now,
            last_poll: now,
            last_error: None,
            toast: None,
            noise: Some(noise),
            desk_noise: Some(desk_noise),
            theme_idx,
            confirm_delete_until: None,
            conflict: None,
            history_open: false,
            history_entries: Vec::new(),
            history_selected: None,
            history_diff: Vec::new(),
            history_error: None,
            undo_delete: None,
            settings_open: false,
            rename: None,
        };
        if let Some(err) = init_error {
            app.last_error = Some(err.clone());
            app.notify(err);
        }
        app
    }

    fn theme(&self) -> &'static Theme {
        theme_at(self.theme_idx)
    }

    fn current_note(&self) -> Option<&Note> {
        self.notes.iter().find(|n| n.path == self.current)
    }

    fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn mark_dirty(&mut self) {
        self.dirty_since = Some(Instant::now());
        self.last_save_attempt = Instant::now();
        self.confirm_delete_until = None;
    }

    fn close_history(&mut self) {
        self.history_open = false;
        self.history_entries.clear();
        self.history_selected = None;
        self.history_diff.clear();
        self.history_error = None;
    }

    fn open_folder(&self) {
        let _ = Command::new("explorer").arg(self.storage.root()).spawn();
    }

    /// Load a note from the in-memory list without touching the disk.
    fn activate_note(&mut self, n: &Note) {
        self.current = n.path.clone();
        self.content = n.content.clone();
        self.title_buf = display_title(&n.content, &stem_of(&n.path));
        self.read_mode = false;
        self.dirty_since = None;
        self.confirm_delete_until = None;
        self.last_save_attempt = Instant::now();
        self.close_history();
    }

    fn open(&mut self, path: &str) {
        if path == self.current {
            return;
        }
        if self.conflict.is_some() || self.dirty_since.is_some() {
            if self.flush_current().is_err() {
                if self.conflict.is_some() {
                    self.notify("检测到外部修改，已留在当前便签");
                } else {
                    self.notify("保存失败，已留在当前便签");
                }
                return;
            }
        }
        if let Some(n) = self.notes.iter().find(|n| n.path == path).cloned() {
            self.activate_note(&n);
            self.last_error = None;
        }
    }

    fn apply_saved_draft(&mut self, path: &str, draft: &str, updated_at: u64) {
        let title = display_title(draft, &stem_of(path));
        let sig = self.storage.file_signature(path);
        if let Some(n) = self.notes.iter_mut().find(|n| n.path == path) {
            n.content = draft.to_string();
            n.name = title;
            n.updated_at = updated_at;
            if let Some(sig) = sig {
                n.disk_sig = sig;
            }
        }
    }

    /// Copy a fresh disk version into both the note list and (if it is the
    /// current note) the editor buffers.
    fn apply_disk_note(&mut self, fresh: &Note) {
        let title = display_title(&fresh.content, &stem_of(&fresh.path));
        if let Some(n) = self.notes.iter_mut().find(|n| n.path == fresh.path) {
            n.content = fresh.content.clone();
            n.name = title.clone();
            n.updated_at = fresh.updated_at;
            n.disk_sig = fresh.disk_sig;
            n.color = fresh.color;
        }
        if fresh.path == self.current {
            self.content = fresh.content.clone();
            self.title_buf = title;
        }
    }

    fn begin_conflict(&mut self, disk_content: Option<String>) {
        if self.current.is_empty() || self.current_note().is_none() {
            return;
        }
        self.close_history();
        self.conflict = Some(Conflict { path: self.current.clone(), disk_content });
    }

    /// Persist the current editor content, refusing to overwrite external
    /// changes. On any failure the dirty flag is kept so nothing is reported as
    /// saved when it is not.
    fn flush_current(&mut self) -> Result<(), String> {
        if self.current_note().is_none() {
            return Ok(());
        }
        if self.conflict.is_some() {
            return Err("存在外部修改冲突，请先处理".into());
        }
        if self.dirty_since.is_none() {
            self.last_error = None;
            return Ok(());
        }
        let path = self.current.clone();
        let baseline = self.current_note().map(|n| n.content.clone()).unwrap_or_default();
        match self.storage.check_external(&path, &baseline) {
            ExternalState::Current => {}
            ExternalState::Changed(disk) => {
                self.begin_conflict(Some(disk));
                return Err("文件被其他程序修改，请先处理冲突".into());
            }
            ExternalState::Missing => {
                self.begin_conflict(None);
                return Err("文件已被外部删除，请先处理冲突".into());
            }
            ExternalState::Unreadable(msg) => {
                let text = format!("无法检查文件状态：{}", msg);
                self.last_error = Some(text.clone());
                self.last_save_attempt = Instant::now();
                return Err(text);
            }
        }

        let draft = self.content.clone();
        match self.storage.save_note(&path, &draft) {
            Ok(outcome) => {
                self.apply_saved_draft(&path, &draft, outcome.updated_at);
                self.dirty_since = None;
                self.last_error = None;
                self.last_save_attempt = Instant::now();
                Ok(())
            }
            Err(e) => {
                let text = format!("保存失败：{}", e);
                self.last_error = Some(cut(&text, 70));
                self.last_save_attempt = Instant::now();
                Err(text)
            }
        }
    }

    fn save_now_explicit(&mut self) {
        if self.conflict.is_some() {
            self.notify("请先处理版本冲突");
            return;
        }
        if self.current_note().is_none() {
            self.notify("请先新建一张便签");
            return;
        }
        let was_dirty = self.dirty_since.is_some();
        match self.flush_current() {
            Ok(()) => {
                if was_dirty {
                    self.notify("已保存到 md 文件");
                } else {
                    self.notify("当前没有需要保存的修改");
                }
            }
            Err(_) => {
                if self.conflict.is_some() {
                    self.notify("检测到外部修改，请先处理冲突");
                } else if let Some(err) = self.last_error.clone() {
                    self.notify(err);
                }
            }
        }
    }

    fn try_close(&mut self, ctx: &Context) {
        match self.flush_current() {
            Ok(()) => ctx.send_viewport_cmd(ViewportCommand::Close),
            Err(_) => {
                if self.conflict.is_some() {
                    self.notify("请先处理版本冲突再关闭");
                } else if let Some(err) = self.last_error.clone() {
                    self.notify(format!("保存失败，未关闭：{}", cut(&err, 32)));
                } else {
                    self.notify("保存失败，未关闭");
                }
            }
        }
    }

    fn create(&mut self, title: &str, content: Option<String>) {
        if self.conflict.is_some() || self.dirty_since.is_some() {
            if self.flush_current().is_err() {
                self.notify("当前便签尚未安全保存，未新建");
                return;
            }
        }
        let body = content.unwrap_or_else(|| format!("# {}\n\n", title));
        match self.storage.create_note("", title, &body) {
            Ok(n) => {
                self.notes.insert(0, n.clone());
                self.activate_note(&n);
                self.last_error = None;
                self.notify("已新建便签");
            }
            Err(e) => {
                self.notify(format!("新建失败：{}", cut(&e.to_string(), 46)));
            }
        }
    }

    fn delete_current(&mut self) {
        self.confirm_delete_until = None;
        if self.current.is_empty() || self.current_note().is_none() {
            return;
        }
        if self.conflict.is_some() || self.dirty_since.is_some() {
            if self.flush_current().is_err() {
                self.notify("当前便签尚未安全保存，未删除");
                return;
            }
        }
        let path = self.current.clone();
        match self.storage.delete_note(&path) {
            Ok(entry) => {
                self.notes.retain(|n| n.path != path);
                self.undo_delete = Some((entry, Instant::now()));
                self.conflict = None;
                self.close_history();
                if let Some(next) = self.notes.first().cloned() {
                    self.activate_note(&next);
                } else {
                    self.current.clear();
                    self.content.clear();
                    self.title_buf.clear();
                    self.dirty_since = None;
                    self.read_mode = false;
                }
                self.last_error = None;
                self.notify("已移到回收站，可撤销");
            }
            Err(e) => {
                self.notify(format!("删除失败：{}", cut(&e.to_string(), 40)));
            }
        }
    }

    fn undo_delete_last(&mut self) {
        let Some((entry, _at)) = self.undo_delete.take() else {
            return;
        };
        match self.storage.restore_trash(&entry.id) {
            Ok(rel) => {
                let colors = self.storage.load_colors();
                if let Some(n) = self.storage.read_note(&rel, &colors) {
                    if !self.notes.iter().any(|x| x.path == n.path) {
                        self.notes.insert(0, n.clone());
                    }
                    if self.current.is_empty() || self.current_note().is_none() {
                        self.activate_note(&n);
                    }
                }
                self.notify("已恢复便签");
            }
            Err(e) => {
                self.notify(format!("撤销失败：{}", cut(&e.to_string(), 36)));
            }
        }
    }

    /// Persist the app-wide theme and apply it immediately.
    fn set_theme(&mut self, i: usize) {
        if i >= THEMES.len() {
            return;
        }
        self.theme_idx = i;
        if let Err(e) = self.storage.save_settings(&Settings { theme: i }) {
            self.notify(format!("主题保存失败：{}", cut(&e.to_string(), 32)));
        }
    }

    // ---------- rename ----------

    fn begin_rename(&mut self, path: &str) {
        let Some(note) = self.notes.iter().find(|n| n.path == path) else {
            return;
        };
        let path_owned = note.path.clone();
        let title = if path_owned == self.current {
            display_title(&self.content, &stem_of(&path_owned))
        } else {
            note.name.clone()
        };
        self.close_history();
        self.rename = Some(RenameDialog {
            path: path_owned,
            buf: title,
            error: None,
            focus: true,
        });
    }

    fn apply_renamed_note(&mut self, old_path: &str, new_rel: &str, new_title: &str) {
        let mut updated: Option<Note> = None;
        if self.current == old_path {
            self.current = new_rel.to_string();
            updated = self.storage.read_note(new_rel, &self.storage.load_colors());
            if let Some(n) = &updated {
                self.content = n.content.clone();
                self.title_buf = display_title(&n.content, &stem_of(&n.path));
            } else {
                self.title_buf = new_title.to_string();
            }
            self.dirty_since = None;
            self.confirm_delete_until = None;
            self.last_error = None;
            self.close_history();
        }
        if let Some(n) = updated {
            if let Some(slot) = self.notes.iter_mut().find(|x| x.path == old_path) {
                *slot = n;
            }
        } else {
            let fresh = self.storage.read_note(new_rel, &self.storage.load_colors());
            if let Some(n) = fresh {
                if let Some(slot) = self.notes.iter_mut().find(|x| x.path == old_path) {
                    *slot = n;
                }
            }
        }
    }

    fn confirm_rename(&mut self) {
        let Some(dialog) = self.rename.clone() else {
            return;
        };
        let old_path = dialog.path.clone();
        let raw = dialog.buf.trim().to_string();
        if raw.is_empty() {
            if let Some(d) = self.rename.as_mut() {
                d.error = Some("名称不能为空".into());
            }
            return;
        }
        let is_current = old_path == self.current;
        if is_current && (self.dirty_since.is_some() || self.conflict.is_some()) {
            if self.flush_current().is_err() {
                let msg = if self.conflict.is_some() {
                    "存在版本冲突，请先处理后再重命名".to_string()
                } else {
                    "当前修改保存失败，未重命名".to_string()
                };
                if let Some(d) = self.rename.as_mut() {
                    d.error = Some(msg);
                }
                return;
            }
        }
        match self.storage.rename_note(&old_path, &raw) {
            Ok(new_rel) => {
                self.apply_renamed_note(&old_path, &new_rel, &raw);
                self.rename = None;
                self.last_error = None;
                self.notify("已重命名");
            }
            Err(e) => {
                if let Some(d) = self.rename.as_mut() {
                    d.error = Some(cut(&e.to_string(), 60));
                }
            }
        }
    }

    // ---------- context menu actions ----------

    fn delete_note_by_path(&mut self, path: &str) {
        if path == self.current {
            self.delete_current();
            return;
        }
        if self.conflict.is_some() || self.dirty_since.is_some() {
            if self.flush_current().is_err() {
                self.notify("当前便签尚未安全保存，未删除");
                return;
            }
        }
        match self.storage.delete_note(path) {
            Ok(entry) => {
                self.notes.retain(|n| n.path != path);
                if self.rename.as_ref().map(|r| r.path == path).unwrap_or(false) {
                    self.rename = None;
                }
                self.undo_delete = Some((entry, Instant::now()));
                self.notify("已移到回收站，可撤销");
            }
            Err(e) => {
                self.notify(format!("删除失败：{}", cut(&e.to_string(), 40)));
            }
        }
    }

    // ---------- external change polling ----------

    fn poll_external(&mut self) {
        let colors = self.storage.load_colors();
        let disk_notes = self.storage.list_notes(&colors);
        let current = self.current.clone();
        let mut next_notes: Vec<Note> = Vec::with_capacity(disk_notes.len().max(self.notes.len()));
        let mut reloaded_current = false;
        let mut new_conflict: Option<Conflict> = None;
        let mut current_matches_baseline = false;

        for d in disk_notes {
            if d.path == current {
                let Some(existing) = self.notes.iter().find(|n| n.path == current).cloned() else {
                    next_notes.push(d);
                    continue;
                };
                if d.content == existing.content {
                    current_matches_baseline = true;
                    let mut merged = existing;
                    merged.updated_at = d.updated_at;
                    merged.disk_sig = d.disk_sig;
                    merged.color = d.color;
                    next_notes.push(merged);
                } else if self.dirty_since.is_some() {
                    new_conflict = Some(Conflict {
                        path: current.clone(),
                        disk_content: Some(d.content.clone()),
                    });
                    let mut keep = existing;
                    keep.disk_sig = d.disk_sig;
                    next_notes.push(keep);
                } else {
                    self.content = d.content.clone();
                    self.title_buf = display_title(&d.content, &stem_of(&d.path));
                    self.dirty_since = None;
                    self.confirm_delete_until = None;
                    reloaded_current = true;
                    next_notes.push(d);
                }
            } else {
                next_notes.push(d);
            }
        }

        if !current.is_empty() && !next_notes.iter().any(|n| n.path == current) {
            if self.dirty_since.is_some() {
                new_conflict = Some(Conflict { path: current.clone(), disk_content: None });
                if let Some(existing) = self.notes.iter().find(|n| n.path == current) {
                    next_notes.push(existing.clone());
                }
            } else {
                self.notes = next_notes;
                let next = self.notes.first().cloned();
                if let Some(n) = next {
                    self.activate_note(&n);
                } else {
                    self.current.clear();
                    self.content.clear();
                    self.title_buf.clear();
                    self.dirty_since = None;
                    self.read_mode = false;
                }
                self.close_history();
                self.notify("当前便签已被外部删除");
                return;
            }
        }

        if let Some(c) = new_conflict {
            let switching = self
                .conflict
                .as_ref()
                .map(|old| old.path != c.path || old.disk_content.is_some() != c.disk_content.is_some())
                .unwrap_or(true);
            if switching {
                self.close_history();
            }
            self.conflict = Some(c);
        } else if current_matches_baseline && self.dirty_since.is_some() {
            if self.conflict.as_ref().map(|c| c.path.as_str()) == Some(current.as_str()) {
                self.conflict = None;
                self.notify("外部文件已恢复，继续自动保存");
            }
        }
        self.notes = next_notes;

        if reloaded_current {
            self.notify("已同步外部修改");
            if self.history_open {
                self.reload_history();
            }
        }
    }

    // ---------- version history ----------

    fn open_history(&mut self) {
        if self.current.is_empty() || self.current_note().is_none() {
            self.notify("还没有便签");
            return;
        }
        if self.conflict.is_some() {
            self.notify("请先处理版本冲突");
            return;
        }
        if self.dirty_since.is_some() && self.flush_current().is_err() {
            self.notify("当前修改未能保存，暂无法打开历史");
            return;
        }
        self.history_selected = None;
        self.history_open = true;
        self.reload_history();
    }

    fn reload_history(&mut self) {
        match self.storage.list_history(&self.current) {
            Ok(entries) => {
                let keep = self
                    .history_selected
                    .clone()
                    .filter(|name| entries.iter().any(|e| &e.name == name));
                let selected = keep.or_else(|| entries.first().map(|e| e.name.clone()));
                self.history_entries = entries;
                self.history_error = None;
                self.select_history(selected);
            }
            Err(e) => {
                self.history_entries.clear();
                self.history_selected = None;
                self.history_diff.clear();
                self.history_error = Some(e.to_string());
            }
        }
    }

    fn select_history(&mut self, name: Option<String>) {
        self.history_selected = name.clone();
        self.history_diff.clear();
        self.history_error = None;
        let Some(name) = name else { return };
        match self.storage.read_history(&self.current, &name) {
            Ok(old) => {
                self.history_diff = diff_lines(&old, &self.content);
            }
            Err(e) => {
                self.history_error = Some(e.to_string());
            }
        }
    }

    fn restore_selected_history(&mut self) {
        let Some(name) = self.history_selected.clone() else {
            return;
        };
        let path = self.current.clone();
        let snapshot = match self.storage.read_history(&path, &name) {
            Ok(s) => s,
            Err(e) => {
                self.history_error = Some(e.to_string());
                return;
            }
        };
        if self.dirty_since.is_some() && self.flush_current().is_err() {
            self.notify("当前修改未能保存，未恢复历史版本");
            return;
        }
        let title = display_title(&snapshot, &stem_of(&path));
        match self.storage.save_note(&path, &snapshot) {
            Ok(outcome) => {
                self.content = snapshot.clone();
                self.title_buf = title.clone();
                self.dirty_since = None;
                self.last_error = None;
                self.last_save_attempt = Instant::now();
                self.confirm_delete_until = None;
                let sig = self.storage.file_signature(&path);
                if let Some(n) = self.notes.iter_mut().find(|n| n.path == path) {
                    n.content = snapshot;
                    n.name = title;
                    n.updated_at = outcome.updated_at;
                    if let Some(sig) = sig {
                        n.disk_sig = sig;
                    }
                }
                self.notify("已恢复所选版本，恢复前内容已存入历史");
                self.history_selected = None;
                self.reload_history();
            }
            Err(e) => {
                self.history_error = Some(e.to_string());
                self.notify(format!("恢复历史版本失败：{}", cut(&e.to_string(), 32)));
            }
        }
    }

    // ---------- conflict resolution ----------

    fn resolve_conflict_keep_draft(&mut self) {
        let Some(conflict) = self.conflict.clone() else {
            return;
        };
        let path = conflict.path.clone();
        if path != self.current {
            self.conflict = None;
            return;
        }
        let draft = self.content.clone();
        match self.storage.save_note(&path, &draft) {
            Ok(outcome) => {
                self.apply_saved_draft(&path, &draft, outcome.updated_at);
                self.dirty_since = None;
                self.conflict = None;
                self.last_error = None;
                self.last_save_attempt = Instant::now();
                if conflict.disk_content.is_some() {
                    self.notify("已用草稿覆盖，磁盘旧版已存入历史");
                } else {
                    self.notify("已用草稿恢复原文件");
                }
            }
            Err(e) => {
                let msg = format!("保存失败：{}", cut(&e.to_string(), 58));
                self.last_error = Some(msg.clone());
                self.notify(msg);
            }
        }
    }

    fn resolve_conflict_use_disk(&mut self) {
        let Some(conflict) = self.conflict.clone() else {
            return;
        };
        let path = conflict.path.clone();
        if path != self.current {
            self.conflict = None;
            return;
        }
        if conflict.disk_content.is_some() {
            let colors = self.storage.load_colors();
            if let Some(fresh) = self.storage.read_note(&path, &colors) {
                self.apply_disk_note(&fresh);
                self.dirty_since = None;
                self.conflict = None;
                self.last_error = None;
                self.confirm_delete_until = None;
                self.notify("已采用磁盘版本");
            } else if !self.storage.safe_path(&path).map(|p| p.exists()).unwrap_or(false) {
                self.conflict = Some(Conflict { path, disk_content: None });
                self.notify("磁盘文件已被删除，请选择另存副本或恢复原文件");
            } else {
                self.notify("读取磁盘版本失败，请重试");
            }
        } else {
            self.notes.retain(|n| n.path != path);
            self.conflict = None;
            self.dirty_since = None;
            self.last_error = None;
            self.confirm_delete_until = None;
            if let Some(next) = self.notes.first().cloned() {
                self.activate_note(&next);
            } else {
                self.current.clear();
                self.content.clear();
                self.title_buf.clear();
                self.read_mode = false;
            }
            self.notify("已放弃草稿");
        }
    }

    fn resolve_conflict_save_copy(&mut self) {
        let Some(conflict) = self.conflict.clone() else {
            return;
        };
        let path = conflict.path.clone();
        let draft = self.content.clone();
        let folder = folder_of(&path);
        let base_title = display_title(&draft, &stem_of(&path));
        let copy_title = format!("{} 冲突副本 {}", base_title, clock::stamp_now());
        match self.storage.create_note(&folder, &copy_title, &draft) {
            Ok(copy_note) => {
                self.notes.insert(0, copy_note.clone());
                self.dirty_since = None;
                self.conflict = None;
                self.last_error = None;
                self.confirm_delete_until = None;
                self.last_save_attempt = Instant::now();
                if conflict.disk_content.is_some() {
                    let colors = self.storage.load_colors();
                    if let Some(fresh) = self.storage.read_note(&path, &colors) {
                        self.apply_disk_note(&fresh);
                        self.notify(format!(
                            "已另存冲突副本「{}」，当前载入磁盘版本",
                            cut(&copy_title, 22)
                        ));
                    } else {
                        self.activate_note(&copy_note);
                        self.notify(format!("已另存冲突副本「{}」", cut(&copy_title, 22)));
                    }
                } else {
                    self.notes.retain(|n| n.path != path);
                    self.activate_note(&copy_note);
                    self.notify(format!("已另存冲突副本「{}」", cut(&copy_title, 22)));
                }
            }
            Err(e) => {
                let msg = format!("另存副本失败：{}", cut(&e.to_string(), 54));
                self.last_error = Some(msg.clone());
                self.notify(msg);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum WinGlyph {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Paint a Windows-style caption button flush against the top-right corner and
/// return whether it was clicked.
fn win_btn_paint(ui: &Ui, rect: Rect, resp: &egui::Response, t: &Theme, glyph: WinGlyph) -> bool {
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let is_close = matches!(glyph, WinGlyph::Close);
    let bg = if is_close {
        if pressed {
            Color32::from_rgb(176, 28, 38)
        } else if hovered {
            Color32::from_rgb(232, 17, 35)
        } else {
            Color32::TRANSPARENT
        }
    } else if pressed {
        rgba(t.on_bg, 32)
    } else if hovered {
        rgba(t.on_bg, 16)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::ZERO, bg);
    }
    let fg = if is_close && (hovered || pressed) {
        Color32::WHITE
    } else if hovered {
        t.on_bg
    } else {
        t.on_surface_variant
    };
    let c = rect.center();
    let stroke = Stroke::new(1.1, fg);
    match glyph {
        WinGlyph::Minimize => {
            painter.line_segment([pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)], stroke);
        }
        WinGlyph::Maximize => {
            painter.rect_stroke(
                Rect::from_center_size(c, Vec2::new(10.0, 10.0)),
                CornerRadius::ZERO,
                stroke,
                StrokeKind::Middle,
            );
        }
        WinGlyph::Restore => {
            let back = Rect::from_min_size(pos2(c.x - 3.5, c.y - 5.5), Vec2::new(8.0, 8.0));
            let front = Rect::from_min_size(pos2(c.x - 5.5, c.y - 2.5), Vec2::new(8.0, 8.0));
            painter.rect_stroke(back, CornerRadius::ZERO, stroke, StrokeKind::Middle);
            painter.rect_stroke(front, CornerRadius::ZERO, stroke, StrokeKind::Middle);
        }
        WinGlyph::Close => {
            painter.line_segment([pos2(c.x - 5.0, c.y - 5.0), pos2(c.x + 5.0, c.y + 5.0)], stroke);
            painter.line_segment([pos2(c.x - 5.0, c.y + 5.0), pos2(c.x + 5.0, c.y - 5.0)], stroke);
        }
    }
    resp.clicked()
}

/// Custom primary button: a vector plus icon and the label are centered as one
/// group, so the plus is always aligned with the text (no font baseline drift).
fn new_note_button(ui: &mut Ui, width: f32, height: f32, label: &str, t: &Theme) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if resp.is_pointer_button_down_on() {
        t.primary.gamma_multiply(0.90)
    } else if resp.hovered() {
        t.primary.gamma_multiply(1.06)
    } else {
        t.primary
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    let galley = painter.layout_no_wrap(label.to_string(), FontId::proportional(12.5), t.on_primary);
    let icon_w = 11.0;
    let gap = 7.0;
    let total = icon_w + gap + galley.size().x;
    let left = rect.center().x - total / 2.0;
    let cy = rect.center().y;
    let plus_c = pos2(left + icon_w / 2.0, cy);
    let r = 5.0;
    painter.line_segment(
        [pos2(plus_c.x - r, plus_c.y), pos2(plus_c.x + r, plus_c.y)],
        Stroke::new(1.8, t.on_primary),
    );
    painter.line_segment(
        [pos2(plus_c.x, plus_c.y - r), pos2(plus_c.x, plus_c.y + r)],
        Stroke::new(1.8, t.on_primary),
    );
    painter.galley(pos2(left + icon_w + gap, cy - galley.size().y / 2.0), galley, t.on_primary);
    resp.clicked()
}

impl App {
    fn render_sidebar(&mut self, _ctx: &Context, ui: &mut Ui) {
        let width = ui.available_width();
        let t = self.theme();
        ui.painter().rect_filled(ui.available_rect_before_wrap(), CornerRadius::ZERO, t.surface_variant);
        ui.painter().line_segment(
            [pos2(width - 1.0, 0.0), pos2(width - 1.0, ui.available_height())],
            Stroke::new(1.0, t.outline),
        );

        ui.add_space(9.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label(RichText::new("纸签").font(kai(21.0)).color(t.on_bg));
            ui.label(RichText::new("·").color(t.accent).size(15.0));
            ui.label(RichText::new(clock::local_date_string()).size(10.5).color(t.date_text));
        });
        ui.add_space(14.0);

        // 新建按钮放在左侧栏顶部，操作距离最短；分类已取消，统一新建到笔记根目录
        let mut new_clicked = false;
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let w = (ui.available_width() - 16.0).max(120.0);
            new_clicked = new_note_button(ui, w, 36.0, "新建便签", t);
        });
        if new_clicked && self.conflict.is_none() && !self.settings_open && self.rename.is_none() {
            self.create("未命名便签", None);
        }
        ui.add_space(12.0);

        // 搜索
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let w = (ui.available_width() - 16.0).max(120.0);
            ui.add_sized(
                [w, 32.0],
                TextEdit::singleline(&mut self.search)
                    .id_source("search_box")
                    .hint_text("搜索便签内容…")
                    .font(FontId::proportional(11.5))
                    .frame(true)
                    .margin(Margin::symmetric(9, 6))
                    .desired_width((w - 34.0).max(80.0))
                    .background_color(rgba(t.search_bg, 235))
                    .text_color(t.on_bg),
            );
        });
        ui.add_space(10.0);
        ui.separator();

        // 便签栈：不区分分类，统一按最近修改排序；搜索覆盖未保存草稿
        let kw = self.search.trim().to_lowercase();
        let current = self.current.clone();
        let current_content = self.content.clone();
        let noise = self.noise.clone();
        let mut list: Vec<Note> = self
            .notes
            .iter()
            .filter_map(|n| {
                let mut effective = n.clone();
                if n.path == current {
                    effective.content = current_content.clone();
                    effective.name = display_title(&effective.content, &stem_of(&n.path));
                }
                let kw_ok = kw.is_empty()
                    || effective.content.to_lowercase().contains(&kw)
                    || effective.name.to_lowercase().contains(&kw);
                kw_ok.then_some(effective)
            })
            .collect();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.path.cmp(&b.path)));

        enum NoteAction {
            Open(String),
            Rename(String),
            Delete(String),
        }
        let mut action: Option<NoteAction> = None;
        let list_h = (ui.available_height() - 44.0).max(120.0);
        ScrollArea::vertical()
            .id_salt("note_list")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(8.0);
                if list.is_empty() {
                    ui.add_space(26.0);
                    ui.vertical_centered(|ui| {
                        if self.search.trim().is_empty() {
                            ui.label(RichText::new("还没有便签").size(11.5).color(t.on_surface_variant));
                            ui.add_space(3.0);
                            ui.label(RichText::new("点上方「新建便签」开始写").size(10.0).color(t.date_text));
                        } else {
                            ui.label(RichText::new("没有匹配的便签").size(11.0).color(t.date_text));
                        }
                    });
                    return;
                }
                for n in list.iter() {
                    let avail = ui.available_width();
                    let card_h = 90.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail - 28.0, card_h), Sense::click());
                    let card_rect = Rect::from_min_size(pos2(rect.left() + 14.0, rect.top()), Vec2::new(rect.width(), card_h));
                    let is_current = n.path == current;
                    let card_bg = if is_current { t.surface } else { rgba(t.bg, 200) };
                    if let Some(ref tex) = noise {
                        paint_paper(ui.painter(), card_rect, card_bg, tex, false, true, true, t);
                    }
                    if is_current {
                        ui.painter().rect_stroke(card_rect, CornerRadius::same(4), Stroke::new(1.4, t.accent), StrokeKind::Inside);
                    } else if resp.hovered() {
                        ui.painter().rect_stroke(
                            card_rect,
                            CornerRadius::same(4),
                            Stroke::new(1.0, rgba(t.on_surface_variant, 90)),
                            StrokeKind::Inside,
                        );
                    }
                    if resp.clicked() {
                        action = Some(NoteAction::Open(n.path.clone()));
                    }
                    resp.context_menu(|ui| {
                        ui.set_min_width(128.0);
                        if ui.button("重命名").clicked() {
                            action = Some(NoteAction::Rename(n.path.clone()));
                            ui.close();
                        }
                        if ui.button("移到回收站").clicked() {
                            action = Some(NoteAction::Delete(n.path.clone()));
                            ui.close();
                        }
                    });
                    let inner = Rect::from_min_max(
                        pos2(card_rect.left() + 12.0, card_rect.top() + 13.0),
                        pos2(card_rect.right() - 12.0, card_rect.bottom() - 9.0),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::LEFT)));
                    child.label(RichText::new(cut(&n.name, 17)).font(kai(14.5)).color(t.on_bg));
                    child.add_space(2.0);
                    child.label(RichText::new(cut(&excerpt_md(&n.content), 21)).size(10.0).color(t.on_surface_variant));
                    child.add_space(3.0);
                    child.horizontal(|c| {
                        let (done, total) = count_tasks(&n.content);
                        if total > 0 {
                            c.label(RichText::new(format!("√ {}/{}", done, total)).size(9.5).color(t.accent));
                        }
                        c.with_layout(Layout::right_to_left(Align::Center), |c| {
                            c.label(RichText::new(clock::human_time(n.updated_at)).size(9.5).color(t.date_text));
                        });
                    });
                    ui.add_space(8.0);
                }
            });

        match action {
            Some(NoteAction::Open(p)) => self.open(&p),
            Some(NoteAction::Rename(p)) => self.begin_rename(&p),
            Some(NoteAction::Delete(p)) => self.delete_note_by_path(&p),
            None => {}
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            if ui
                .add_sized(
                    [44.0, 24.0],
                    egui::Button::new(RichText::new("设置").size(10.5).color(t.on_surface_variant)).frame(false),
                )
                .on_hover_text("主题色、数据位置等设置")
                .clicked()
            {
                self.close_history();
                self.rename = None;
                self.settings_open = true;
            }
            ui.add_space(2.0);
            ui.label(RichText::new(format!("{} 张便签", self.notes.len())).size(10.0).color(t.date_text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(12.0);
                if ui
                    .add_sized(
                        [44.0, 24.0],
                        egui::Button::new(RichText::new("目录").size(10.5).color(t.on_surface_variant)).frame(false),
                    )
                    .on_hover_text("打开笔记文件夹")
                    .clicked()
                {
                    self.open_folder();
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

        // 空状态：没有任何便签时不允许在“隐形编辑器”里输入后被丢弃
        if self.current_note().is_none() {
            let mut create_new = false;
            {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content_rect).layout(Layout::top_down(Align::LEFT)));
                child.vertical_centered(|ui| {
                    ui.add_space((content_rect.height() * 0.20).max(40.0));
                    ui.label(RichText::new("还没有便签").font(kai(25.0)).color(t.on_bg));
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("新建一张，写下的每个字都会直接存成 .md 文件")
                            .size(11.5)
                            .color(t.on_surface_variant),
                    );
                    ui.add_space(20.0);
                    create_new = new_note_button(ui, 168.0, 36.0, "新建便签", t);
                });
            }
            if create_new {
                self.create("未命名便签", None);
            }
            return;
        }

        let note = self.current_note().cloned().unwrap_or_else(|| unreachable!());
        let stem = stem_of(&note.path);
        let crumb = format!("纸签  /  {}", note.path);
        let confirm_active = self
            .confirm_delete_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false);
        let mut action_toggle = false;
        let mut action_folder = false;
        let mut action_history = false;
        let mut action_delete = false;

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content_rect).layout(Layout::top_down(Align::LEFT)));
        child.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(crumb).size(9.5).color(t.date_text));
                ui.add_space(4.0);
                let tb = TextEdit::singleline(&mut self.title_buf)
                    .font(kai(27.0))
                    .text_color(t.on_bg)
                    .frame(false)
                    .desired_width((content_rect.width() - 252.0).max(110.0))
                    .margin(Margin::ZERO);
                if ui.add(tb).changed() {
                    self.content = set_title_in_content(&self.content, &self.title_buf);
                    self.mark_dirty();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                ui.add_space(8.0);
                let del = if confirm_active { "确认删除" } else { "删除" };
                if ui
                    .add_sized(
                        [50.0, 26.0],
                        egui::Button::new(
                            RichText::new(del)
                                .size(10.5)
                                .color(if confirm_active { t.accent } else { t.on_surface_variant }),
                        )
                        .frame(false),
                    )
                    .on_hover_text("移到回收站（8 秒内可撤销）")
                    .clicked()
                {
                    action_delete = true;
                }
                if ui
                    .add_sized([34.0, 26.0], egui::Button::new(RichText::new("历史").size(10.5).color(t.on_surface_variant)).frame(false))
                    .on_hover_text("查看并恢复历史版本")
                    .clicked()
                {
                    action_history = true;
                }
                if ui
                    .add_sized([34.0, 26.0], egui::Button::new(RichText::new("目录").size(10.5).color(t.on_surface_variant)).frame(false))
                    .on_hover_text("打开笔记目录")
                    .clicked()
                {
                    action_folder = true;
                }
                let mode_txt = if self.read_mode { "编辑" } else { "阅读" };
                if ui
                    .add_sized(
                        [34.0, 26.0],
                        egui::Button::new(
                            RichText::new(mode_txt)
                                .size(10.5)
                                .color(if self.read_mode { t.accent } else { t.on_surface_variant }),
                        )
                        .frame(false),
                    )
                    .on_hover_text(if self.read_mode { "回到编辑 (Ctrl+E)" } else { "阅读视图 (Ctrl+E)" })
                    .clicked()
                {
                    action_toggle = true;
                }
            });
        });

        if action_toggle {
            self.read_mode = !self.read_mode;
        }
        if action_folder {
            self.open_folder();
        }
        if action_history {
            self.open_history();
        }
        if action_delete {
            let now = Instant::now();
            if confirm_active {
                self.delete_current();
                return;
            } else {
                self.confirm_delete_until = Some(now + Duration::from_secs(4));
            }
        }

        child.add_space(10.0);
        child.painter().line_segment(
            [pos2(child.min_rect().left(), child.min_rect().bottom()), pos2(content_rect.right(), child.min_rect().bottom())],
            Stroke::new(1.0, t.outline),
        );
        child.add_space(6.0);

        let body_rect = Rect::from_min_max(
            pos2(content_rect.left(), child.min_rect().bottom() + 6.0),
            pos2(content_rect.right(), content_rect.bottom()),
        );
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(body_rect).layout(Layout::top_down(Align::LEFT)));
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

        ScrollArea::vertical().id_salt("editor_body").show(&mut body, |ui| {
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
                let is_task = line.starts_with("- [ ] ") || line.starts_with("- [x] ") || line.starts_with("- [X] ");
                if !is_task {
                    continue;
                }
                let box_rect = Rect::from_min_size(
                    pos2(origin.x + r.min.x + 14.0, origin.y + r.min.y + (r.height() - 15.0) / 2.0),
                    Vec2::new(15.0, 15.0),
                );
                let checked = line.starts_with("- [x] ") || line.starts_with("- [X] ");
                let painter = ui.painter();
                // 待办方框左侧的 "- [ ]" 是隐藏文本，绘制位置按 Galley 行起点偏移
                let unchecked_fill = if t.is_dark { rgba(Color32::from_rgb(255, 255, 255), 18) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 150) };
                painter.rect_filled(box_rect, CornerRadius::same(3), if checked { t.primary } else { unchecked_fill });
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
            self.title_buf = display_title(&self.content, &stem);
            self.mark_dirty();
        }
        if let Some(row) = clicked_row {
            if let Some(new_content) = toggle_task_in_content(&self.content, row) {
                self.content = new_content;
                self.title_buf = display_title(&self.content, &stem);
                self.mark_dirty();
            }
        }

        // 底栏
        let foot = Rect::from_min_max(pos2(paper.left() + 44.0, paper.bottom() - 34.0), pos2(paper.right() - 44.0, paper.bottom() - 8.0));
        let paint = ui.painter();
        paint.line_segment([foot.left_top(), foot.right_top()], Stroke::new(1.0, t.outline));
        let saving = self.dirty_since.is_some();
        let (dot_color, status_text) = if self.conflict.is_some() {
            (t.accent, "存在版本冲突，已暂停自动保存".to_string())
        } else if let Some(err) = &self.last_error {
            (t.accent, cut(err, 46))
        } else if saving {
            (t.primary, "保存中…".to_string())
        } else {
            (t.secondary, "已保存 · 直接编辑 .md 文件".to_string())
        };
        paint.circle_filled(pos2(foot.left() + 4.0, foot.center().y), 3.0, dot_color);
        paint.text(
            pos2(foot.left() + 14.0, foot.center().y),
            egui::Align2::LEFT_CENTER,
            status_text,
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

    // ---------- modal dialogs ----------

    fn render_conflict(&mut self, ctx: &Context) {
        let Some(conflict) = self.conflict.clone() else { return };
        let t = self.theme();
        modal_backdrop(ctx, t);
        let draft = self.content.clone();
        let screen = ctx.screen_rect();
        let width = 580.0_f32.min((screen.width() - 48.0).max(360.0));
        let has_disk = conflict.disk_content.is_some();
        let mut action: Option<u8> = None;

        egui::Window::new("发现外部修改")
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(width)
            .show(ctx, |ui| {
                ui.set_max_width(width - 16.0);
                if has_disk {
                    ui.label(RichText::new("在你编辑期间，这个 .md 文件被其他程序修改了。为避免覆盖，自动保存已暂停。").size(12.0).color(t.on_bg));
                } else {
                    ui.label(RichText::new("这个 .md 文件已不在磁盘上（可能被其他程序删除或改名）。草稿还在编辑区里。").size(12.0).color(t.on_bg));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("当前草稿 {} 字", draft.chars().count())).size(10.5).color(t.date_text));
                    if let Some(disk) = &conflict.disk_content {
                        ui.label(RichText::new(format!("· 磁盘版本 {} 字", disk.chars().count())).size(10.5).color(t.date_text));
                    }
                });
                ui.add_space(6.0);
                if let Some(disk) = &conflict.disk_content {
                    let diff = diff_lines(disk, &draft);
                    let changes = changed_count(&diff);
                    ui.label(RichText::new(format!("差异：- 磁盘版本独有，+ 当前草稿新增或修改（共 {} 处）", changes)).size(10.0).color(t.date_text));
                    ui.add_space(2.0);
                    Frame::new()
                        .fill(t.surface_variant)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ScrollArea::vertical().id_salt("conflict_diff").max_height(150.0).show(ui, |ui| {
                                for line in diff.iter().take(400) {
                                    let (prefix, color) = match line.kind {
                                        DiffKind::Same => ("  ", t.date_text),
                                        DiffKind::Added => ("+ ", t.secondary),
                                        DiffKind::Removed => ("- ", t.accent),
                                    };
                                    ui.label(RichText::new(format!("{}{}", prefix, line.text)).monospace().size(11.0).color(color));
                                }
                                if diff.len() > 400 {
                                    ui.label(RichText::new("… 差异较长，仅显示前 400 行").size(10.0).color(t.date_text));
                                }
                            });
                        });
                } else {
                    ui.label(RichText::new("选择“用草稿恢复原文件”会把当前草稿重新写回原路径；选择“另存草稿为副本”会新建一张便签，不覆盖任何已有内容。").size(11.0).color(t.on_surface_variant));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("另存草稿为副本").on_hover_text("推荐：草稿保存成新便签，不覆盖任何已有内容").clicked() {
                        action = Some(1);
                    }
                    if has_disk {
                        if ui.button("采用磁盘版本").on_hover_text("放弃当前草稿，载入磁盘上的内容").clicked() {
                            action = Some(3);
                        }
                        if ui.button("用我的草稿覆盖").on_hover_text("覆盖前会先把磁盘版本自动存入历史").clicked() {
                            action = Some(2);
                        }
                    } else {
                        if ui.button("用草稿恢复原文件").clicked() {
                            action = Some(2);
                        }
                        if ui.button("放弃草稿并关闭").clicked() {
                            action = Some(3);
                        }
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new("拿不准时先“另存草稿为副本”：两个版本都会保留。").size(10.0).color(t.date_text));
            });

        match action {
            Some(1) => self.resolve_conflict_save_copy(),
            Some(2) => self.resolve_conflict_keep_draft(),
            Some(3) => self.resolve_conflict_use_disk(),
            _ => {}
        }
    }

    fn render_history(&mut self, ctx: &Context) {
        if !self.history_open {
            return;
        }
        let t = self.theme();
        modal_backdrop(ctx, t);
        let entries = self.history_entries.clone();
        let selected = self.history_selected.clone();
        let diff = self.history_diff.clone();
        let history_error = self.history_error.clone();
        let changes = changed_count(&diff);
        let title = format!("历史版本 · {}", display_title(&self.content, &stem_of(&self.current)));
        let screen = ctx.screen_rect();
        let win_w = 800.0_f32.min((screen.width() - 60.0).max(520.0));
        let win_h = 560.0_f32.min((screen.height() - 60.0).max(360.0));
        let mut clicked_snapshot: Option<String> = None;
        let mut restore_clicked = false;
        let mut close_clicked = false;

        egui::Window::new(title)
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, win_h])
            .show(ctx, |ui| {
                ui.label(RichText::new("每次保存前自动留存旧版本（最多 20 份）。右侧是所选快照 → 当前内容的行级差异：- 快照独有，+ 当前新增或修改。").size(10.5).color(t.on_surface_variant));
                ui.add_space(6.0);
                if let Some(err) = &history_error {
                    ui.label(RichText::new(format!("历史读取异常：{}", cut(err, 64))).size(10.5).color(t.accent));
                    ui.add_space(4.0);
                }
                if entries.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("还没有历史版本").font(kai(20.0)).color(t.on_bg));
                        ui.add_space(6.0);
                        ui.label(RichText::new("下次修改这张便签并保存时，当前内容会先进入历史。").size(11.0).color(t.date_text));
                    });
                    ui.add_space(20.0);
                    if ui.button("关闭").clicked() {
                        close_clicked = true;
                    }
                    return;
                }

                let body_h = (win_h - 150.0).max(160.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(170.0);
                        ui.label(RichText::new("历史快照").size(10.5).color(t.date_text));
                        ui.add_space(3.0);
                        ScrollArea::vertical().id_salt("history_list").max_height(body_h).show(ui, |ui| {
                            for entry in &entries {
                                let is_sel = selected.as_deref() == Some(entry.name.as_str());
                                let label = format!("{}\n{} 字节", entry.label, entry.size);
                                let btn = egui::Button::new(
                                    RichText::new(label)
                                        .size(10.5)
                                        .color(if is_sel { t.accent } else { t.on_surface_variant }),
                                )
                                .fill(if is_sel { rgba(t.primary, 34) } else { Color32::TRANSPARENT })
                                .stroke(Stroke::new(1.0, if is_sel { t.accent } else { t.outline }))
                                .corner_radius(CornerRadius::same(4))
                                .min_size(Vec2::new(154.0, 40.0));
                                if ui.add(btn).clicked() {
                                    clicked_snapshot = Some(entry.name.clone());
                                }
                                ui.add_space(4.0);
                            }
                        });
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "对比：所选快照 → 当前内容（{} 处差异）",
                                changes
                            ))
                            .size(10.5)
                            .color(t.date_text),
                        );
                        ui.add_space(3.0);
                        Frame::new()
                            .fill(t.surface_variant)
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ScrollArea::vertical().id_salt("history_diff").max_height(body_h - 12.0).auto_shrink([false, false]).show(ui, |ui| {
                                    for line in diff.iter().take(1200) {
                                        let (prefix, color) = match line.kind {
                                            DiffKind::Same => ("  ", t.date_text),
                                            DiffKind::Added => ("+ ", t.secondary),
                                            DiffKind::Removed => ("- ", t.accent),
                                        };
                                        ui.label(RichText::new(format!("{}{}", prefix, line.text)).monospace().size(11.0).color(color));
                                    }
                                    if diff.len() > 1200 {
                                        ui.label(RichText::new("… 差异较长，仅显示前 1200 行").size(10.0).color(t.date_text));
                                    }
                                });
                            });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let can_restore = selected.is_some();
                    if ui
                        .add_enabled(can_restore, egui::Button::new("恢复此版本"))
                        .on_hover_text("恢复前会把当前内容先存入历史，可再次撤销恢复")
                        .clicked()
                    {
                        restore_clicked = true;
                    }
                    if ui.button("关闭").clicked() {
                        close_clicked = true;
                    }
                    ui.label(RichText::new("恢复只影响当前便签的 .md 文件").size(10.0).color(t.date_text));
                });
            });

        if let Some(name) = clicked_snapshot {
            self.select_history(Some(name));
        }
        if restore_clicked {
            self.restore_selected_history();
        } else if close_clicked {
            self.close_history();
        }
    }

    fn render_window_chrome(&mut self, ctx: &Context) {
        let t = self.theme();
        let screen = ctx.screen_rect();
        let bar_h = 34.0;
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let pinned = self.pinned;
        let mut do_close = false;
        let mut do_min = false;
        let mut do_max = false;
        let mut do_pin = false;

        egui::Area::new(Id::new("window_chrome"))
            .fixed_pos(screen.min)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let (_bar, drag) = ui.allocate_exact_size(Vec2::new(screen.width(), bar_h), Sense::click_and_drag());
                if drag.dragged() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    do_max = true;
                }
                // 右上角三大金刚键：顺序与尺寸对齐 Windows（最小化 / 最大化或还原 / 关闭）
                let close_rect = Rect::from_min_size(pos2(screen.right() - 46.0, screen.top()), Vec2::new(46.0, 32.0));
                let max_rect = Rect::from_min_size(pos2(screen.right() - 92.0, screen.top()), Vec2::new(46.0, 32.0));
                let min_rect = Rect::from_min_size(pos2(screen.right() - 138.0, screen.top()), Vec2::new(46.0, 32.0));
                let pin_rect = Rect::from_min_size(pos2(screen.right() - 174.0, screen.top()), Vec2::new(34.0, 32.0));

                let close = ui.interact(close_rect, Id::new("win_close"), Sense::click());
                if win_btn_paint(ui, close_rect, &close, t, WinGlyph::Close) {
                    do_close = true;
                }
                let maximize = ui.interact(max_rect, Id::new("win_max"), Sense::click());
                let max_glyph = if is_max { WinGlyph::Restore } else { WinGlyph::Maximize };
                if win_btn_paint(ui, max_rect, &maximize, t, max_glyph) {
                    do_max = true;
                }
                let min = ui.interact(min_rect, Id::new("win_min"), Sense::click());
                if win_btn_paint(ui, min_rect, &min, t, WinGlyph::Minimize) {
                    do_min = true;
                }

                let pin = ui.interact(pin_rect, Id::new("win_pin"), Sense::click());
                if pin.hovered() {
                    ui.painter().rect_filled(pin_rect, CornerRadius::same(4), rgba(t.on_bg, 16));
                }
                let pin_col = if pinned {
                    t.accent
                } else if pin.hovered() {
                    t.on_bg
                } else {
                    t.on_surface_variant
                };
                ui.painter().text(pin_rect.center(), Align2::CENTER_CENTER, "↑", FontId::proportional(13.0), pin_col);
                if pin.on_hover_text(if pinned { "取消置顶" } else { "窗口置顶" }).clicked() {
                    do_pin = true;
                }
            });

        if do_close {
            self.try_close(ctx);
        }
        if do_min {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if do_pin {
            self.pinned = !self.pinned;
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.pinned {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            }));
        }
        if do_max {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_max));
        }
    }

    fn render_settings(&mut self, ctx: &Context) {
        if !self.settings_open {
            return;
        }
        let t = self.theme();
        modal_backdrop(ctx, t);
        let screen = ctx.screen_rect();
        let win_w = 620.0_f32.min((screen.width() - 60.0).max(380.0));
        let mut picked: Option<usize> = None;
        let mut close = false;
        let mut open_dir = false;
        let theme_idx = self.theme_idx;
        egui::Window::new("设置")
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .show(ctx, |ui| {
                ui.set_max_width(win_w - 16.0);
                ui.label(RichText::new("主题外观").size(11.0).color(t.date_text));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, th) in THEMES.iter().enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(102.0, 80.0), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let is_cur = i == theme_idx;
                        let border = if is_cur {
                            Stroke::new(1.6, th.accent)
                        } else if resp.hovered() {
                            Stroke::new(1.0, th.on_surface_variant)
                        } else {
                            Stroke::new(1.0, th.outline)
                        };
                        let p = ui.painter();
                        p.rect_filled(rect, CornerRadius::same(7), th.bg);
                        p.rect_stroke(rect, CornerRadius::same(7), border, StrokeKind::Inside);
                        // 迷你预览：一张纸、一行标题、一条正文和一个主色点
                        let paper = rect.shrink(8.0);
                        let header = Rect::from_min_size(pos2(paper.left(), paper.top()), Vec2::new(paper.width(), 24.0));
                        p.rect_filled(header, CornerRadius::same(3), th.surface);
                        p.circle_filled(pos2(paper.left() + 8.0, paper.top() + 8.0), 2.4, th.primary);
                        p.line_segment(
                            [pos2(paper.left() + 15.0, paper.top() + 8.0), pos2(paper.left() + 42.0, paper.top() + 8.0)],
                            Stroke::new(2.2, th.on_bg),
                        );
                        p.circle_filled(pos2(paper.left() + 5.0, paper.top() + 22.0), 2.4, th.accent);
                        p.line_segment(
                            [pos2(paper.left() + 13.0, paper.top() + 22.0), pos2(paper.right() - 8.0, paper.top() + 22.0)],
                            Stroke::new(2.0, rgba(th.on_surface_variant, 170)),
                        );
                        p.text(
                            pos2(rect.center().x, rect.bottom() - 14.0),
                            Align2::CENTER_CENTER,
                            th.name,
                            FontId::proportional(10.5),
                            th.on_surface,
                        );
                        if is_cur {
                            p.circle_filled(pos2(rect.right() - 11.0, rect.top() + 11.0), 5.2, th.accent);
                        }
                        if resp.clicked() {
                            picked = Some(i);
                        }
                        ui.add_space(4.0);
                    }
                });
                ui.add_space(8.0);
                ui.label(RichText::new("选中的主题会立即应用并记住，所有便签共用同一主题。").size(10.0).color(t.date_text));
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new("数据位置").size(11.0).color(t.date_text));
                ui.add_space(4.0);
                ui.label(RichText::new(self.storage.root().display().to_string()).size(11.0).color(t.on_bg));
                ui.add_space(6.0);
                if ui.button("打开笔记目录").clicked() {
                    open_dir = true;
                }
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new("快捷操作").size(11.0).color(t.date_text));
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Ctrl+N 新建 · Ctrl+K 搜索 · Ctrl+E 阅读/编辑 · Ctrl+S 立即保存 · 列表右键可重命名或删除")
                        .size(10.5)
                        .color(t.on_surface_variant),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button("关闭").clicked() {
                        close = true;
                    }
                    ui.label(RichText::new("Esc 也可关闭").size(10.0).color(t.date_text));
                });
            });
        if let Some(i) = picked {
            self.set_theme(i);
        }
        if open_dir {
            self.open_folder();
        }
        if close {
            self.settings_open = false;
        }
    }

    fn render_rename(&mut self, ctx: &Context) {
        let Some(dialog) = self.rename.clone() else {
            return;
        };
        let t = self.theme();
        modal_backdrop(ctx, t);
        let screen = ctx.screen_rect();
        let win_w = 430.0_f32.min((screen.width() - 48.0).max(300.0));
        let mut confirm = false;
        let mut cancel = false;
        let mut buf = dialog.buf.clone();
        let mut focus = dialog.focus;
        egui::Window::new("重命名便签")
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .show(ctx, |ui| {
                ui.set_max_width(win_w - 16.0);
                ui.label(
                    RichText::new("输入新的名称：文件名与首行标题会一起更新，扩展名仍为 .md。")
                        .size(10.5)
                        .color(t.on_surface_variant),
                );
                ui.add_space(8.0);
                let resp = ui.add(
                    TextEdit::singleline(&mut buf)
                        .id_source("rename_input")
                        .font(FontId::proportional(14.0))
                        .text_color(t.on_bg)
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(8, 7)),
                );
                if focus {
                    resp.request_focus();
                    focus = false;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    confirm = true;
                }
                if let Some(err) = &dialog.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(10.5).color(t.accent));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("保存").clicked() {
                        confirm = true;
                    }
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                    ui.label(RichText::new(format!("原文件：{}", cut(&dialog.path, 28))).size(9.5).color(t.date_text));
                });
            });
        if let Some(d) = self.rename.as_mut() {
            d.buf = buf;
            d.focus = focus;
        }
        if cancel {
            self.rename = None;
            return;
        }
        if confirm {
            self.confirm_rename();
        }
    }

    fn render_undo_bar(&mut self, ctx: &Context) {
        let Some((entry, at)) = self.undo_delete.clone() else { return };
        if at.elapsed().as_secs() >= 8 {
            self.undo_delete = None;
            return;
        }
        let t = self.theme();
        let screen = ctx.screen_rect();
        let mut undo_clicked = false;
        egui::Area::new(Id::new("undo_delete_bar"))
            .order(Order::Foreground)
            .fixed_pos(pos2(screen.center().x - 168.0, screen.bottom() - 86.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(rgba(t.on_bg, 240))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(14, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("已把「{}」移到回收站", cut(&entry.display_name, 14)))
                                    .size(11.5)
                                    .color(t.bg),
                            );
                            if ui
                                .add(egui::Button::new(RichText::new("撤销").size(11.5).color(t.primary)).frame(false))
                                .clicked()
                            {
                                undo_clicked = true;
                            }
                        });
                    });
            });
        if undo_clicked {
            self.undo_delete_last();
            ctx.request_repaint();
        }
    }
}

fn modal_backdrop(ctx: &Context, t: &Theme) {
    let screen = ctx.screen_rect();
    egui::Area::new(Id::new("zhiqian_modal_backdrop"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_black_alpha(if t.is_dark { 160 } else { 96 }),
            );
        });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // 系统关闭（Alt+F4 等）与自绘 × 共用同一条保存拦截
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.flush_current().is_err() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                if self.conflict.is_some() {
                    self.notify("请先处理版本冲突再关闭");
                } else if let Some(err) = self.last_error.clone() {
                    self.notify(format!("保存失败，已取消关闭：{}", cut(&err, 28)));
                } else {
                    self.notify("保存失败，已取消关闭");
                }
            }
        }

        // Esc：依次关闭最上层的重命名、设置或历史对话框（冲突框必须明确选择，不能用 Esc 跳过）
        if self.conflict.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.rename.is_some() {
                self.rename = None;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.history_open {
                self.close_history();
            }
        }

        // 快捷键（模态框打开时只响应关闭，避免在后台误改状态）
        let modal_open = self.conflict.is_some()
            || self.history_open
            || self.settings_open
            || self.rename.is_some();
        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        if ctrl && ctx.input(|i| i.key_pressed(egui::Key::S)) {
            if modal_open {
                self.notify("请先处理当前对话框");
            } else {
                self.save_now_explicit();
            }
        }
        if !modal_open && ctrl && ctx.input(|i| i.key_pressed(egui::Key::N)) {
            self.create("未命名便签", None);
        }
        if !modal_open && ctrl && ctx.input(|i| i.key_pressed(egui::Key::E)) {
            self.read_mode = !self.read_mode;
        }
        if !modal_open && ctrl && ctx.input(|i| i.key_pressed(egui::Key::K)) {
            ctx.memory_mut(|m| m.request_focus(Id::new("search_box")));
        }

        // 450ms 防抖自动保存；失败后保留 dirty，2 秒后再试
        if self.dirty_since.is_some() && self.conflict.is_none() {
            let delay = if self.last_error.is_some() { 2000 } else { 450 };
            if self.last_save_attempt.elapsed().as_millis() >= delay {
                let _ = self.flush_current();
            }
        }

        // 确认删除 4 秒过期、撤销条 8 秒过期
        let now = Instant::now();
        if let Some(until) = self.confirm_delete_until {
            if now >= until {
                self.confirm_delete_until = None;
            }
        }
        if let Some((_, at)) = &self.undo_delete {
            if at.elapsed().as_secs() >= 8 {
                self.undo_delete = None;
            }
        }

        // 每秒检查磁盘上的外部修改
        if self.last_poll.elapsed().as_millis() >= 1000 {
            self.last_poll = Instant::now();
            self.poll_external();
        }

        // 背景桌面；同时把主题配色同步给 egui 自带控件（含选中文字高亮）
        let t = self.theme();
        apply_visuals(ctx, t);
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

        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let full = ui.available_rect_before_wrap();
            let side_rect = Rect::from_min_max(full.min, pos2(full.left() + 286.0, full.bottom()));
            let stage_rect = Rect::from_min_max(pos2(full.left() + 286.0, full.top()), full.max);
            let mut side_ui = ui.new_child(egui::UiBuilder::new().max_rect(side_rect).layout(Layout::top_down(Align::LEFT)));
            let mut stage_ui = ui.new_child(egui::UiBuilder::new().max_rect(stage_rect).layout(Layout::top_down(Align::LEFT)));
            self.render_sidebar(ctx, &mut side_ui);
            self.render_stage(ctx, &mut stage_ui);
        });

        // 自绘窗口标题栏：右上角三大金刚键 + 置顶（拖拽/双击最大化也在这里统一处理）
        self.render_window_chrome(ctx);

        // 模态框与浮动提示（后画的在上层）
        self.render_conflict(ctx);
        self.render_settings(ctx);
        self.render_rename(ctx);
        self.render_history(ctx);
        self.render_undo_bar(ctx);

        if let Some((msg, at)) = &self.toast {
            if at.elapsed().as_millis() < 2200 {
                let toast_rect = Rect::from_min_size(pos2(screen.center().x - 150.0, screen.bottom() - 48.0), Vec2::new(300.0, 32.0));
                ctx.layer_painter(LayerId::new(egui::Order::Foreground, Id::new("toast")))
                    .rect_filled(toast_rect, CornerRadius::same(5), rgba(t.on_bg, 238));
                ctx.layer_painter(LayerId::new(egui::Order::Foreground, Id::new("toast")))
                    .text(toast_rect.center(), egui::Align2::CENTER_CENTER, cut(msg, 34), FontId::proportional(11.5), t.bg);
            } else {
                self.toast = None;
            }
        }

        // 定时唤醒：没有它，防抖自动保存会在“停手后没有新事件”时迟迟不落盘
        let mut wait_ms: u64 = 1000u64.saturating_sub(self.last_poll.elapsed().as_millis() as u64).max(16);
        if self.dirty_since.is_some() && self.conflict.is_none() {
            let delay = if self.last_error.is_some() { 2000u64 } else { 450u64 };
            let rem = delay.saturating_sub(self.last_save_attempt.elapsed().as_millis() as u64).max(16);
            wait_ms = wait_ms.min(rem);
        }
        if let Some(until) = self.confirm_delete_until {
            let rem = (until.saturating_duration_since(Instant::now()).as_millis() as u64).max(16);
            wait_ms = wait_ms.min(rem);
        }
        if let Some((_, at)) = &self.undo_delete {
            let rem = 8000u64.saturating_sub(at.elapsed().as_millis() as u64).max(16);
            wait_ms = wait_ms.min(rem);
        }
        if let Some((_, at)) = &self.toast {
            let rem = 2200u64.saturating_sub(at.elapsed().as_millis() as u64).max(16);
            wait_ms = wait_ms.min(rem);
        }
        ctx.request_repaint_after(Duration::from_millis(wait_ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.conflict.is_none() {
            let _ = self.flush_current();
        }
    }
}

// 仅用于无干扰截图验证：ZHIQIAN_TEST_THEME=0..4 启动时强制主题且不抢焦点
fn test_theme() -> Option<usize> {
    std::env::var("ZHIQIAN_TEST_THEME").ok().and_then(|s| s.trim().parse::<usize>().ok())
}

fn main() -> eframe::Result {
    // 单实例：第二次启动会唤起已有窗口并直接退出，避免两个进程互相覆盖笔记。
    // ZHIQIAN_TEST_INSTANCE 仅供自动化冒烟测试使用独立互斥锁，避免撞上正在使用的实例。
    let instance_name = match std::env::var("ZHIQIAN_TEST_INSTANCE") {
        Ok(suffix) if !suffix.trim().is_empty() => format!("Local\\ZhiqianNotes.Test.{}", suffix.trim()),
        _ => "Local\\ZhiqianNotes.SingleInstance.v1".to_string(),
    };
    let Some(_instance_guard) = single_instance::acquire(&instance_name) else {
        return Ok(());
    };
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


#[cfg(test)]
mod app_tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static APP_TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TempVault {
        root: PathBuf,
    }

    impl TempVault {
        fn new() -> Self {
            let id = APP_TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "zhiqian-app-test-{}-{}-{}",
                std::process::id(),
                id,
                clock::now_ms()
            ));
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }

        fn storage(&self) -> Storage {
            Storage::new(&self.root)
        }
    }

    impl Drop for TempVault {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    const FIXTURE_TODAY: &str = "# 今日必做\n\n- [x] 梳理今天的工作主线，先定最重要的三件事\n- [ ] 完成数据要素相关材料整理\n- [ ] 回复待办消息，把悬而未决的事项收口\n- [ ] 下班前留 15 分钟，写明天的第一步\n\n> 便签里的 `- [ ]` 就是待办，点一下行首方框即可勾选，直接写回 md 文件。\n\n---\n\n随手记一句：把最难的那件事放在精力最好的时段。\n";
    const FIXTURE_IDEA: &str = "# 关于笔记方式的一点想法\n\n工具越轻，越容易坚持。\n";

    /// 根目录夹具：新便签不再有分类；先写“想法”再写“今日必做”，
    /// 让“今日必做”修改时间更新并成为启动时的当前便签。
    fn app_with_vault(vault: &TempVault) -> (Context, App, Storage) {
        let ctx = Context::default();
        let storage = vault.storage();
        storage.initialize().unwrap();
        storage.create_note("", "关于笔记方式的一点想法", FIXTURE_IDEA).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(8));
        storage.create_note("", "今日必做", FIXTURE_TODAY).unwrap();
        let app = App::from_storage(&ctx, storage.clone());
        (ctx, app, storage)
    }

    fn edit_draft(app: &mut App, content: &str) {
        app.content = content.to_string();
        app.title_buf = display_title(content, &stem_of(&app.current));
        app.mark_dirty();
    }

    #[test]
    fn flush_persists_draft_and_creates_history() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let path = app.current.clone();
        assert_eq!(path, "今日必做.md");
        edit_draft(&mut app, "# 今日必做\n\n- [ ] 我改过的内容\n");

        app.flush_current().unwrap();
        assert!(app.dirty_since.is_none());
        assert!(app.last_error.is_none());
        assert!(fs::read_to_string(vault.root.join(&path)).unwrap().contains("我改过的内容"));
        assert_eq!(app.current, path, "saving must never rename the file");

        let history = storage.list_history(&path).unwrap();
        assert_eq!(history.len(), 1);
        assert!(storage.read_history(&path, &history[0].name).unwrap().contains("梳理今天的工作主线"));
    }

    #[test]
    fn conflict_with_external_edit_is_never_overwritten_by_autosave() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let path = app.current.clone();
        edit_draft(&mut app, "# 今日必做\n\n我的草稿\n");
        fs::write(vault.root.join(&path), "# 今日必做\n\n磁盘上被别的程序改了\n").unwrap();

        assert!(app.flush_current().is_err());
        assert!(app.conflict.is_some());
        assert!(app.dirty_since.is_some(), "dirty flag must survive a blocked save");
        assert_eq!(
            fs::read_to_string(vault.root.join(&path)).unwrap(),
            "# 今日必做\n\n磁盘上被别的程序改了\n",
            "the external version must stay untouched until the user chooses"
        );
        assert!(storage.list_history(&path).unwrap().is_empty());

        // Saving a copy keeps both versions and loads the disk version into the editor.
        app.resolve_conflict_save_copy();
        assert!(app.conflict.is_none());
        assert!(app.dirty_since.is_none());
        assert!(app.content.contains("磁盘上被别的程序改了"));
        let copy = app
            .notes
            .iter()
            .find(|n| n.path != path && n.content.contains("我的草稿"))
            .cloned()
            .expect("draft copy should exist");
        assert!(copy.path.contains("冲突副本"));
        assert!(vault.root.join(&copy.path).exists());
        assert_eq!(
            fs::read_to_string(vault.root.join(&path)).unwrap(),
            "# 今日必做\n\n磁盘上被别的程序改了\n"
        );
    }

    #[test]
    fn keeping_draft_overwrites_only_after_snapshotting_disk_version() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let path = app.current.clone();
        edit_draft(&mut app, "# 今日必做\n\n我的草稿\n");
        fs::write(vault.root.join(&path), "# 今日必做\n\n磁盘改动\n").unwrap();
        assert!(app.flush_current().is_err());

        app.resolve_conflict_keep_draft();
        assert!(app.conflict.is_none());
        assert!(app.dirty_since.is_none());
        assert_eq!(fs::read_to_string(vault.root.join(&path)).unwrap(), "# 今日必做\n\n我的草稿\n");
        let history = storage.list_history(&path).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(storage.read_history(&path, &history[0].name).unwrap(), "# 今日必做\n\n磁盘改动\n");
    }

    #[test]
    fn adopting_disk_version_discards_the_draft_without_touching_disk() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        let path = app.current.clone();
        edit_draft(&mut app, "# 今日必做\n\n我的草稿\n");
        fs::write(vault.root.join(&path), "# 今日必做\n\n磁盘改动\n").unwrap();
        assert!(app.flush_current().is_err());

        app.resolve_conflict_use_disk();
        assert!(app.conflict.is_none());
        assert!(app.dirty_since.is_none());
        assert_eq!(app.content, "# 今日必做\n\n磁盘改动\n");
        assert_eq!(fs::read_to_string(vault.root.join(&path)).unwrap(), "# 今日必做\n\n磁盘改动\n");
    }

    #[test]
    fn polling_reloads_clean_notes_and_flags_dirty_ones() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        let path = app.current.clone();

        fs::write(vault.root.join(&path), "# 今日必做\n\n外部第一版\n").unwrap();
        app.poll_external();
        assert!(app.conflict.is_none());
        assert!(app.content.contains("外部第一版"));
        assert_eq!(app.title_buf, "今日必做");

        // External deletion while clean falls back to another note (or empty state).
        fs::remove_file(vault.root.join(&path)).unwrap();
        app.poll_external();
        assert_ne!(app.current, path);
        assert!(app.current_note().is_some());

        // Switch back by recreating a note manually, then test dirty conflict from polling.
        let target = "关于笔记方式的一点想法.md";
        app.open(target);
        edit_draft(&mut app, "# 关于笔记方式的一点想法\n\n我正在写的新段落\n");
        fs::write(vault.root.join(target), "# 关于笔记方式的一点想法\n\n外部又改了\n").unwrap();
        app.poll_external();
        assert!(app.conflict.is_some());
        assert!(app.content.contains("我正在写的新段落"), "draft must not be replaced by poll");
        assert_eq!(app.conflict.as_ref().unwrap().disk_content.as_deref(), Some("# 关于笔记方式的一点想法\n\n外部又改了\n"));
    }

    #[test]
    fn externally_deleted_dirty_note_can_be_recreated_from_draft() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        let path = app.current.clone();
        edit_draft(&mut app, "# 今日必做\n\n还没保存的救命草稿\n");
        fs::remove_file(vault.root.join(&path)).unwrap();

        assert!(app.flush_current().is_err());
        let conflict = app.conflict.clone().expect("deletion must open a conflict dialog");
        assert!(conflict.disk_content.is_none());

        app.resolve_conflict_keep_draft();
        assert!(app.conflict.is_none());
        assert!(app.dirty_since.is_none());
        assert_eq!(fs::read_to_string(vault.root.join(&path)).unwrap(), "# 今日必做\n\n还没保存的救命草稿\n");
    }

    #[test]
    fn delete_moves_to_trash_and_undo_restores_latest_draft() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        let path = app.current.clone();
        edit_draft(&mut app, "# 今日必做\n\n删除前最后一刻写的内容\n");

        app.delete_current();
        assert!(!vault.root.join(&path).exists(), "delete must move the file out of the notes folder");
        assert!(app.undo_delete.is_some());
        assert!(app.notes.iter().all(|n| n.path != path));
        let trash_dirs: Vec<_> = fs::read_dir(vault.root.join(".zhiqian/trash")).unwrap().flatten().collect();
        assert_eq!(trash_dirs.len(), 1);

        app.undo_delete_last();
        assert!(vault.root.join(&path).exists());
        assert_eq!(
            fs::read_to_string(vault.root.join(&path)).unwrap(),
            "# 今日必做\n\n删除前最后一刻写的内容\n"
        );
        assert!(app.notes.iter().any(|n| n.path == path));
    }

    #[test]
    fn history_view_compares_and_restores_an_older_version() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let path = app.current.clone();
        let seeded = app.content.clone();

        edit_draft(&mut app, "# 今日必做\n\n第二版\n");
        app.flush_current().unwrap();
        edit_draft(&mut app, "# 今日必做\n\n第三版\n");
        app.flush_current().unwrap();

        app.open_history();
        assert!(app.history_open);
        assert_eq!(app.history_entries.len(), 2);
        assert_eq!(app.history_selected.as_deref(), Some(app.history_entries[0].name.as_str()));
        assert!(app.history_diff.iter().any(|l| l.kind == DiffKind::Removed && l.text.contains("第二版")));
        assert!(app.history_diff.iter().any(|l| l.kind == DiffKind::Added && l.text.contains("第三版")));

        // Pick the oldest snapshot (the seeded content) and restore it.
        let oldest = app.history_entries.last().unwrap().name.clone();
        app.select_history(Some(oldest));
        app.restore_selected_history();
        assert!(app.history_open);
        assert_eq!(app.content, seeded);
        assert_eq!(fs::read_to_string(vault.root.join(&path)).unwrap(), seeded);
        assert!(app.dirty_since.is_none());
        // The version replaced by the restore is now preserved as the newest snapshot.
        let history = storage.list_history(&path).unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(storage.read_history(&path, &history[0].name).unwrap(), "# 今日必做\n\n第三版\n");
        app.close_history();
        assert!(!app.history_open);
    }

    #[test]
    fn failed_flush_keeps_dirty_flag_and_reports_error() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        let path = app.current.clone();
        fs::remove_file(vault.root.join(&path)).unwrap();
        // Simulate an unwritable/official failure path: a directory squatting on the note path.
        fs::create_dir(vault.root.join(&path)).unwrap();
        edit_draft(&mut app, "# 今日必做\n\n写不进去\n");

        assert!(app.flush_current().is_err());
        assert!(app.dirty_since.is_some(), "dirty flag must survive a failed check/save");
        let err = app.last_error.clone().unwrap_or_default();
        assert!(err.contains("无法检查文件状态") || err.contains("保存失败"), "unexpected error: {err}");
        assert!(app.current_note().is_some());
    }

    #[test]
    fn fresh_vault_is_empty_and_new_notes_land_in_the_root() {
        let vault = TempVault::new();
        let ctx = Context::default();
        let storage = vault.storage();
        let mut app = App::from_storage(&ctx, storage.clone());
        assert!(app.current.is_empty(), "a fresh vault has no notes and no preset categories");
        assert!(app.notes.is_empty());
        assert!(fs::read_dir(&vault.root).unwrap().flatten().all(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name.starts_with('.')
        }), "no category folders or sample notes are created");

        app.create("未命名便签", None);
        assert_eq!(app.current, "未命名便签.md");
        assert_eq!(app.notes.len(), 1);
        assert!(vault.root.join("未命名便签.md").is_file());
        assert!(!app.dirty_since.is_some());

        // The editor accepts input immediately: autosave-style flush writes it.
        edit_draft(&mut app, "# 未命名便签\n\n第一行\n");
        app.flush_current().unwrap();
        assert_eq!(fs::read_to_string(vault.root.join("未命名便签.md")).unwrap(), "# 未命名便签\n\n第一行\n");

        app.create("未命名便签", None);
        assert_eq!(app.current, "未命名便签 2.md", "same-minute new notes get a unique filename");
    }

    #[test]
    fn rename_dialog_updates_current_or_listed_note_and_persists() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let old = app.current.clone();
        edit_draft(&mut app, "# 今日必做\n\n还没自动保存的草稿\n");

        app.begin_rename(&old);
        let dialog = app.rename.as_mut().expect("rename dialog should open");
        assert_eq!(dialog.buf, "今日必做");
        dialog.buf = "周五待办".into();
        app.confirm_rename();
        assert!(app.rename.is_none(), "successful rename closes the dialog");
        assert_eq!(app.current, "周五待办.md");
        assert!(app.dirty_since.is_none(), "draft is flushed before the file is renamed");
        assert!(!vault.root.join(&old).exists());
        assert_eq!(
            fs::read_to_string(vault.root.join("周五待办.md")).unwrap(),
            "# 周五待办\n\n还没自动保存的草稿\n"
        );
        assert!(!app.notes.iter().any(|n| n.path == old));
        assert!(app.notes.iter().any(|n| n.path == "周五待办.md"));
        // The pre-rename save went into history under the new path.
        assert!(!storage.list_history("周五待办.md").unwrap().is_empty());

        // Renaming another note from the sidebar list does not touch the current draft.
        let other = "关于笔记方式的一点想法.md";
        app.begin_rename(other);
        app.rename.as_mut().unwrap().buf = "笔记理念".into();
        app.confirm_rename();
        assert_eq!(app.current, "周五待办.md");
        assert!(vault.root.join("笔记理念.md").is_file());
        assert!(app.notes.iter().any(|n| n.path == "笔记理念.md" && n.name == "笔记理念"));
        assert!(!app.notes.iter().any(|n| n.path == other));

        // Empty names are rejected with an inline error; collisions keep both notes.
        app.begin_rename("笔记理念.md");
        app.rename.as_mut().unwrap().buf = "   ".into();
        app.confirm_rename();
        assert!(app.rename.is_some());
        app.rename.as_mut().unwrap().buf = "周五待办".into();
        app.confirm_rename();
        let d = app.rename.as_ref().expect("collision should keep the dialog open");
        assert!(d.error.as_deref().unwrap_or("").contains("同名"));
        assert!(vault.root.join("笔记理念.md").is_file());
        app.rename = None;
    }

    #[test]
    fn delete_from_list_moves_note_to_trash_and_undo_restores_it() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        let current = app.current.clone();
        let other = "关于笔记方式的一点想法.md";
        edit_draft(&mut app, "# 今日必做\n\n当前草稿\n");

        app.delete_note_by_path(other);
        assert!(!vault.root.join(other).exists(), "deleting a listed note flushes and removes it");
        assert!(!app.notes.iter().any(|n| n.path == other));
        assert_eq!(app.current, current, "deleting another note keeps the current editor open");
        assert!(app.undo_delete.is_some());

        app.undo_delete_last();
        assert!(vault.root.join(other).exists());
        assert!(app.notes.iter().any(|n| n.path == other));
        assert_eq!(app.current, current);
    }

    #[test]
    fn theme_setting_persists_and_all_notes_share_it() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let ctx2 = Context::default();
        let before = app.current.clone();
        app.set_theme(2);
        assert_eq!(app.theme().name, THEMES[2].name);
        assert_eq!(storage.load_settings().theme, 2);
        let reloaded = App::from_storage(&ctx2, storage.clone());
        assert_eq!(reloaded.theme_idx, 2, "theme survives a restart");
        assert_eq!(reloaded.current, before);

        // Switching notes never changes the global theme anymore.
        app.open("关于笔记方式的一点想法.md");
        assert_eq!(app.theme_idx, 2);
        app.activate_note(&app.notes[0].clone());
        assert_eq!(app.theme_idx, 2);
        app.set_theme(9);
        assert_eq!(app.theme_idx, 2, "out-of-range themes are ignored");
    }

    #[test]
    fn selection_highlight_has_readable_contrast_in_every_theme() {
        fn channel(v: f32) -> f32 {
            let v = v / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        }
        fn lum(c: (f32, f32, f32)) -> f32 {
            0.2126 * channel(c.0) + 0.7152 * channel(c.1) + 0.0722 * channel(c.2)
        }
        fn contrast(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
            let (la, lb) = (lum(a), lum(b));
            (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
        }
        let ctx = Context::default();
        for th in THEMES.iter() {
            apply_visuals(&ctx, th);
            let sel = ctx.style().visuals.selection.bg_fill;
            let a = sel.a() as f32 / 255.0;
            let blended = (
                th.primary.r() as f32 * a + th.bg.r() as f32 * (1.0 - a),
                th.primary.g() as f32 * a + th.bg.g() as f32 * (1.0 - a),
                th.primary.b() as f32 * a + th.bg.b() as f32 * (1.0 - a),
            );
            let text = (th.on_bg.r() as f32, th.on_bg.g() as f32, th.on_bg.b() as f32);
            let ratio = contrast(text, blended);
            assert!(
                ratio >= 4.5,
                "theme {} selection contrast {:.2} is too low (was the dark-teal default highlight)",
                th.name,
                ratio
            );
        }
    }
}
