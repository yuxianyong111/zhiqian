#![cfg_attr(not(test), windows_subsystem = "windows")]

mod assets;
mod autostart;
mod clock;
mod daily;
mod diff;
mod export;
mod hotkey;
mod markdown;
mod single_instance;
mod storage;
mod tray;
mod workbench;

use diff::{changed_count, diff_lines, DiffKind, DiffLine};
use eframe::egui;
use egui::{
    text::{CCursor, CCursorRange, LayoutJob, LayoutSection, TextFormat},
    Align, Align2, CentralPanel, Color32, Context, CornerRadius, Event, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Galley, Id, Key, LayerId, Layout, Margin, Order, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, TextureHandle, TextureOptions,
    TextureWrapMode, Ui, Vec2, ViewportCommand, WindowLevel,
};
use markdown::{Align as MdAlign, Block, BlockKind};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use storage::{
    count_tasks, display_title, folder_of, set_title_in_content, stem_of, toggle_task_in_content,
    ExternalState, HistoryEntry, Note, Settings, Storage, TrashEntry, CONTENT_WIDTH_CHOICES,
    FONT_SIZE_CHOICES, LINE_HEIGHT_CHOICES, LINE_LABELS, TIER_LABELS, WIDTH_LABELS,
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
    /// 木质手帐：木纹桌面 / 木纹侧栏、线圈便签卡、顶部线圈的主纸面、胶囊搜索框
    wood: bool,
}

const THEMES: [Theme; 6] = [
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
        wood: false,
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
        wood: false,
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
        wood: false,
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
        wood: false,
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
        wood: false,
    },
    // 第 6 套：木质手帐（v0.3.0）——深胡桃木桌面 + 浅色木纹侧栏 + 米色线圈便签纸
    Theme {
        name: "木质手帐",
        bg: Color32::from_rgb(246, 236, 214),
        surface: Color32::from_rgb(252, 245, 228),
        surface_variant: Color32::from_rgb(208, 174, 128),
        on_bg: Color32::from_rgb(56, 40, 26),
        on_surface: Color32::from_rgb(60, 44, 30),
        on_surface_variant: Color32::from_rgb(104, 76, 50),
        primary: Color32::from_rgb(200, 126, 58),
        accent: Color32::from_rgb(146, 80, 34),
        on_primary: Color32::from_rgb(255, 250, 240),
        secondary: Color32::from_rgb(118, 134, 92),
        outline: Color32::from_rgb(196, 168, 128),
        divider: Color32::from_rgb(222, 200, 168),
        date_text: Color32::from_rgb(110, 82, 56),
        search_bg: Color32::from_rgb(247, 238, 218),
        desk: Color32::from_rgb(118, 82, 52),
        is_dark: false,
        wood: true,
    },
];

fn theme_at(i: usize) -> &'static Theme {
    &THEMES[i.min(THEMES.len() - 1)]
}

/// Push the current palette into egui's own visuals (widgets, dialogs,
/// selection highlight) and unify dialog spacing / corners / button sizes.
fn apply_visuals(ctx: &Context, t: &Theme) {
    let mut v = if t.is_dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = t.bg;
    v.window_fill = t.surface;
    v.window_stroke = Stroke::new(1.0_f32, t.outline);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    let shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if t.is_dark { 140 } else { 44 }),
    };
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v.extreme_bg_color = t.bg;
    v.faint_bg_color = t.surface_variant;
    v.hyperlink_color = t.accent;
    // 选中文字：用主色的浅透明底 + 原文字色，避免 egui 默认深青底配深色字看不清
    v.selection.bg_fill = if t.is_dark { rgba(t.primary, 90) } else { rgba(t.primary, 120) };
    v.selection.stroke = Stroke::new(1.0_f32, t.accent);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.surface;
    w.noninteractive.weak_bg_fill = t.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.outline);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.on_bg);
    for (widget, fill, stroke) in [
        (&mut w.inactive, t.surface_variant, t.outline),
        (&mut w.hovered, rgba(t.primary, 46), t.accent),
        (&mut w.active, rgba(t.primary, 80), t.accent),
        (&mut w.open, rgba(t.primary, 46), t.accent),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, stroke);
        widget.fg_stroke = Stroke::new(1.0_f32, t.on_bg);
    }
    ctx.set_visuals(v);
    // 统一的对话框内边距、圆角按钮尺寸与标题字体
    ctx.style_mut(|s| {
        s.spacing.window_margin = Margin::same(18);
        s.spacing.item_spacing = Vec2::new(8.0, 8.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.spacing.interact_size = Vec2::new(40.0, 30.0);
        s.text_styles
            .insert(egui::TextStyle::Heading, FontId::new(17.0, FontFamily::Name("kai".into())));
    });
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

    // 楷体：标题与引用；缺字体时回退到雅黑 / 内置拉丁字体，避免 Name 字体族不存在
    let mut kai_list: Vec<String> = Vec::new();
    if let Some(d) = load("C:/Windows/Fonts/simkai.ttf") {
        fonts.font_data.insert("kai".into(), Arc::new(d));
        kai_list.push("kai".into());
    }
    let mut has_yahei = false;
    if let Some(d) = load("C:/Windows/Fonts/msyh.ttc").or_else(|| load("C:/Windows/Fonts/simhei.ttf")) {
        fonts.font_data.insert("yahei".into(), Arc::new(d));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "yahei".into());
        has_yahei = true;
    }
    if has_yahei {
        kai_list.push("yahei".into());
    }
    kai_list.push("Ubuntu-Light".into());
    fonts.families.insert(FontFamily::Name("kai".into()), kai_list);

    // 粗体：行内 **强调** 与表头；读屏时层次更清楚
    let mut bold_list: Vec<String> = Vec::new();
    if let Some(d) = load("C:/Windows/Fonts/msyhbd.ttc") {
        fonts.font_data.insert("yahei_bold".into(), Arc::new(d));
        bold_list.push("yahei_bold".into());
    }
    if has_yahei {
        bold_list.push("yahei".into());
    }
    bold_list.push("Ubuntu-Light".into());
    fonts.families.insert(FontFamily::Name("bold".into()), bold_list);

    let mono = fonts.families.get_mut(&FontFamily::Monospace).unwrap();
    if let Some(d) = load("C:/Windows/Fonts/consola.ttf") {
        fonts.font_data.insert("consola".into(), Arc::new(d));
        mono.insert(0, "consola".into());
    }
    // 等宽字体不含中文字形：把雅黑挂到等宽字体族的末尾兜底，避免差异预览/行内代码中的中文变成方框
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
        let kai = fonts.families.get(&FontFamily::Name("kai".into())).expect("kai family");
        assert_eq!(kai.last().map(String::as_str), Some("Ubuntu-Light"));
        let bold = fonts.families.get(&FontFamily::Name("bold".into())).expect("bold family");
        assert!(!bold.is_empty());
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

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn find_highlight(t: &Theme) -> Color32 {
    if t.is_dark {
        rgba(t.primary, 110)
    } else {
        rgba(t.primary, 135)
    }
}

/// Parse `[label](url)` or `[label](<url with (parens)>)` at the start of `s`.
/// Returns (label, url, consumed byte length).
fn parse_md_link(s: &str) -> Option<(String, String, usize)> {
    if !s.starts_with('[') {
        return None;
    }
    let close_br = s.find("](")?;
    if close_br == 0 {
        return None;
    }
    let label = &s[1..close_br];
    if label.contains('\n') {
        return None;
    }
    let rest = &s[close_br + 2..];
    let (url, par_end) = if let Some(after_angle) = rest.strip_prefix('<') {
        let close = after_angle.find('>')?;
        let after = after_angle[close + 1..].strip_prefix(')')?;
        (&after_angle[..close], rest.len() - after.len())
    } else {
        let close = rest.find(')')?;
        (&rest[..close], close + 1)
    };
    if url.is_empty() || url.contains('\n') || url.contains(' ') {
        return None;
    }
    Some((label.to_string(), url.to_string(), close_br + 2 + par_end))
}

/// Inline Markdown styling shared by the editor and the reading view.
///
/// In editor mode (`compact_links == false`) every source character is emitted
/// (markers are only dimmed) so the resulting galley's text equals the note
/// content byte-for-byte — TextEdit cursor/selection offsets stay correct.
/// In the reading view markers are dropped and links show only their label.
fn push_inline(
    job: &mut LayoutJob,
    s: &str,
    fmt: TextFormat,
    base: FontId,
    mono: FontId,
    compact_links: bool,
    t: &Theme,
) {
    let marker_fmt = TextFormat {
        font_id: base.clone(),
        color: rgba(t.date_text, 190),
        ..fmt.clone()
    };
    let mut i = 0usize;
    while i < s.len() {
        let rest = &s[i..];
        if rest.starts_with("**") {
            if let Some(end) = rest[2..].find("**") {
                let inner = &rest[2..2 + end];
                let mut bf = fmt.clone();
                bf.font_id = bold(base.size);
                if compact_links {
                    job.append(inner, 0.0, bf);
                } else {
                    job.append("**", 0.0, marker_fmt.clone());
                    job.append(inner, 0.0, bf);
                    job.append("**", 0.0, marker_fmt.clone());
                }
                i += 2 + end + 2;
                continue;
            }
        }
        if rest.starts_with('`') {
            if let Some(end) = rest[1..].find('`') {
                let inner = &rest[1..1 + end];
                let cf = TextFormat {
                    font_id: mono.clone(),
                    color: t.accent,
                    background: rgba(t.on_bg, 20),
                    ..fmt.clone()
                };
                if compact_links {
                    if !inner.is_empty() {
                        job.append(inner, 0.0, cf);
                    }
                } else {
                    job.append("`", 0.0, marker_fmt.clone());
                    job.append(inner, 0.0, cf);
                    job.append("`", 0.0, marker_fmt.clone());
                }
                i += 2 + end;
                continue;
            }
        }
        if rest.starts_with('[') {
            if let Some((label, url, consumed)) = parse_md_link(rest) {
                let mut lf = fmt.clone();
                lf.font_id = base.clone();
                lf.color = t.accent;
                lf.underline = Stroke::new(1.0_f32, rgba(t.accent, 130));
                if compact_links {
                    job.append(&label, 0.0, lf);
                } else {
                    job.append("[", 0.0, marker_fmt.clone());
                    job.append(&label, 0.0, lf);
                    job.append("](", 0.0, marker_fmt.clone());
                    let mut uf = fmt.clone();
                    uf.color = t.date_text;
                    job.append(&url, 0.0, uf);
                    job.append(")", 0.0, marker_fmt.clone());
                }
                i += consumed;
                continue;
            }
        }
        if rest.starts_with('*') && !rest.starts_with("**") {
            if let Some(end) = rest[1..].find('*') {
                let inner = &rest[1..1 + end];
                if !inner.is_empty() && !inner.starts_with(' ') {
                    let mut itf = fmt.clone();
                    itf.font_id = kai(base.size);
                    let mut kf = itf.clone();
                    kf.font_id = kai(base.size);
                    if compact_links {
                        job.append(inner, 0.0, itf);
                    } else {
                        job.append("*", 0.0, marker_fmt.clone());
                        job.append(inner, 0.0, itf);
                        job.append("*", 0.0, marker_fmt.clone());
                    }
                    i += 2 + end;
                    continue;
                }
            }
        }
        let ch = rest.chars().next().unwrap();
        job.append(&rest[..ch.len_utf8()], 0.0, fmt.clone());
        i += ch.len_utf8();
    }
}

/// Re-split a layout job's sections so every `query` occurrence gets `bg`.
/// Works on the galley's own text, so it is safe for both editor and read views.
fn highlight_job(job: &mut LayoutJob, query: &str, bg: Color32) {
    if query.is_empty() || job.sections.is_empty() {
        return;
    }
    let matches = markdown::find_matches(&job.text, query);
    if matches.is_empty() {
        return;
    }
    let mut out: Vec<LayoutSection> = Vec::with_capacity(job.sections.len() + matches.len() * 2);
    for sec in job.sections.drain(..) {
        let s = sec.byte_range.start;
        let e = sec.byte_range.end;
        let mut cursor = s;
        for &(ms, me) in &matches {
            if me <= s || ms >= e {
                continue;
            }
            let a = ms.max(s);
            let b = me.min(e);
            if a > cursor {
                out.push(LayoutSection {
                    leading_space: sec.leading_space,
                    byte_range: cursor..a,
                    format: sec.format.clone(),
                });
            }
            let mut fmt = sec.format.clone();
            fmt.background = bg;
            out.push(LayoutSection { leading_space: 0.0, byte_range: a..b, format: fmt });
            cursor = b;
        }
        if cursor < e {
            out.push(LayoutSection {
                leading_space: 0.0,
                byte_range: cursor..e,
                format: sec.format.clone(),
            });
        }
    }
    job.sections = out;
}

#[derive(Clone, Copy)]
struct MdStyle {
    base: f32,
    line_mul: f32,
}

/// Editor-mode Markdown layout. Every source character is preserved in the
/// job (markers are dimmed/invisible but keep their width) so egui's cursor,
/// selection and undo logic line up with the raw `.md` text.
fn md_galley(
    ctx: &Context,
    text: &str,
    wrap_width: f32,
    style: MdStyle,
    query: &str,
    t: &Theme,
) -> Arc<Galley> {
    let base_size = style.base;
    let mut job = LayoutJob::default();
    let base = FontId::proportional(base_size);
    let mono = FontId::monospace(base_size * 0.86);
    let mut in_code = false;
    let mut first = true;
    for line in text.split_inclusive('\n') {
        let raw = line.trim_end_matches('\n');
        let nl = line.ends_with('\n');
        let mut fmt = TextFormat {
            font_id: base.clone(),
            color: t.on_bg,
            line_height: Some(base_size * style.line_mul),
            ..Default::default()
        };
        if first {
            first = false;
            if raw.starts_with("# ") {
                let hidden = TextFormat {
                    font_id: base.clone(),
                    color: Color32::TRANSPARENT,
                    line_height: Some(1.0),
                    ..Default::default()
                };
                job.append(raw, 0.0, hidden.clone());
                if nl {
                    job.append("\n", 0.0, hidden);
                }
                continue;
            }
        }
        if raw.trim_start().starts_with("```") {
            in_code = !in_code;
            fmt.font_id = mono.clone();
            fmt.color = t.date_text;
            fmt.line_height = Some(base_size * style.line_mul * 0.82);
            fmt.background = rgba(t.on_bg, 10);
            job.append(raw, 0.0, fmt.clone());
            if nl {
                job.append("\n", 0.0, fmt);
            }
            continue;
        }
        if in_code {
            fmt.font_id = mono.clone();
            fmt.color = t.on_surface;
            fmt.line_height = Some(base_size * style.line_mul * 0.92);
            fmt.background = rgba(t.on_bg, 16);
            job.append(raw, 0.0, fmt.clone());
            if nl {
                job.append("\n", 0.0, fmt);
            }
            continue;
        }
        if raw.trim() == "---" {
            fmt.color = Color32::TRANSPARENT;
            job.append(raw, 0.0, fmt.clone());
            if nl {
                job.append("\n", 0.0, fmt);
            }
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
            let size = match level {
                1 => base_size * 1.62,
                2 => base_size * 1.34,
                _ => base_size * 1.12,
            };
            let title_font = kai(size);
            job.append(&raw[..plen], 0.0, TextFormat {
                font_id: FontId::proportional(base_size * 0.8),
                color: rgba(t.accent, 110),
                line_height: Some(size * 1.42),
                ..Default::default()
            });
            push_inline(
                &mut job,
                &raw[plen..],
                TextFormat {
                    font_id: title_font,
                    color: if level == 3 { t.accent } else { t.on_bg },
                    line_height: Some(size * 1.42),
                    ..Default::default()
                },
                FontId::new(size, FontFamily::Proportional),
                mono.clone(),
                false,
                t,
            );
            if nl {
                job.append("\n", 0.0, fmt);
            }
            continue;
        }
        if raw.starts_with("> ") || raw == ">" {
            let plen = if raw.starts_with("> ") { 2 } else { 1 };
            job.append(&raw[..plen], 0.0, TextFormat { color: t.accent, ..fmt.clone() });
            push_inline(
                &mut job,
                &raw[plen..],
                TextFormat {
                    font_id: kai(base_size * 1.02),
                    color: t.on_surface_variant,
                    ..fmt.clone()
                },
                FontId::new(base_size * 1.02, FontFamily::Proportional),
                mono.clone(),
                false,
                t,
            );
            if nl {
                job.append("\n", 0.0, fmt);
            }
            continue;
        }
        // 待办：标记字符保持透明但仍占位，真实方框由渲染阶段覆盖在 "- [ ] " 上
        if let Some(rest) = raw.strip_prefix("- [ ] ") {
            let hidden = TextFormat { color: Color32::TRANSPARENT, ..fmt.clone() };
            job.append("- [ ] ", 0.0, hidden);
            push_inline(&mut job, rest, fmt.clone(), base.clone(), mono.clone(), false, t);
            if nl {
                job.append("\n", 0.0, fmt);
            }
            continue;
        }
        if let Some(rest) = raw
            .strip_prefix("- [x] ")
            .or_else(|| raw.strip_prefix("- [X] "))
        {
            let hidden = TextFormat { color: Color32::TRANSPARENT, ..fmt.clone() };
            job.append(&raw[..6], 0.0, hidden);
            push_inline(
                &mut job,
                rest,
                TextFormat {
                    color: t.date_text,
                    strikethrough: Stroke::new(1.0_f32, t.date_text),
                    ..fmt.clone()
                },
                base.clone(),
                mono.clone(),
                false,
                t,
            );
            if nl {
                job.append("\n", 0.0, fmt);
            }
            continue;
        }
        if raw.starts_with("- ") || raw.starts_with("* ") || raw.starts_with("+ ") {
            job.append(&raw[..2], 0.0, TextFormat { color: t.accent, ..fmt.clone() });
            push_inline(&mut job, &raw[2..], fmt.clone(), base.clone(), mono.clone(), false, t);
            if nl {
                job.append("\n", 0.0, fmt);
            }
            continue;
        }
        let digits = raw.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=3).contains(&digits) {
            let rest = &raw[digits..];
            let sep = if rest.starts_with(". ") || rest.starts_with(") ") { 2 } else { 0 };
            if sep == 2 {
                job.append(&raw[..digits + 2], 0.0, TextFormat { color: t.accent, ..fmt.clone() });
                push_inline(&mut job, &raw[digits + 2..], fmt.clone(), base.clone(), mono.clone(), false, t);
                if nl {
                    job.append("\n", 0.0, fmt);
                }
                continue;
            }
        }
        push_inline(&mut job, raw, fmt.clone(), base.clone(), mono.clone(), false, t);
        if nl {
            job.append("\n", 0.0, fmt);
        }
    }
    highlight_job(&mut job, query, find_highlight(t));
    job.wrap.max_width = wrap_width;
    ctx.fonts(|f| f.layout_job(job))
}

/// Build a read-only inline layout job with `compact_links` behaviour for the
/// reading view blocks.
#[allow(clippy::too_many_arguments)]
fn inline_job(
    text: &str,
    base_font: FontId,
    mono_size: f32,
    line_mul: f32,
    color: Color32,
    compact_links: bool,
    query: &str,
    t: &Theme,
) -> LayoutJob {
    let fmt = TextFormat {
        font_id: base_font.clone(),
        color,
        line_height: Some(base_font.size * line_mul),
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    let mono = FontId::monospace(mono_size);
    push_inline(&mut job, text, fmt, base_font, mono, compact_links, t);
    if !query.is_empty() {
        highlight_job(&mut job, query, find_highlight(t));
    }
    job
}

#[allow(clippy::too_many_arguments)]
fn inline_galley(
    ctx: &Context,
    text: &str,
    wrap: f32,
    base_font: FontId,
    mono_size: f32,
    line_mul: f32,
    color: Color32,
    compact_links: bool,
    query: &str,
    t: &Theme,
) -> Arc<Galley> {
    let mut job = inline_job(text, base_font, mono_size, line_mul, color, compact_links, query, t);
    job.wrap.max_width = wrap;
    ctx.fonts(|f| f.layout_job(job))
}

fn plain_galley(
    ctx: &Context,
    text: &str,
    wrap: f32,
    font: FontId,
    line_height: f32,
    color: Color32,
    query: &str,
    t: &Theme,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(
        text.to_string(),
        font,
        color,
        wrap,
    );
    for sec in &mut job.sections {
        sec.format.line_height = Some(line_height);
    }
    if !query.is_empty() {
        highlight_job(&mut job, query, find_highlight(t));
    }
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
    // 列表卡片等没有逐行基线的场景：不画横线
    let _ = lines;
    paint_paper_ruled(painter, rect, color, noise, None, tape, fold, t)
}

/// 纸面横线的几何参数：逐行基线由编辑器上一帧的真实排版给出。
#[derive(Clone, Copy, Debug)]
struct Ruled<'a> {
    /// 每一行文字基线所在的屏幕 y
    ys: &'a [f32],
}

impl<'a> Ruled<'a> {
    fn new(ys: &'a [f32]) -> Self {
        Self { ys }
    }
}

/// `ruled` 给出横线参数时，横线从正文首行开始、按行距重复，写到线上时才对得齐。
fn paint_paper_ruled<'a>(
    painter: &egui::Painter,
    rect: Rect,
    color: Color32,
    noise: &TextureHandle,
    ruled: Option<Ruled<'a>>,
    tape: bool,
    fold: bool,
    t: &Theme,
) {
    let tape = tape && !t.wood;
    let fold = fold && !t.wood;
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
    if let Some(r) = ruled {
        // 逐行按真实基线画线，不再靠固定间距推算，避免累积错位
        let mut last_gap = 0.0_f32;
        let mut last_y = f32::NAN;
        for y in r.ys.iter().copied() {
            if y > rect.bottom() - 12.0 {
                break;
            }
            if y < rect.top() + 4.0 {
                continue;
            }
            if !last_y.is_nan() && y > last_y {
                last_gap = y - last_y;
            }
            last_y = y;
            painter.line_segment(
                [pos2(rect.left() + 40.0, y), pos2(rect.right() - 40.0, y)],
                Stroke::new(1.0_f32, rgba(t.on_bg, 26)),
            );
        }
        // 正文只有几行时，信纸空白处继续按同样的行距铺满，纸面才完整
        if !last_y.is_nan() && last_gap > 4.0 {
            let mut y = last_y + last_gap;
            while y < rect.bottom() - 12.0 {
                painter.line_segment(
                    [pos2(rect.left() + 40.0, y), pos2(rect.right() - 40.0, y)],
                    Stroke::new(1.0_f32, rgba(t.on_bg, 26)),
                );
                y += last_gap;
            }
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
        painter.line_segment([p[0], p[1]], Stroke::new(1.0_f32, fold_line));
    }
    if t.wood {
        // 木质手帐：主纸面顶部做成线圈本——一排打孔 + 金属线圈环
        let usable = (rect.width() - 136.0).max(80.0);
        let n = ((usable / 27.0).floor().max(6.0)) as usize;
        let step = usable / n as f32;
        let ring = Color32::from_rgb(92, 68, 46);
        let ring_hi = rgba(Color32::from_rgb(236, 216, 182), 150);
        let hole = rgba(Color32::from_rgb(60, 44, 30), 88);
        for i in 0..=n {
            let cx = rect.left() + 68.0 + step * i as f32;
            painter.circle_filled(pos2(cx, rect.top() + 14.0), 3.4, hole);
            let c = pos2(cx, rect.top() + 3.0);
            let shape = ellipse_pts(c, 6.8, 10.0);
            painter.add(Shape::closed_line(shape, Stroke::new(2.3_f32, ring)));
            painter.add(Shape::closed_line(
                ellipse_pts(pos2(c.x - 1.3, c.y - 0.9), 4.2, 7.6),
                Stroke::new(0.9_f32, ring_hi),
            ));
        }
    }
    painter.rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0_f32, t.outline), StrokeKind::Inside);
}

fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

fn ellipse_pts(center: Pos2, rx: f32, ry: f32) -> Vec<Pos2> {
    (0..24)
        .map(|i| {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            center + Vec2::new(a.cos() * rx, a.sin() * ry)
        })
        .collect()
}

/// 程序化木纹：底色 + 沿水平方向起伏的长纹 + 细纹 + 两处木节。
/// 只依赖 painter，不需要贴图；`alpha` 控制纹路深浅，`seed` 让不同面板纹路错开。
fn paint_wood(
    painter: &egui::Painter,
    rect: Rect,
    base: Color32,
    dark: Color32,
    light: Color32,
    alpha: u8,
    seed: f32,
) {
    painter.rect_filled(rect, CornerRadius::ZERO, base);
    if rect.height() < 4.0 || rect.width() < 8.0 {
        return;
    }
    let mut y = rect.top() + 4.0;
    let mut i = 0u32;
    while y < rect.bottom() + 4.0 {
        let phase = seed + i as f32 * 0.83;
        let amp = 2.0 + ((i * 7) % 5) as f32 * 0.85;
        let freq = 0.0055 + ((i * 3) % 4) as f32 * 0.0016;
        let mut pts: Vec<Pos2> = Vec::new();
        let mut x = rect.left() - 6.0;
        while x <= rect.right() + 8.0 {
            let dy = (x * freq + phase).sin() * amp + (x * freq * 2.6 + phase * 1.4).sin() * amp * 0.35;
            pts.push(pos2(x, y + dy));
            x += 13.0;
        }
        let is_dark = i % 3 != 0;
        let col = if is_dark { rgba(dark, alpha) } else { rgba(light, (alpha as f32 * 0.55) as u8) };
        let w = if i % 7 == 0 { 1.7_f32 } else { 1.0_f32 };
        painter.add(Shape::line(pts, Stroke::new(w, col)));
        y += 9.0 + ((i * 5) % 4) as f32 * 2.4;
        i += 1;
    }
    // 木节：两处同心椭圆
    let knots = [(0.74_f32, 0.22_f32), (0.16, 0.74)];
    for (k, (fx, fy)) in knots.iter().enumerate() {
        let c = pos2(rect.left() + rect.width() * fx, rect.top() + rect.height() * fy);
        for r in 0..3 {
            let rx = 30.0 - r as f32 * 8.0;
            let ry = 10.0 - r as f32 * 2.3;
            let pts = ellipse_pts(c + Vec2::new(k as f32 * 10.0 - 5.0, r as f32 * 1.5), rx, ry);
            painter.add(Shape::closed_line(pts, Stroke::new(1.3_f32, rgba(dark, (alpha as f32 * 0.9) as u8))));
        }
    }
}

/// 木质手帐主题下侧栏便签卡的三档米色纸（按便签序号轮换，像不同批次的便签纸）。
const HANDBOOK_PAPER: [(u8, u8, u8); 3] = [(250, 242, 220), (247, 234, 208), (252, 236, 222)];

/// 侧栏的线圈便签卡：米色纸 + 左侧打孔线圈 + 多层投影 + 选中/悬停描边。
fn paint_handbook_card(
    painter: &egui::Painter,
    rect: Rect,
    paper_idx: usize,
    active: bool,
    hovered: bool,
    t: &Theme,
    noise: Option<&TextureHandle>,
) {
    for (pad, dy, a) in [(9.0_f32, 4.0_f32, 24u8), (4.5, 2.0, 32u8), (1.5, 1.0, 44u8)] {
        painter.rect_filled(
            rect.expand(pad).translate(Vec2::new(0.0, dy)),
            CornerRadius::same(6),
            rgba(Color32::from_rgb(38, 24, 12), a),
        );
    }
    let (r, g, b) = HANDBOOK_PAPER[paper_idx % HANDBOOK_PAPER.len()];
    let base = if active { Color32::from_rgb(255, 249, 234) } else { Color32::from_rgb(r, g, b) };
    let cr = CornerRadius::same(5);
    painter.rect_filled(rect, cr, base);
    if let Some(tex) = noise {
        painter.image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(rect.width() / 128.0, rect.height() / 128.0)),
            Color32::from_white_alpha(16),
        );
    }
    // 左侧装订：打孔 + 线圈环（带一点高光）
    let hole_x = rect.left() + 14.0;
    let ring = Color32::from_rgb(86, 62, 40);
    let mut y = rect.top() + 13.0;
    while y < rect.bottom() - 7.0 {
        painter.circle_filled(pos2(hole_x, y), 2.7, rgba(Color32::from_rgb(52, 36, 22), 125));
        let c = pos2(rect.left() + 5.5, y);
        painter.add(Shape::closed_line(ellipse_pts(c, 7.4, 4.0), Stroke::new(2.1_f32, ring)));
        painter.add(Shape::closed_line(
            ellipse_pts(pos2(c.x - 0.6, c.y - 1.0), 5.0, 2.1),
            Stroke::new(0.9_f32, rgba(Color32::from_rgb(236, 214, 180), 130)),
        ));
        y += 15.0;
    }
    if active {
        painter.rect_stroke(rect, cr, Stroke::new(1.5_f32, t.accent), StrokeKind::Inside);
    } else if hovered {
        painter.rect_stroke(rect, cr, Stroke::new(1.0_f32, rgba(t.on_bg, 72)), StrokeKind::Inside);
    } else {
        painter.rect_stroke(rect, cr, Stroke::new(1.0_f32, rgba(t.on_bg, 32)), StrokeKind::Inside);
    }
}

/// 五角星顶点（尖朝上）。
fn star_points(center: Pos2, r: f32) -> Vec<Pos2> {
    (0..10)
        .map(|i| {
            let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.44 };
            center + Vec2::new(ang.cos() * rr, ang.sin() * rr)
        })
        .collect()
}

/// 星标：收藏时为实心金色，未收藏时是淡描边；悬停加深。
fn paint_star(painter: &egui::Painter, center: Pos2, r: f32, filled: bool, hot: bool, t: &Theme) {
    let pts = star_points(center, r);
    if filled {
        let fill = if hot { t.accent } else { t.primary };
        painter.add(Shape::Path(egui::epaint::PathShape {
            points: pts,
            closed: true,
            fill,
            stroke: Stroke::new(1.0_f32, t.accent).into(),
        }));
    } else {
        let col = if hot { t.on_bg } else { rgba(t.on_surface_variant, 165) };
        painter.add(Shape::closed_line(pts, Stroke::new(1.15_f32, col)));
    }
}

fn rot_around(p: Pos2, c: Pos2, ang: f32) -> Pos2 {
    let v = p - c;
    let (s, cos) = ang.sin_cos();
    c + Vec2::new(v.x * cos - v.y * s, v.x * s + v.y * cos)
}

/// 撕纸动效时长（毫秒）。超过后真正把便签移入回收站。
const TEAR_MS: u64 = 620;

/// 设置面板左侧的分类（顺序即显示顺序）。
const SETTINGS_TABS: [&str; 5] = ["外观主题", "显示与排版", "界面与托盘", "快捷键", "数据"];

/// 正在播放的“撕掉便签”动效。`rect` 是触发瞬间该便签卡在屏幕上的位置。
#[derive(Clone, Debug)]
struct TearAnim {
    path: String,
    started: Instant,
    rect: Rect,
    seed: u32,
    paper: usize,
}

/// 撕纸动效：卡片先微微提起 → 锯齿裂口自上而下推进 → 上片向上飘走、下片旋转坠落并淡出。
fn paint_tear(painter: &egui::Painter, rect: Rect, started: Instant, seed: u32, paper_idx: usize, t: &Theme) {
    let prog = (started.elapsed().as_secs_f32() / (TEAR_MS as f32 / 1000.0)).clamp(0.0, 1.0);
    if prog >= 1.0 || rect.width() < 24.0 || rect.height() < 16.0 {
        return;
    }
    let ease = |x: f32| 1.0 - (1.0 - x) * (1.0 - x);
    let lift = (prog / 0.14).min(1.0);
    let split = ((prog - 0.10) / 0.40).clamp(0.0, 1.0);
    let fall = ((prog - 0.44) / 0.56).clamp(0.0, 1.0);
    let ease_fall = ease(fall);

    let (r, g, b) = HANDBOOK_PAPER[paper_idx % HANDBOOK_PAPER.len()];
    let paper = Color32::from_rgb(r, g, b);
    let shadow = Color32::from_rgb(38, 24, 12);

    // 提起阶段：卡片整体略微上浮，带一点要撕开前的抖动
    let lift_y = -4.0 * lift * (1.0 - ease_fall);
    let jitter = if split > 0.0 && fall <= 0.0 { (prog * 78.0).sin() * 0.7 } else { 0.0 };
    let base = rect.translate(Vec2::new(jitter, lift_y));

    // 纸面上的“字迹”：标题、摘要与日期各一条示意线，让撕下的纸片仍看得出是一张写过的便签
    let ink_lines = [
        (pos2(base.left() + 26.0, base.top() + 24.0), pos2(base.left() + 96.0, base.top() + 24.0), 2.4_f32, Color32::from_rgb(64, 46, 30)),
        (pos2(base.left() + 26.0, base.top() + 45.0), pos2(base.left() + 130.0, base.top() + 45.0), 1.4, Color32::from_rgb(128, 100, 72)),
        (pos2(base.right() - 52.0, base.bottom() - 15.0), pos2(base.right() - 26.0, base.bottom() - 15.0), 1.3, Color32::from_rgb(150, 122, 92)),
    ];
    let faded = |c: Color32, a: f32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * a.clamp(0.0, 1.0)) as u8);
    if split <= 0.0 {
        painter.rect_filled(base.expand(7.0).translate(Vec2::new(0.0, 5.0)), CornerRadius::same(7), rgba(shadow, 26));
        painter.rect_filled(base.expand(3.0).translate(Vec2::new(0.0, 3.0)), CornerRadius::same(6), rgba(shadow, 34));
        painter.rect_filled(base, CornerRadius::same(5), paper);
        for (a, b, w, c) in ink_lines {
            painter.line_segment([a, b], Stroke::new(w, c));
        }
        painter.rect_stroke(base, CornerRadius::same(5), Stroke::new(1.0_f32, rgba(t.on_bg, 36)), StrokeKind::Inside);
        return;
    }

    // 锯齿裂口：固定随机折线，随 split 自上而下扫过卡片
    const N: usize = 14;
    let y_line = base.top() + base.height() * split;
    let jag: Vec<Pos2> = (0..=N)
        .map(|i| {
            let h = seed.wrapping_add(i as u32 * 37).wrapping_mul(2654435761) >> 24;
            let dir = if i % 2 == 0 { -1.0_f32 } else { 1.0 };
            let zig = dir * (2.6 + (h % 5) as f32 * 1.15);
            pos2(base.left() + base.width() * i as f32 / N as f32, (y_line + zig).clamp(base.top(), base.bottom()))
        })
        .collect();

    let alpha_u = (1.0 - ((prog - 0.66) / 0.34).clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let alpha_l = (1.0 - ((prog - 0.50) / 0.42).clamp(0.0, 1.0)).clamp(0.0, 1.0);

    // 上半片：绕左上角逆时针掀起，向左上方飘走
    let pivot_up = base.left_top();
    let ang_up = -0.05 * ease(split) - 0.22 * ease_fall;
    let drift_u = Vec2::new(-30.0 * ease_fall - 3.0 * ease(split), -36.0 * ease_fall - 2.0 * ease(split));
    let mut upper_pts: Vec<Pos2> = vec![base.left_top(), base.right_top()];
    upper_pts.extend(jag.iter().rev().copied());
    let upper: Vec<Pos2> = upper_pts.into_iter().map(|p| rot_around(p, pivot_up, ang_up) + drift_u).collect();

    // 下半片：绕右下角顺时针翻转，加速坠落
    let pivot_dn = base.right_bottom();
    let ang_dn = 0.02 * ease(split) + 0.20 * ease_fall;
    let drift_l = Vec2::new(10.0 * ease_fall, 26.0 * ease_fall + 70.0 * ease_fall * ease_fall);
    let mut lower_pts: Vec<Pos2> = jag.clone();
    lower_pts.push(base.right_bottom());
    lower_pts.push(base.left_bottom());
    let lower: Vec<Pos2> = lower_pts.into_iter().map(|p| rot_around(p, pivot_dn, ang_dn) + drift_l).collect();

    let torn_edge = |a: f32| rgba(Color32::from_rgb(255, 251, 240), (210.0 * a) as u8);
    let ink = |a: f32| rgba(Color32::from_rgb(96, 70, 44), (150.0 * a) as u8);

    // 先画下片（带投影），再画上片，让上片压在上面
    if alpha_l > 0.01 {
        let sh: Vec<Pos2> = lower.iter().map(|p| *p + Vec2::new(2.0, 6.0)).collect();
        painter.add(Shape::Path(egui::epaint::PathShape {
            points: sh,
            closed: true,
            fill: rgba(shadow, (40.0 * alpha_l) as u8),
            stroke: Stroke::NONE.into(),
        }));
        painter.add(Shape::Path(egui::epaint::PathShape {
            points: lower.clone(),
            closed: true,
            fill: rgba(paper, (255.0 * alpha_l) as u8),
            stroke: Stroke::new(1.0_f32, ink(alpha_l)).into(),
        }));
        // 撕开处的纤维白边
        let edge: Vec<Pos2> = jag.iter().map(|p| rot_around(*p, pivot_dn, ang_dn) + drift_l).collect();
        painter.add(Shape::line(edge, Stroke::new(1.3_f32, torn_edge(alpha_l))));
    }
    if alpha_u > 0.01 {
        let sh: Vec<Pos2> = upper.iter().map(|p| *p + Vec2::new(1.5, 5.0)).collect();
        painter.add(Shape::Path(egui::epaint::PathShape {
            points: sh,
            closed: true,
            fill: rgba(shadow, (34.0 * alpha_u) as u8),
            stroke: Stroke::NONE.into(),
        }));
        painter.add(Shape::Path(egui::epaint::PathShape {
            points: upper,
            closed: true,
            fill: rgba(paper, (255.0 * alpha_u) as u8),
            stroke: Stroke::new(1.0_f32, ink(alpha_u)).into(),
        }));
        let edge: Vec<Pos2> = jag.iter().map(|p| rot_around(*p, pivot_up, ang_up) + drift_u).collect();
        painter.add(Shape::line(edge, Stroke::new(1.3_f32, torn_edge(alpha_u))));
    }
    // 字迹随所在的纸片一起旋转/飘落：裂口上方的线画在上片，下方的线画在下片
    for (a, b, w, c) in ink_lines {
        let mid_y = (a.y + b.y) * 0.5;
        if mid_y <= y_line {
            if alpha_u > 0.01 {
                let ta = rot_around(a, pivot_up, ang_up) + drift_u;
                let tb = rot_around(b, pivot_up, ang_up) + drift_u;
                painter.line_segment([ta, tb], Stroke::new(w * 0.8, faded(c, alpha_u)));
            }
        } else if alpha_l > 0.01 {
            let ta = rot_around(a, pivot_dn, ang_dn) + drift_l;
            let tb = rot_around(b, pivot_dn, ang_dn) + drift_l;
            painter.line_segment([ta, tb], Stroke::new(w * 0.8, faded(c, alpha_l)));
        }
    }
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
    settings: Settings,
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
    logo: Option<TextureHandle>,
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
    // 回收站页面
    trash_open: bool,
    trash_entries: Vec<TrashEntry>,
    trash_count: usize,
    trash_error: Option<String>,
    trash_confirm_delete: Option<(String, Instant)>,
    trash_confirm_empty_until: Option<Instant>,
    // 文内查找（Ctrl+F）
    find_open: bool,
    find_query: String,
    find_focus: bool,
    find_index: usize,
    find_pending_scroll: bool,
    // 星标收藏（.zhiqian/pins.json）与列表卡片位置（供撕纸动效定位）
    pins: Vec<String>,
    card_rects: std::collections::HashMap<String, Rect>,
    // 撕纸删除动效
    tear: Option<TearAnim>,
    // 编辑页头部“⋯”菜单（历史版本 / 星标）
    more_open: bool,
    // 开机自启当前状态（以注册表为准，打开设置时刷新）
    autostart: bool,
    // 编辑器焦点与光标（用于粘贴网址转 Markdown 链接）
    editor_focus: bool,
    editor_sel: Option<(usize, usize)>,
    /// 从托盘/显式退出触发的关闭不受“关闭时最小化到托盘”影响
    force_close: bool,
    /// 已处理过的全局热键序号（每个序号只聚焦一次编辑器）
    last_hotkey_seq: u64,
    /// 热键呼出的时刻，用于决定何时停止“保持前台”
    summon_hold_started: Option<Instant>,
    /// 上一帧正文首行的屏幕 y，供纸面横线对齐（纸面先于正文绘制）
    body_top_hint: Option<f32>,
    /// 上一帧每一行文字的基线（屏幕 y），纸面横线据此逐行绘制
    rule_baselines: Vec<f32>,
    /// 设置面板当前分类
    settings_tab: usize,
    /// 正在录制新的呼出快捷键
    hotkey_recording: bool,
    /// 录制过程中已按下的组合键（用于回显）
    hotkey_pending: Option<hotkey::HotkeyCombo>,
    /// 导出对话框是否打开
    export_open: bool,
    /// 导出格式
    export_format: export::ExportFormat,
    /// 导出范围：true = 全部便签，false = 当前便签
    export_all: bool,
    /// 导出失败时的提示
    export_error: Option<String>,
    // ---------- 今日工作台（v0.6）----------
    /// 当前主舞台显示今日工作台还是普通便签编辑器。
    today_view: bool,
    /// 正在查看的日期 `YYYY-MM-DD`，默认是本地今天。
    today_key: String,
    /// 所选日期的完整 Markdown 日志（`.zhiqian/daily/<date>.md`）。
    today_log: String,
    /// 正在看真实今天；跨过午夜时自动切到新的一天。手动回看历史时为 false。
    today_following: bool,
    /// 最近一条被删除的今日记录，供 6 秒内原地撤销。
    today_deleted: Option<workbench::DeletedToday>,
    /// 收件箱 `收件箱.md` 的完整内容（长期积压）。
    inbox_log: String,
    /// 当天思路整理 `thoughts/<date>.md` 的完整内容。
    thoughts_log: String,
    /// 三栏中正在编辑的 (栏目, 下标)，以及编辑缓冲。
    today_editing_col: Option<(workbench::Column, usize)>,
    today_edit_buf: String,
    today_edit_focus: bool,
    /// 首页速记框里的草稿。
    today_capture: String,
    /// 下一帧把焦点放进速记框。
    today_focus: bool,
    /// 收件箱卡片是否处于悬停（决定是否露出转换按钮）。
    inbox_hovered: Option<usize>,
    /// 隐藏今日待办里的已完成项。
    hide_done_tasks: bool,
    /// 收工整理对话框是否打开。
    review_open: bool,
}

/// 呼出后维持前台的时长，与 `hotkey::FOCUS_HOLD` 保持一致。
fn hotkey_hold_window() -> Duration {
    Duration::from_millis(3500)
}

/// 侧栏列表排序：星标按收藏顺序置顶，其余按最近修改倒序，同时间按路径稳定排序。
fn note_list_order(a: &Note, b: &Note, pins: &[String]) -> std::cmp::Ordering {
    let pa = pins.iter().position(|p| p == &a.path);
    let pb = pins.iter().position(|p| p == &b.path);
    match (pa, pb) {
        (Some(ia), Some(ib)) => ia.cmp(&ib).then_with(|| b.updated_at.cmp(&a.updated_at)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b.updated_at.cmp(&a.updated_at).then_with(|| a.path.cmp(&b.path)),
    }
}

/// 搜索命中时，从正文里截取关键词周围的一小段，作为卡片上的“命中上下文”。
/// 返回 (片段, 关键词在片段中的字节区间)，便于高亮。
fn match_snippet(md: &str, kw: &str) -> Option<(String, (usize, usize))> {
    if kw.is_empty() {
        return None;
    }
    let lower = md.to_lowercase();
    let pos = lower.find(kw)?;
    // 以字符为单位向前后各展开一段，避免切在半个汉字上
    let chars: Vec<char> = md.chars().collect();
    let mut acc = 0usize;
    let mut hit_char = 0usize;
    for (i, c) in chars.iter().enumerate() {
        if acc >= pos {
            hit_char = i;
            break;
        }
        acc += c.len_utf8();
    }
    let kw_chars = kw.chars().count().max(1);
    let start = hit_char.saturating_sub(12);
    let end = (hit_char + kw_chars + 24).min(chars.len());
    let mut frag: String = chars[start..end].iter().collect();
    // 去掉换行，压成一行更像摘要
    frag = frag.replace('\n', " ").replace('\r', "");
    let frag_trim = frag.trim_start();
    let lead_trim = frag.len() - frag_trim.len();
    let mut text = String::new();
    if start > 0 {
        text.push('…');
    }
    let prefix_len = text.len();
    text.push_str(frag_trim);
    if end < chars.len() {
        text.push('…');
    }
    let hit_start = prefix_len + hit_char.saturating_sub(start) - lead_trim;
    let hit_end = hit_start + kw.len();
    Some((text, (hit_start, hit_end)))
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
        let logo = Some(ctx.load_texture("zhiqian_logo", assets::color_image(), TextureOptions::LINEAR));
        let colors = storage.load_colors();
        let notes = storage.list_notes(&colors);
        let mut settings = storage.load_settings();
        settings.sanitize();
        if let Some(t) = test_theme().filter(|i| *i < THEMES.len()) {
            settings.theme = t;
        }
        let trash_count = storage.list_trash().len();
        let today_key = clock::local_date_string();
        let today_log = match storage.read_daily_log(&today_key) {
            Ok(log) => log,
            Err(e) => {
                if init_error.is_none() {
                    init_error = Some(format!("读取工作日志失败：{e}"));
                }
                String::new()
            }
        };
        let inbox_log = match storage.read_inbox() {
            Ok(log) => log,
            Err(e) => {
                if init_error.is_none() {
                    init_error = Some(format!("读取收件箱失败：{e}"));
                }
                String::new()
            }
        };
        let thoughts_log = match storage.read_thoughts(&today_key) {
            Ok(log) => log,
            Err(e) => {
                if init_error.is_none() {
                    init_error = Some(format!("读取思路整理失败：{e}"));
                }
                String::new()
            }
        };
        // 星标只保留仍然存在的便签，指向已删除文件的过期星标直接丢弃
        let mut pins = storage.load_pins();
        pins.retain(|p| notes.iter().any(|n| &n.path == p));
        let autostart = autostart::is_enabled();
        let initial = notes.first().cloned();
        let mut current = String::new();
        let mut content = String::new();
        let mut title_buf = String::new();
        if let Some(n) = initial {
            current = n.path.clone();
            content = n.content.clone();
            title_buf = display_title(&content, &stem_of(&current));
        }
        let now = Instant::now();
        let mut app = Self {
            storage,
            notes,
            settings,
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
            logo,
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
            trash_open: false,
            trash_entries: Vec::new(),
            trash_count,
            trash_error: None,
            trash_confirm_delete: None,
            trash_confirm_empty_until: None,
            find_open: false,
            find_query: String::new(),
            find_focus: false,
            find_index: 0,
            find_pending_scroll: false,
            pins,
            card_rects: std::collections::HashMap::new(),
            tear: None,
            more_open: false,
            autostart,
            editor_focus: false,
            editor_sel: None,
            force_close: false,
            last_hotkey_seq: hotkey::trigger_seq(),
            summon_hold_started: None,
            body_top_hint: None,
            rule_baselines: Vec::new(),
            settings_tab: 0,
            hotkey_recording: false,
            hotkey_pending: None,
            export_open: false,
            export_format: export::ExportFormat::Markdown,
            export_all: false,
            export_error: None,
            today_view: true,
            today_key,
            today_log,
            today_following: true,
            today_deleted: None,
            inbox_log,
            thoughts_log,
            today_editing_col: None,
            today_edit_buf: String::new(),
            today_edit_focus: false,
            today_capture: String::new(),
            today_focus: false,
            inbox_hovered: None,
            hide_done_tasks: false,
            review_open: false,
        };
        // 无干扰截图/冒烟验证用：ZHIQIAN_TEST_VIEW=read|settings|trash|find|rename 启动时直接打开对应界面
        if let Ok(view) = std::env::var("ZHIQIAN_TEST_VIEW") {
            match view.trim() {
                "read" => {
                    app.today_view = false;
                    app.read_mode = true;
                }
                "settings" => app.settings_open = true,
                "trash" => app.open_trash(),
                "find" => {
                    app.today_view = false;
                    app.find_open = true;
                    app.find_query = std::env::var("ZHIQIAN_TEST_QUERY").unwrap_or_else(|_| "数据".into());
                    app.find_pending_scroll = true;
                }
                "rename" => {
                    app.today_view = false;
                    let p = app.current.clone();
                    app.begin_rename(&p);
                }
                "today" => {
                    app.today_view = true;
                }
                "review" => {
                    app.today_view = true;
                    app.review_open = true;
                }
                _ => {}
            }
        }
        if let Some(err) = init_error {
            app.last_error = Some(err.clone());
            app.notify(err);
        }
        app
    }

    fn theme(&self) -> &'static Theme {
        theme_at(self.settings.theme)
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
        self.editor_focus = false;
        self.editor_sel = None;
        self.close_history();
    }

    fn open(&mut self, path: &str) {
        if !self.today_view && path == self.current {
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
            self.today_view = false;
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

    /// 全局热键或托盘“快速记录”呼出后的收尾动作：窗口已被提到前台，
    /// 这里负责结束挡路的对话框/阅读态，把光标放进正文；没有便签时先建一张。
    fn focus_editor_from_summon(&mut self, ctx: &Context) {
        // 版本冲突必须由用户明确选择，弹窗留在原地即可，不抢焦点。
        if self.conflict.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            return;
        }
        if self.find_open {
            self.close_find();
        }
        if self.trash_open {
            self.close_trash();
        }
        if self.history_open {
            self.close_history();
        }
        self.settings_open = false;
        self.more_open = false;
        self.rename = None;
        self.export_open = false;
        self.review_open = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));

        // 默认：按热键就是“记一句”，直接落到今日工作台的速记框。
        // 想保留旧习惯（回到当前便签正文）可在设置 → 快捷键里关闭。
        if self.settings.summon_to_today {
            self.enter_today(true);
            self.summon_hold_started = Some(Instant::now());
            return;
        }

        self.today_view = false;
        self.read_mode = false;
        if self.current_note().is_none() {
            self.create("未命名便签", None);
        }
        ctx.memory_mut(|m| m.request_focus(Id::new("editor_body")));
        self.editor_focus = true;
        self.summon_hold_started = Some(Instant::now());
    }

    /// 呼出后的“保持前台”窗口期内，如果用户用鼠标点了别的程序，
    /// 说明他并不打算立刻写字，立即结束保持，别把窗口再抢回来。
    fn release_hold_if_focus_lost(&mut self, ctx: &Context) {
        let Some(started) = self.summon_hold_started else {
            return;
        };
        if started.elapsed() < Duration::from_millis(300) {
            return; // 刚呼出的一瞬间焦点可能还没落地，先不判断
        }
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused {
            return;
        }
        // 失去焦点的同时有真实鼠标动作 → 用户主动切走，尊重他的选择
        let pointer_pressed = ctx.input(|i| i.pointer.any_pressed());
        if pointer_pressed || started.elapsed() > hotkey_hold_window() {
            hotkey::release_focus_hold();
            self.summon_hold_started = None;
        }
    }

    /// 从编辑器的 Galley 里取出每一行的文字基线（屏幕坐标），供下一帧画纸面横线。
    /// 基线来自真实排版结果，换字号、改行距、首行 H1 压缩都能自动跟上。
    fn collect_baselines(&mut self, galley: &Galley, origin: Pos2) {
        if !self.settings.paper_lines {
            self.rule_baselines.clear();
            return;
        }
        self.rule_baselines.clear();
        for placed in &galley.rows {
            let row = &placed.row;
            // 行内取第一个有字形的 glyph 作为该行基线；空行用行底估算
            let baseline = row
                .glyphs
                .iter()
                .find(|g| !g.chr.is_whitespace())
                .map(|g| origin.y + placed.pos.y + g.pos.y)
                .unwrap_or(origin.y + placed.pos.y + row.size.y);
            self.rule_baselines.push(baseline);
        }
        // 基线是字形“坐”着的那条线，中文还有下伸笔画（如“写”“雨”的末笔），
        // 真正贴着字底要再往下让出字号的 0.32 倍左右，否则横线会穿字。
        let drop = self.settings.font_px() * 0.32;
        for y in self.rule_baselines.iter_mut() {
            *y += drop;
        }
        // 首行若是被压成 1px 行高的 H1（标题行），它的“基线”没意义，去掉
        if let Some(first) = self.rule_baselines.first().copied() {
            if self.rule_baselines.len() > 1 && self.rule_baselines[1] - first < drop + 2.0 {
                self.rule_baselines.remove(0);
            }
        }
    }

    /// 应用用户录制的呼出快捷键：至少要带一个修饰键，然后立即重新注册。
    fn apply_hotkey_combo(&mut self, combo: hotkey::HotkeyCombo) {
        if combo.modifier_count() == 0 {
            self.notify("请至少按住 Ctrl / Alt / Shift 之一，单键会干扰打字");
            return;
        }
        if combo.vk == 0 {
            self.notify("没有识别到主键，请重按一次");
            return;
        }
        let text = combo.to_setting();
        self.change_settings(|s| s.hotkey_combo = text.clone());
        hotkey::set_combo(combo);
        self.notify(format!("呼出快捷键已改为 {}", combo.label()));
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

    fn report_close_blocked(&mut self) {
        if self.conflict.is_some() {
            self.notify("请先处理版本冲突再关闭");
        } else if let Some(err) = self.last_error.clone() {
            self.notify(format!("保存失败，已取消关闭：{}", cut(&err, 28)));
        } else {
            self.notify("保存失败，已取消关闭");
        }
    }

    /// 退出（来自托盘菜单或明确退出）：保存后真正关闭窗口，忽略“关闭时最小化到托盘”。
    fn try_close(&mut self, ctx: &Context) {
        match self.flush_current() {
            Ok(()) => {
                self.force_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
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

    /// 窗口右上角的关闭按钮：开启“关闭时最小化到托盘”时只隐藏窗口。
    fn request_close(&mut self, ctx: &Context) {
        if self.settings.close_to_tray {
            match self.flush_current() {
                Ok(()) => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                }
                Err(_) => self.report_close_blocked(),
            }
        } else {
            self.try_close(ctx);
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
                self.today_view = false;
                self.review_open = false;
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
                self.reload_trash();
                self.notify("已移到回收站，8 秒内可撤销");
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
                self.reload_trash();
                self.notify("已恢复便签");
            }
            Err(e) => {
                self.reload_trash();
                self.notify(format!("撤销失败：{}", cut(&e.to_string(), 36)));
            }
        }
    }

    /// Apply a settings change and persist it; failed writes keep the new value
    /// in memory (so the UI doesn't bounce back) and report the error.
    fn change_settings(&mut self, f: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        f(&mut self.settings);
        self.settings.sanitize();
        if self.settings != before {
            if let Err(e) = self.storage.save_settings(&self.settings) {
                self.notify(format!("设置保存失败：{}", cut(&e.to_string(), 30)));
            }
        }
    }

    /// Persist the app-wide theme and apply it immediately.
    fn set_theme(&mut self, i: usize) {
        if i >= THEMES.len() {
            return;
        }
        self.change_settings(|s| s.theme = i);
    }

    // ---------- 星标收藏 ----------

    fn is_pinned(&self, path: &str) -> bool {
        self.pins.iter().any(|p| p == path)
    }

    /// 切换某条便签的星标并立即写入 `.zhiqian/pins.json`（不动 `.md` 文件）。
    fn toggle_pin(&mut self, path: &str) {
        if let Some(i) = self.pins.iter().position(|p| p == path) {
            self.pins.remove(i);
        } else if self.notes.iter().any(|n| n.path == path) {
            // 新收藏的排在最前，后面的按收藏先后
            self.pins.insert(0, path.to_string());
        } else {
            return;
        }
        self.pins.retain(|p| self.notes.iter().any(|n| &n.path == p));
        if let Err(e) = self.storage.save_pins(&self.pins) {
            self.notify(format!("星标保存失败：{}", cut(&e.to_string(), 30)));
        }
    }

    // ---------- 撕纸删除动效 ----------

    /// 不播放动效，立即把便签移入回收站（当前便签走 delete_current，其余走 delete_note_by_path）。
    fn delete_now(&mut self, path: &str) {
        if path == self.current {
            self.delete_current();
        } else if self.notes.iter().any(|n| n.path == path) {
            self.delete_note_by_path(path);
        }
    }

    /// 删除入口：开启“撕纸动效”且列表里拿得到这张卡的位置时，先播 0.62 秒撕纸再真正删除。
    fn request_delete(&mut self, path: &str) {
        self.confirm_delete_until = None;
        self.more_open = false;
        if !self.notes.iter().any(|n| n.path == path) {
            return;
        }
        if self.conflict.is_some() || self.dirty_since.is_some() {
            if self.flush_current().is_err() {
                self.notify("当前便签尚未安全保存，未删除");
                return;
            }
        }
        // 上一条还没播完就先落盘，避免两条动效叠在一起
        if self.tear.is_some() {
            self.finish_tear();
        }
        let rect = if self.settings.paper_tear { self.card_rects.get(path).copied() } else { None };
        let Some(rect) = rect else {
            self.delete_now(path);
            return;
        };
        let seed = path.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
        let paper = self.notes.iter().position(|n| n.path == path).unwrap_or(0);
        self.tear = Some(TearAnim { path: path.to_string(), started: Instant::now(), rect, seed, paper });
    }

    /// 动效结束（或被打断）：执行真正的删除。
    fn finish_tear(&mut self) {
        if let Some(anim) = self.tear.take() {
            self.delete_now(&anim.path);
        }
    }

    // ---------- find in note ----------

    fn find_matches_now(&self) -> Vec<(usize, usize)> {
        if !self.find_open {
            return Vec::new();
        }
        markdown::find_matches(&self.content, self.find_query.trim())
    }

    fn open_find(&mut self, ctx: &Context) {
        self.find_open = true;
        self.find_focus = true;
        ctx.memory_mut(|m| m.request_focus(Id::new("find_input")));
    }

    fn close_find(&mut self) {
        self.find_open = false;
        self.find_focus = false;
        self.find_query.clear();
        self.find_index = 0;
        self.find_pending_scroll = false;
    }

    fn find_step(&mut self, forward: bool) {
        let n = self.find_matches_now().len();
        if n == 0 {
            self.find_index = 0;
            return;
        }
        self.find_index = if forward {
            (self.find_index + 1) % n
        } else {
            (self.find_index + n - 1) % n
        };
        self.find_pending_scroll = true;
    }

    // ---------- trash page ----------

    fn reload_trash(&mut self) {
        self.trash_entries = self.storage.list_trash();
        self.trash_count = self.trash_entries.len();
    }

    fn open_trash(&mut self) {
        self.close_history();
        self.rename = None;
        self.trash_error = None;
        self.trash_confirm_delete = None;
        self.trash_confirm_empty_until = None;
        self.reload_trash();
        self.trash_open = true;
    }

    fn close_trash(&mut self) {
        self.trash_open = false;
        self.trash_confirm_delete = None;
        self.trash_confirm_empty_until = None;
        self.trash_error = None;
    }

    fn restore_trash_entry(&mut self, id: &str) {
        self.trash_error = None;
        match self.storage.restore_trash(id) {
            Ok(rel) => {
                let colors = self.storage.load_colors();
                if let Some(n) = self.storage.read_note(&rel, &colors) {
                    if !self.notes.iter().any(|x| x.path == n.path) {
                        self.notes.push(n.clone());
                    }
                    self.notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.path.cmp(&b.path)));
                    if self.current.is_empty() || self.current_note().is_none() {
                        self.activate_note(&n);
                    }
                }
                if self.undo_delete.as_ref().map(|(e, _)| e.id == id).unwrap_or(false) {
                    self.undo_delete = None;
                }
                self.last_error = None;
                self.reload_trash();
                self.notify("已恢复到原位置");
            }
            Err(e) => {
                self.trash_error = Some(e.to_string());
                self.reload_trash();
            }
        }
    }

    fn delete_trash_entry(&mut self, id: &str) {
        self.trash_error = None;
        match self.storage.delete_trash_forever(id) {
            Ok(()) => {
                if self.undo_delete.as_ref().map(|(e, _)| e.id == id).unwrap_or(false) {
                    self.undo_delete = None;
                }
                self.reload_trash();
                self.notify("已彻底删除");
            }
            Err(e) => {
                self.trash_error = Some(e.to_string());
                self.reload_trash();
            }
        }
    }

    fn empty_trash_all(&mut self) {
        self.trash_error = None;
        match self.storage.empty_trash() {
            Ok(n) => {
                self.undo_delete = None;
                self.reload_trash();
                self.notify(if n > 0 { "回收站已清空" } else { "回收站已经是空的" });
            }
            Err(e) => {
                self.trash_error = Some(e.to_string());
                self.reload_trash();
            }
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
        // 星标跟着改名走
        if let Some(i) = self.pins.iter().position(|p| p == old_path) {
            self.pins[i] = new_rel.to_string();
            let _ = self.storage.save_pins(&self.pins);
        }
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
                self.reload_trash();
                self.notify("已移到回收站，8 秒内可撤销");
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
/// 顶部「编辑 / 阅读」分段切换：两段都写明，当前模式高亮；点击另一段返回目标模式。
fn mode_switch(ui: &mut Ui, read_mode: bool, t: &Theme) -> Option<bool> {
    let seg_w = 36.0;
    let height = 26.0;
    let size = Vec2::new(seg_w * 2.0 + 4.0, height);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(7), rgba(t.on_bg, if t.is_dark { 22 } else { 10 }));
    let mut out = None;
    for (i, label) in ["编辑", "阅读"].iter().enumerate() {
        let seg = Rect::from_min_size(
            pos2(rect.left() + 2.0 + i as f32 * seg_w, rect.top() + 2.0),
            Vec2::new(seg_w, height - 4.0),
        );
        let resp = ui
            .interact(seg, Id::new(("mode_seg", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let active = (i == 1) == read_mode;
        let p = ui.painter();
        if active {
            p.rect_filled(seg, CornerRadius::same(5), if t.is_dark { rgba(t.primary, 96) } else { t.surface });
            p.rect_stroke(seg, CornerRadius::same(5), Stroke::new(1.0_f32, rgba(t.accent, 150)), StrokeKind::Inside);
        } else if resp.hovered() {
            p.rect_filled(seg, CornerRadius::same(5), rgba(t.primary, 36));
        }
        p.text(
            seg.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(10.5),
            if active { t.accent } else { t.on_surface_variant },
        );
        if resp.clicked() && !active {
            out = Some(i == 1);
        }
    }
    out
}

/// 窗口置顶图钉：亮起时实心，普通时为线框。
fn paint_pin(painter: &egui::Painter, center: Pos2, color: Color32, active: bool) {
    let head = pos2(center.x, center.y - 3.4);
    let flange_y = center.y + 0.4;
    if active {
        painter.circle_filled(head, 2.8, color);
    } else {
        painter.circle_stroke(head, 2.8, Stroke::new(1.3_f32, color));
    }
    painter.line_segment(
        [pos2(center.x - 4.4, flange_y), pos2(center.x + 4.4, flange_y)],
        Stroke::new(1.8_f32, color),
    );
    painter.line_segment(
        [pos2(center.x, flange_y), pos2(center.x, center.y + 5.6)],
        Stroke::new(1.5_f32, color),
    );
}

/// 齿轮（设置）：八个梯形齿 + 齿轮体 + 中心孔，细线描边。
fn paint_gear(painter: &egui::Painter, center: Pos2, r: f32, color: Color32, width: f32) {
    let stroke = Stroke::new(width, color);
    let body = r * 0.72;          // 齿轮外圈半径
    let tooth_out = r * 1.02;     // 齿顶半径
    let teeth = 8;
    let half_step = std::f32::consts::PI / teeth as f32;
    let tooth_half = half_step * 0.34;   // 齿在一圈里占的角宽
    let gap_half = half_step * 0.60;     // 齿根开口
    let mut pts: Vec<Pos2> = Vec::with_capacity(teeth * 4);
    for i in 0..teeth {
        let a = std::f32::consts::TAU * i as f32 / teeth as f32;
        let dir = |ang: f32, rad: f32| pos2(center.x + ang.cos() * rad, center.y + ang.sin() * rad);
        pts.push(dir(a - gap_half, body));
        pts.push(dir(a - tooth_half, tooth_out));
        pts.push(dir(a + tooth_half, tooth_out));
        pts.push(dir(a + gap_half, body));
    }
    let mut shape = pts.clone();
    shape.push(pts[0]);
    painter.add(egui::Shape::line(shape, stroke));
    // 中心孔
    painter.circle_stroke(center, body * 0.36, Stroke::new(width * 0.95, rgba(color, 200)));
}

/// 垃圾桶（回收站）：桶身 + 桶盖 + 两道线，空桶时不画内线。
fn paint_trash_can(painter: &egui::Painter, center: Pos2, r: f32, color: Color32, width: f32, has_items: bool) {
    let stroke = Stroke::new(width, color);
    let w = r * 1.5;
    let h = r * 1.9;
    let top = center.y - h / 2.0;
    let bottom = center.y + h / 2.0;
    let left = center.x - w / 2.0;
    let right = center.x + w / 2.0;
    // 桶盖
    painter.line_segment([pos2(left - 1.6, top), pos2(right + 1.6, top)], Stroke::new(width * 1.1, color));
    // 盖子提手
    let handle_half = w * 0.16;
    painter.line_segment(
        [pos2(center.x - handle_half, top - 2.6), pos2(center.x + handle_half, top - 2.6)],
        stroke,
    );
    painter.line_segment(
        [pos2(center.x - handle_half, top - 2.6), pos2(center.x - handle_half, top)],
        stroke,
    );
    painter.line_segment(
        [pos2(center.x + handle_half, top - 2.6), pos2(center.x + handle_half, top)],
        stroke,
    );
    // 桶身（上宽下窄）
    let foot = w * 0.30;
    painter.line_segment([pos2(left, top), pos2(center.x - foot, bottom)], stroke);
    painter.line_segment([pos2(right, top), pos2(center.x + foot, bottom)], stroke);
    painter.line_segment([pos2(center.x - foot, bottom), pos2(center.x + foot, bottom)], stroke);
    // 桶内竖线：有内容时画两道，视觉上「里面有东西」
    if has_items {
        for k in [-0.16_f32, 0.16] {
            let x = center.x + w * k;
            painter.line_segment(
                [pos2(x, top + 3.2), pos2(x + (if k > 0.0 { -0.6 } else { 0.6 }), bottom - 2.4)],
                Stroke::new(width * 0.8, rgba(color, 170)),
            );
        }
    }
}

/// 底栏图标按钮：图标 + 可选文字，悬停出现浅色药丸底。
fn bar_icon_button(
    ui: &mut Ui,
    icon: BarIcon,
    label: Option<&str>,
    t: &Theme,
    color: Color32,
    tip: &str,
) -> bool {
    let icon_w = 15.0;
    let gap = if label.is_some() { 5.0 } else { 0.0 };
    let text_w = label
        .map(|l| ui.painter().layout_no_wrap(l.to_string(), FontId::proportional(10.5), color).size().x)
        .unwrap_or(0.0);
    let size = Vec2::new(icon_w + gap + text_w + 14.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(5), rgba(t.primary, 40));
    }
    let cx = rect.left() + 7.0 + icon_w / 2.0;
    let cy = rect.center().y;
    let w = 1.25_f32;
    match icon {
        BarIcon::Gear => paint_gear(p, pos2(cx, cy), 6.6, color, w),
        BarIcon::Trash(has) => paint_trash_can(p, pos2(cx, cy), 5.4, color, w, has),
        BarIcon::Folder => {
            let left = cx - 6.4;
            let right = cx + 6.4;
            let top = cy - 3.6;
            let bottom = cy + 4.2;
            let stroke = Stroke::new(w * 0.95, color);
            // 后片（带折角）+ 前片，两段线画出一个打开的文件夹
            p.line_segment([pos2(left, top + 1.2), pos2(left + 3.2, top)], stroke);
            p.line_segment([pos2(left + 3.2, top), pos2(left + 4.2, top + 1.2)], stroke);
            p.line_segment([pos2(left + 4.2, top + 1.2), pos2(right, top + 1.2)], stroke);
            p.line_segment([pos2(left, top + 1.2), pos2(left, bottom)], stroke);
            p.line_segment([pos2(left, bottom), pos2(right, bottom)], stroke);
            p.line_segment([pos2(right, top + 1.2), pos2(right, bottom)], stroke);
        }
    }
    if let Some(text) = label {
        p.text(
            pos2(rect.left() + 7.0 + icon_w + gap, cy),
            Align2::LEFT_CENTER,
            text,
            FontId::proportional(10.5),
            color,
        );
    }
    resp.clicked()
}

/// 底栏按钮用到的图标。
#[derive(Clone, Copy)]
enum BarIcon {
    Gear,
    Trash(bool),
    Folder,
}

/// 编辑工具栏按钮：克制的文字按钮，悬停出现浅色药丸底。
fn md_toolbar_button(ui: &mut Ui, label: &str, tip: &str, t: &Theme) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(10.5), t.on_surface_variant);
    let size = Vec2::new(galley.size().x + 16.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    let p = ui.painter();
    if resp.hovered() || resp.is_pointer_button_down_on() {
        p.rect_filled(rect, CornerRadius::same(5), rgba(t.primary, 42));
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        if resp.hovered() { t.accent } else { t.on_surface_variant },
    );
    resp.clicked()
}

/// 编辑工具栏：只保留最常用的几项，分组用间距区分。
const MD_TOOLBAR: &[(&str, markdown::FormatAction, &str, u8)] = &[
    ("待办", markdown::FormatAction::Task, "待办清单（- [ ] ）\n把当前行变成可勾选待办，再点一次取消；选中多行可一起加", 0),
    ("标题", markdown::FormatAction::Heading, "小标题（## ）\n把当前行变成小标题，再点一次取消", 0),
    ("引用", markdown::FormatAction::Quote, "引用块（> ）\n摘录别人的话或强调一段内容，再点一次取消", 0),
    ("列表", markdown::FormatAction::BulletList, "项目列表（- ）\n给选中的每一行加上项目符号，再点一次取消", 1),
    ("编号", markdown::FormatAction::OrderedList, "有序列表（1. ）\n选中多行会按 1. 2. 3. 自动编号，再点一次取消", 1),
    ("加粗", markdown::FormatAction::Bold, "加粗（**文字**）\n先选中文字再点；没选文字会插入“加粗文字”并选中，直接打字替换", 2),
    ("斜体", markdown::FormatAction::Italic, "斜体（*文字*）\n先选中文字再点；再点一次取消", 2),
    ("代码", markdown::FormatAction::Code, "行内代码（`代码`）\n适合函数名、字段名；先选中文字再点", 2),
    ("链接", markdown::FormatAction::Link, "链接（[文字](网址)）\n选中文字后点击，会自动选中网址位置，直接粘贴网址即可", 2),
];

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
    let stroke = Stroke::new(1.1_f32, fg);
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
        Stroke::new(1.8_f32, t.on_primary),
    );
    painter.line_segment(
        [pos2(plus_c.x, plus_c.y - r), pos2(plus_c.x, plus_c.y + r)],
        Stroke::new(1.8_f32, t.on_primary),
    );
    painter.galley(pos2(left + icon_w + gap, cy - galley.size().y / 2.0), galley, t.on_primary);
    resp.clicked()
}

impl App {
    /// 应用编辑工具栏动作：改写内容并把新选区写回编辑器状态，随后把焦点还给编辑区。
    fn apply_format_action(&mut self, ctx: &Context, editor_id: Id, stem: &str, action: markdown::FormatAction) {
        let total = self.content.chars().count();
        let sel = self.editor_sel.unwrap_or((total, total));
        if let Some((new_content, new_sel)) = markdown::format_selection(&self.content, sel, action) {
            self.content = new_content;
            self.title_buf = display_title(&self.content, stem);
            self.mark_dirty();
            if let Some(mut st) = TextEdit::load_state(ctx, editor_id) {
                st.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(new_sel.0),
                    CCursor::new(new_sel.1),
                )));
                TextEdit::store_state(ctx, editor_id, st);
            }
            self.editor_sel = Some(new_sel);
        }
        ctx.memory_mut(|m| m.request_focus(editor_id));
        self.editor_focus = true;
    }

    fn render_sidebar(&mut self, _ctx: &Context, ui: &mut Ui) {
        let width = ui.available_width();
        let t = self.theme();
        let side_rect = ui.available_rect_before_wrap();
        if t.wood {
            paint_wood(
                ui.painter(),
                side_rect,
                t.surface_variant,
                Color32::from_rgb(150, 112, 72),
                Color32::from_rgb(238, 216, 184),
                30,
                1.7,
            );
        } else {
            ui.painter().rect_filled(side_rect, CornerRadius::ZERO, t.surface_variant);
        }
        ui.painter().line_segment(
            [pos2(width - 1.0, 0.0), pos2(width - 1.0, ui.available_height())],
            Stroke::new(1.0_f32, if t.wood { rgba(Color32::from_rgb(56, 38, 22), 110) } else { t.outline }),
        );

        ui.add_space(9.0);
        ui.horizontal(|ui| {
            ui.add_space(18.0);
            ui.label(RichText::new("纸签").font(kai(21.0)).color(t.on_bg));
            ui.label(RichText::new("·").color(t.accent).size(15.0));
            ui.label(RichText::new(clock::local_date_string()).size(10.5).color(t.date_text));
        });
        ui.add_space(14.0);

        // 今日工作台：固定在侧栏上方的主入口，不随普通便签列表滚动。
        ui.add_space(2.0);
        let mut open_today = false;
        let today_count = daily::parse_items(&self.inbox_log).len();
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let w = (ui.available_width() - 16.0).max(120.0);
            open_today = workbench::today_nav_button(ui, w, self.today_view, today_count, t);
        });
        if open_today {
            self.enter_today(true);
        }
        ui.add_space(8.0);

        // 新建按钮放在左侧栏顶部，操作距离最短；分类已取消，统一新建到笔记根目录
        let mut new_clicked = false;
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let w = (ui.available_width() - 16.0).max(120.0);
            new_clicked = new_note_button(ui, w, 36.0, "新建便签", t);
        });
        if new_clicked
            && self.conflict.is_none()
            && !self.settings_open
            && self.rename.is_none()
            && !self.trash_open
        {
            self.create("未命名便签", None);
        }
        ui.add_space(10.0);

        // 搜索（覆盖所有便签与当前未保存草稿）；木质手帐用胶囊搜索框 + 放大镜
        let search_hint = if self.today_view { "搜索普通便签…" } else { "搜索便签内容…" };
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            let w = (ui.available_width() - 16.0).max(120.0);
            if t.wood {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 32.0), Sense::hover());
                let p = ui.painter();
                let pill = CornerRadius::same(16);
                p.rect_filled(rect.translate(Vec2::new(0.0, 2.0)), pill, rgba(Color32::from_rgb(48, 32, 18), 38));
                p.rect_filled(rect, pill, t.search_bg);
                p.rect_stroke(rect, pill, Stroke::new(1.0_f32, rgba(t.on_bg, 36)), StrokeKind::Inside);
                let lens = pos2(rect.left() + 17.0, rect.center().y - 0.5);
                let ink = rgba(t.on_surface_variant, 215);
                p.circle_stroke(lens, 4.4, Stroke::new(1.4_f32, ink));
                p.line_segment([lens + Vec2::new(3.2, 3.2), lens + Vec2::new(6.8, 6.8)], Stroke::new(1.5_f32, ink));
                let edit_rect = Rect::from_min_max(pos2(rect.left() + 28.0, rect.top()), pos2(rect.right() - 10.0, rect.bottom()));
                let mut child = ui.new_child(
                    egui::UiBuilder::new().max_rect(edit_rect).layout(Layout::left_to_right(Align::Center)),
                );
                child.add(
                    TextEdit::singleline(&mut self.search)
                        .id_source("search_box")
                        .hint_text(search_hint)
                        .font(FontId::proportional(11.5))
                        .frame(false)
                        .margin(Margin::ZERO)
                        .desired_width(edit_rect.width())
                        .text_color(t.on_bg),
                );
            } else {
                ui.add_sized(
                    [w, 32.0],
                    TextEdit::singleline(&mut self.search)
                        .id_source("search_box")
                        .hint_text(search_hint)
                        .font(FontId::proportional(11.5))
                        .frame(true)
                        .margin(Margin::symmetric(9, 6))
                        .desired_width((w - 34.0).max(80.0))
                        .background_color(rgba(t.search_bg, 235))
                        .text_color(t.on_bg),
                );
            }
        });
        ui.add_space(10.0);
        ui.separator();

        // 便签列表：星标置顶，其余按最近修改排序；卡片右下角显示月-日，方便按日期找笔记
        let kw = self.search.trim().to_lowercase();
        let current = self.current.clone();
        let current_content = self.content.clone();
        let noise = self.noise.clone();
        let pins = self.pins.clone();
        let tear_view = self.tear.clone();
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
        list.sort_by(|a, b| note_list_order(a, b, &pins));

        enum NoteAction {
            Open(String),
            Rename(String),
            Delete(String),
            TogglePin(String),
            MoveToTop(String),
        }
        let mut action: Option<NoteAction> = None;
        let mut card_rects_local: Vec<(String, Rect)> = Vec::new();
        let list_h = (ui.available_height() - 40.0).max(100.0);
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
                for (idx, n) in list.iter().enumerate() {
                    let avail = ui.available_width();
                    let card_h = 90.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail - 28.0, card_h), Sense::click());
                    let card_rect = Rect::from_min_size(pos2(rect.left() + 14.0, rect.top()), Vec2::new(rect.width(), card_h));
                    card_rects_local.push((n.path.clone(), card_rect));
                    if tear_view.as_ref().map(|a| a.path == n.path).unwrap_or(false) {
                        // 正在播放撕纸动效：原位留空，动画在列表全部画完后叠在上层
                        ui.add_space(8.0);
                        continue;
                    }
                    let is_current = !self.today_view && n.path == current;
                    let is_pinned = pins.iter().any(|p| p == &n.path);
                    if t.wood {
                        paint_handbook_card(ui.painter(), card_rect, idx, is_current, resp.hovered(), t, noise.as_ref());
                    } else {
                        let card_bg = if is_current { t.surface } else { rgba(t.bg, 200) };
                        if let Some(ref tex) = noise {
                            // 列表卡只有 ~90px 高，画横线会和标题摘要打架，这里始终不画
                            paint_paper(ui.painter(), card_rect, card_bg, tex, false, false, true, t);
                        }
                        if is_current {
                            ui.painter().rect_stroke(card_rect, CornerRadius::same(4), Stroke::new(1.4_f32, t.accent), StrokeKind::Inside);
                        } else if resp.hovered() {
                            ui.painter().rect_stroke(
                                card_rect,
                                CornerRadius::same(4),
                                Stroke::new(1.0_f32, rgba(t.on_surface_variant, 90)),
                                StrokeKind::Inside,
                            );
                        }
                    }
                    // 星标：右上角，点一下立即收藏/取消（不会打开便签）
                    let star_center = pos2(card_rect.right() - 17.0, card_rect.top() + 17.0);
                    let star_rect = Rect::from_center_size(star_center, Vec2::splat(24.0));
                    let star_resp = ui
                        .interact(star_rect, Id::new(("card_star", n.path.as_str())), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if is_pinned { "取消星标" } else { "星标收藏（置顶显示）" });
                    if star_resp.hovered() {
                        ui.painter().circle_filled(star_center, 9.5, rgba(t.on_bg, 16));
                    }
                    // 星标收小到 5.6px，与底栏图标的视觉重量一致，不再抢标题的注意力
                    paint_star(ui.painter(), star_center, 5.6, is_pinned, star_resp.hovered(), t);
                    if star_resp.clicked() {
                        action = Some(NoteAction::TogglePin(n.path.clone()));
                    }
                    let resp = resp.on_hover_text(format!(
                        "修改于 {}\n{}\n右键可重命名、星标或删除",
                        clock::format_datetime(n.updated_at),
                        n.path
                    ));
                    if resp.clicked() && !star_resp.clicked() {
                        action = Some(NoteAction::Open(n.path.clone()));
                    }
                    resp.context_menu(|ui| {
                        ui.set_min_width(128.0);
                        if ui.button(if is_pinned { "取消星标" } else { "星标收藏" }).clicked() {
                            action = Some(NoteAction::TogglePin(n.path.clone()));
                            ui.close();
                        }
                        if !is_current && is_pinned && ui.button("移到列表顶部").clicked() {
                            action = Some(NoteAction::MoveToTop(n.path.clone()));
                            ui.close();
                        }
                        if ui.button("重命名").clicked() {
                            action = Some(NoteAction::Rename(n.path.clone()));
                            ui.close();
                        }
                        if ui.button("移到回收站").clicked() {
                            action = Some(NoteAction::Delete(n.path.clone()));
                            ui.close();
                        }
                    });
                    let inner_left = if t.wood { card_rect.left() + 25.0 } else { card_rect.left() + 12.0 };
                    let inner = Rect::from_min_max(
                        pos2(inner_left, card_rect.top() + 13.0),
                        pos2(card_rect.right() - 12.0, card_rect.bottom() - 9.0),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::LEFT)));
                    let title_max = if t.wood { 12 } else { 15 };
                    child.label(RichText::new(cut(&n.name, title_max)).font(kai(14.5)).color(t.on_bg));
                    child.add_space(2.0);
                    // 搜索时显示关键词所在的上下文，并把关键词标成强调色
                    let hit = if kw.is_empty() { None } else { match_snippet(&n.content, &kw) };
                    match hit {
                        Some((frag, (a, b))) => {
                            let safe = |i: usize| frag.is_char_boundary(i);
                            if safe(a) && safe(b) {
                                let mut job = LayoutJob::default();
                                let base = FontId::proportional(10.0);
                                for (text, hl) in [
                                    (&frag[..a], false),
                                    (&frag[a..b], true),
                                    (&frag[b..], false),
                                ] {
                                    if text.is_empty() {
                                        continue;
                                    }
                                    job.append(
                                        text,
                                        0.0,
                                        TextFormat {
                                            font_id: base.clone(),
                                            color: if hl { t.accent } else { t.on_surface_variant },
                                            ..Default::default()
                                        },
                                    );
                                }
                                child.label(job);
                            } else {
                                child.label(RichText::new(cut(&frag, 26)).size(10.0).color(t.on_surface_variant));
                            }
                        }
                        None => {
                            child.label(RichText::new(cut(&excerpt_md(&n.content), 21)).size(10.0).color(t.on_surface_variant));
                        }
                    }
                    child.add_space(3.0);
                    child.horizontal(|c| {
                        let (done, total) = count_tasks(&n.content);
                        if total > 0 {
                            c.label(RichText::new(format!("√ {}/{}", done, total)).size(9.5).color(t.accent));
                        }
                        c.with_layout(Layout::right_to_left(Align::Center), |c| {
                            c.label(
                                RichText::new(clock::month_day(n.updated_at))
                                    .size(9.5)
                                    .color(t.date_text),
                            );
                        });
                    });
                    ui.add_space(8.0);
                }
                // 撕纸动效画在所有卡片之上
                if let Some(anim) = tear_view.as_ref() {
                    paint_tear(ui.painter(), anim.rect, anim.started, anim.seed, anim.paper, t);
                }
            });
        self.card_rects = card_rects_local.into_iter().collect();

        match action {
            Some(NoteAction::Open(p)) => self.open(&p),
            Some(NoteAction::Rename(p)) => self.begin_rename(&p),
            Some(NoteAction::Delete(p)) => self.request_delete(&p),
            Some(NoteAction::TogglePin(p)) => self.toggle_pin(&p),
            Some(NoteAction::MoveToTop(p)) => {
                // 把这张星标便签提到星标组最前（改 .md 修改时间会丢失历史，所以用星标顺序落盘）
                if let Some(i) = self.pins.iter().position(|x| x == &p) {
                    let path = self.pins.remove(i);
                    self.pins.insert(0, path);
                    let _ = self.storage.save_pins(&self.pins);
                }
            }
            None => {}
        }

        // 底栏：设置 / 回收站 / 便签数 / 打开目录
        ui.add_space(2.0);
        let mut open_settings = false;
        let mut open_trash = false;
        let mut open_folder = false;
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            open_settings = bar_icon_button(
                ui,
                BarIcon::Gear,
                Some("设置"),
                t,
                t.on_surface_variant,
                "设置（主题、排版、快捷键、数据位置）",
            );
            let has_trash = self.trash_count > 0;
            let trash_label = if has_trash { format!("回收站 {}", self.trash_count) } else { "回收站".into() };
            let trash_col = if has_trash { t.accent } else { t.on_surface_variant };
            open_trash = bar_icon_button(
                ui,
                BarIcon::Trash(has_trash),
                Some(&trash_label),
                t,
                trash_col,
                "回收站：删除的便签会在这里保留 30 天",
            );
            ui.label(RichText::new(format!("{} 张", self.notes.len())).size(10.0).color(t.date_text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(6.0);
                open_folder = bar_icon_button(
                    ui,
                    BarIcon::Folder,
                    Some("文件夹"),
                    t,
                    t.on_surface_variant,
                    "打开笔记文件夹",
                );
            });
        });
        if open_folder {
            self.open_folder();
        }
        if open_trash && self.conflict.is_none() && !self.settings_open && self.rename.is_none() {
            self.open_trash();
        }
        if open_settings {
            self.close_history();
            self.rename = None;
            self.more_open = false;
            // 自启状态以注册表为准：外部改过也能立刻看到真实状态
            self.autostart = autostart::is_enabled();
            self.settings_open = true;
        }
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
        // 横线逐行取自上一帧的正文字形基线（换字号/行距会自动跟上）
        let ruled = if self.settings.paper_lines && !self.rule_baselines.is_empty() {
            Some(Ruled::new(&self.rule_baselines))
        } else {
            None
        };
        if let Some(ref tex) = noise {
            paint_paper_ruled(ui.painter(), paper, color, tex, ruled, false, true, t);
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
            let logo = self.logo.clone();
            {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content_rect).layout(Layout::top_down(Align::LEFT)));
                child.vertical_centered(|ui| {
                    ui.add_space((content_rect.height() * 0.15).max(24.0));
                    if let Some(tex) = &logo {
                        ui.add(egui::Image::new((tex.id(), Vec2::splat(74.0))).corner_radius(CornerRadius::same(18)));
                        ui.add_space(14.0);
                    }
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
        let mut want_mode: Option<bool> = None;
        let mut action_history = false;
        let mut action_toggle_pin = false;
        let mut action_export = false;
        let mut action_delete = false;
        let mut more_clicked = false;
        let mut more_rect: Option<Rect> = None;

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content_rect).layout(Layout::top_down(Align::LEFT)));
        child.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(crumb).size(9.5).color(t.date_text));
                ui.add_space(4.0);
                let tb = TextEdit::singleline(&mut self.title_buf)
                    .font(kai(27.0))
                    .text_color(t.on_bg)
                    .frame(false)
                    .desired_width((content_rect.width() - 168.0).max(110.0))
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
                // “⋯”更多菜单：历史版本 / 星标收藏（历史不常用，收进菜单让头部更安静）
                // 三个圆点用 painter 画，避免“⋯”在部分回退字体里缺字变成方框
                let more_col = if self.more_open { t.on_bg } else { t.on_surface_variant };
                let (mrect, mresp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::click());
                let mresp = mresp
                    .on_hover_text("更多：历史版本 · 星标收藏")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if self.more_open {
                    ui.painter().rect_filled(mrect, CornerRadius::same(5), rgba(t.on_bg, 18));
                } else if mresp.hovered() {
                    ui.painter().rect_filled(mrect, CornerRadius::same(5), rgba(t.on_bg, 12));
                }
                for dx in [-5.0_f32, 0.0, 5.0] {
                    ui.painter().circle_filled(pos2(mrect.center().x + dx, mrect.center().y), 1.45, more_col);
                }
                more_rect = Some(mrect);
                if mresp.clicked() {
                    more_clicked = true;
                }
                ui.add_space(2.0);
                // 模式切换：两段都写明的分段控件，当前模式高亮
                if let Some(want_read) = mode_switch(ui, self.read_mode, t) {
                    want_mode = Some(want_read);
                }
            });
        });

        if let Some(want_read) = want_mode {
            self.read_mode = want_read;
        }
        if more_clicked {
            self.more_open = !self.more_open;
        }
        if self.more_open {
            if let Some(anchor) = more_rect {
                let menu_w = 172.0;
                let pos = pos2((anchor.right() - menu_w).max(8.0), anchor.bottom() + 6.0);
                let pinned_now = self.is_pinned(&note.path);
                let mut picked: Option<&'static str> = None;
                let area = egui::Area::new(Id::new("note_more_menu"))
                    .order(Order::Foreground)
                    .fixed_pos(pos)
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(t.surface)
                            .stroke(Stroke::new(1.0_f32, t.outline))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(6, 6))
                            .show(ui, |ui| {
                                ui.set_width(menu_w - 12.0);
                                ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                                let pin_label = if pinned_now { "取消星标" } else { "星标收藏" };
                                for (key, label) in [
                                    ("history", "历史版本"),
                                    (if pinned_now { "unpin" } else { "pin" }, pin_label),
                                    ("export", "导出…"),
                                ] {
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(menu_w - 12.0, 30.0), Sense::click());
                                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    if resp.hovered() {
                                        ui.painter().rect_filled(rect, CornerRadius::same(5), rgba(t.primary, 42));
                                    }
                                    ui.painter().text(
                                        pos2(rect.left() + 10.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        label,
                                        FontId::proportional(11.5),
                                        t.on_bg,
                                    );
                                    if resp.clicked() {
                                        picked = Some(key);
                                    }
                                }
                            });
                    });
                let area_rect = area.response.rect;
                let pointer = ctx.input(|i| i.pointer.interact_pos());
                let clicked = ctx.input(|i| i.pointer.any_click());
                let inside = pointer.map(|p| area_rect.contains(p) || anchor.contains(p)).unwrap_or(false);
                if clicked && !inside {
                    self.more_open = false;
                }
                match picked {
                    Some("history") => {
                        self.more_open = false;
                        action_history = true;
                    }
                    Some("export") => {
                        self.more_open = false;
                        action_export = true;
                    }
                    Some(_) => {
                        self.more_open = false;
                        action_toggle_pin = true;
                    }
                    None => {}
                }
            }
        }
        if action_history {
            self.open_history();
        }
        if action_toggle_pin {
            let p = note.path.clone();
            self.toggle_pin(&p);
        }
        if action_export {
            self.export_open = true;
            self.export_error = None;
        }
        if action_delete {
            let now = Instant::now();
            if confirm_active {
                self.request_delete(&note.path);
                return;
            } else {
                self.confirm_delete_until = Some(now + Duration::from_secs(4));
            }
        }

        child.add_space(10.0);
        child.painter().line_segment(
            [pos2(child.min_rect().left(), child.min_rect().bottom()), pos2(content_rect.right(), child.min_rect().bottom())],
            Stroke::new(1.0_f32, t.outline),
        );
        // 排版三档：正文字号 / 行距 / 编辑区宽度
        let read_mode = self.read_mode;
        let base = self.settings.font_px();
        let line_mul = self.settings.line_mul();
        let max_w = self
            .settings
            .content_max_width()
            .map(|w| w.min(content_rect.width()))
            .unwrap_or(content_rect.width());
        let avail_w = max_w.max(140.0);
        let x_off = ((content_rect.width() - avail_w) * 0.5).max(0.0);
        let body_left = content_rect.left() + x_off;
        let query = if self.find_open { self.find_query.trim().to_string() } else { String::new() };
        let editor_id = Id::new("editor_body");
        let style = MdStyle { base, line_mul };

        // Markdown 编辑工具栏：只放最常用的几个，点一下就把标记写进文本，适合不熟悉语法的用户
        let mut format_action: Option<markdown::FormatAction> = None;
        if read_mode {
            child.add_space(6.0);
        } else {
            child.add_space(4.0);
            let mut last_group = 0u8;
            child.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 4.0);
                ui.add_space(x_off + 1.0);
                for (i, (label, act, tip, group)) in MD_TOOLBAR.iter().enumerate() {
                    if i > 0 && *group != last_group {
                        ui.add_space(6.0);
                    }
                    last_group = *group;
                    if md_toolbar_button(ui, label, tip, t) {
                        format_action = Some(*act);
                    }
                }
            });
            child.add_space(2.0);
        }
        if let Some(act) = format_action {
            self.apply_format_action(ctx, editor_id, &stem, act);
        }
        let body_top = child.min_rect().bottom() + 6.0;
        // 记下正文首行的实际位置，下一帧纸面横线据此对齐（本帧纸面已画完）
        self.body_top_hint = Some(body_top);
        let body_rect = Rect::from_min_max(pos2(body_left, body_top), pos2(body_left + avail_w, content_rect.bottom()));

        // 粘贴网址 → 自动包成 Markdown 链接（有选区则用选中文字做标题，否则插入“链接文字”并选中它）
        if !read_mode && self.editor_focus {
            if let Some((a, b)) = self.editor_sel {
                let candidates: Vec<String> = ctx.input(|i| {
                    i.events
                        .iter()
                        .filter_map(|e| if let Event::Paste(s) = e { Some(s.clone()) } else { None })
                        .collect()
                });
                for s in candidates {
                    if let Some((new_text, new_sel)) = markdown::paste_url_into(&self.content, (a, b), &s) {
                        ctx.input_mut(|i| {
                            let mut done = false;
                            i.events.retain(|ev| {
                                if !done {
                                    if let Event::Paste(p) = ev {
                                        if p == &s {
                                            done = true;
                                            return false;
                                        }
                                    }
                                }
                                true
                            });
                        });
                        self.content = new_text;
                        self.title_buf = display_title(&self.content, &stem);
                        self.mark_dirty();
                        if let Some(mut st) = TextEdit::load_state(ctx, editor_id) {
                            st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(new_sel.0), CCursor::new(new_sel.1))));
                            TextEdit::store_state(ctx, editor_id, st);
                        }
                        self.editor_sel = Some(new_sel);
                        break;
                    }
                }
            }
        }

        let mut content = self.content.clone();
        let mut clicked_task_row: Option<usize> = None;
        let mut changed = false;
        let mut did_scroll = false;

        // 文内查找：把匹配所在行滚到视野中间
        let scroll_char = if self.find_open && self.find_pending_scroll {
            let m = self.find_matches_now();
            if m.is_empty() {
                None
            } else {
                let idx = self.find_index.min(m.len() - 1);
                let byte = m[idx].0.min(content.len());
                Some(content[..byte].chars().count())
            }
        } else {
            None
        };
        let scroll_line = scroll_char.map(|c| markdown::line_index_at_char(&content, c));

        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(body_rect).layout(Layout::top_down(Align::LEFT)));
        ScrollArea::vertical().id_salt("editor_body").auto_shrink([false, false]).show(&mut body, |ui| {
            if read_mode {
                let blocks = markdown::parse_blocks(&content);
                let (scrolled, toggled) = paint_read_blocks(ui, ctx, &blocks, avail_w, base, line_mul, &query, t, scroll_line);
                did_scroll = scrolled;
                if let Some(line) = toggled {
                    clicked_task_row = Some(line);
                }
                return;
            }

            let prev = content.clone();
            let mut layouter = |u: &Ui, text: &dyn egui::TextBuffer, wrap: f32| -> Arc<Galley> {
                md_galley(u.ctx(), text.as_str(), wrap, style, &query, t)
            };
            let output = TextEdit::multiline(&mut content)
                .id(editor_id)
                .frame(false)
                .margin(Margin::ZERO)
                .text_color(t.on_bg)
                .desired_width(avail_w)
                .min_size(Vec2::new(avail_w, body_rect.height().max(60.0)))
                .layouter(&mut layouter)
                .show(ui);
            let resp = &output.response;
            if resp.changed() {
                changed = true;
            }
            self.editor_focus = resp.has_focus();
            if let Some(range) = output.cursor_range {
                let a = range.secondary.index.min(range.primary.index);
                let b = range.secondary.index.max(range.primary.index);
                self.editor_sel = Some((a, b));
            }

            // 回车自动续列表：`- [ ] `、`- `、`1. ` 等
            let mut cursor_after: Option<usize> = None;
            if resp.changed() {
                if let Some(range) = output.cursor_range {
                    if range.primary.index == range.secondary.index {
                        let cur = range.primary.index;
                        if let Some((new_text, new_cur)) = try_continue_list(&prev, &content, cur) {
                            content = new_text;
                            cursor_after = Some(new_cur);
                        }
                    }
                }
            }
            if let Some(cur) = cursor_after {
                if let Some(mut st) = TextEdit::load_state(ctx, editor_id) {
                    st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(cur))));
                    TextEdit::store_state(ctx, editor_id, st);
                }
                self.editor_sel = Some((cur, cur));
            }

            // 装饰层：待办方框 / 分隔线（标记字符本身透明占位，编辑器光标仍与源文本逐字对齐）
            let galley = output.galley.clone();
            let origin = output.galley_pos;
            // 纸面横线用：记录每一行真实基线的屏幕 y（凭字号估算会错位，
            // 尤其首行 H1 被压成 1px 行高时误差会逐行累积）
            self.collect_baselines(&galley, origin);
            let mut line_start_char = 0usize;
            for (row, line) in content.split('\n').enumerate() {
                let trimmed_end = line.trim_end_matches('\r');
                let is_task = trimmed_end.starts_with("- [ ] ") || trimmed_end.starts_with("- [x] ") || trimmed_end.starts_with("- [X] ");
                let is_rule = trimmed_end.trim() == "---";
                if is_task || is_rule {
                    let line_rect = galley.pos_from_cursor(CCursor::new(line_start_char));
                    if is_rule {
                        let y = origin.y + line_rect.center().y;
                        ui.painter().line_segment(
                            [pos2(origin.x, y), pos2(origin.x + avail_w, y)],
                            Stroke::new(1.1_f32, rgba(t.on_surface_variant, 110)),
                        );
                    } else {
                        let checked = !trimmed_end.starts_with("- [ ] ");
                        let hidden_w = if trimmed_end.len() >= 6 {
                            let text_rect = galley.pos_from_cursor(CCursor::new(line_start_char + 6));
                            text_rect.left() - line_rect.left()
                        } else {
                            base * 2.2
                        };
                        let box_size = (base * 0.93).clamp(13.0, 18.0);
                        let bx = origin.x + line_rect.left() + ((hidden_w - box_size) * 0.5).max(0.0);
                        let cy = origin.y + line_rect.center().y;
                        let box_rect = Rect::from_min_size(pos2(bx, cy - box_size * 0.5), Vec2::splat(box_size));
                        let painter = ui.painter();
                        let unchecked_fill = if t.is_dark {
                            rgba(Color32::from_rgb(255, 255, 255), 18)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 180)
                        };
                        painter.rect_filled(box_rect, CornerRadius::same(3), if checked { t.primary } else { unchecked_fill });
                        painter.rect_stroke(
                            box_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.3_f32, if checked { t.primary } else { rgba(t.on_surface_variant, 150) }),
                            StrokeKind::Inside,
                        );
                        if checked {
                            let p1 = pos2(box_rect.left() + box_size * 0.24, cy + box_size * 0.02);
                            let p2 = pos2(box_rect.left() + box_size * 0.43, cy + box_size * 0.21);
                            let p3 = pos2(box_rect.left() + box_size * 0.78, cy - box_size * 0.22);
                            painter.line_segment([p1, p2], Stroke::new(1.6_f32, t.on_primary));
                            painter.line_segment([p2, p3], Stroke::new(1.6_f32, t.on_primary));
                        }
                        if ui
                            .interact(box_rect.expand(3.0), Id::new(("task_editor", row)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            clicked_task_row = Some(row);
                        }
                    }
                }
                line_start_char += line.chars().count() + 1;
            }

            if let Some(c) = scroll_char {
                let total_chars = content.chars().count();
                let r = galley.pos_from_cursor(CCursor::new(c.min(total_chars)));
                let target = Rect::from_min_size(
                    origin + r.min.to_vec2(),
                    Vec2::new(avail_w, r.height().max(base * line_mul)),
                );
                ui.scroll_to_rect(target.expand2(Vec2::new(0.0, base * line_mul * 2.0)), Some(Align::Center));
                did_scroll = true;
            }
        });

        if changed {
            self.content = content;
            self.title_buf = display_title(&self.content, &stem);
            self.mark_dirty();
        }
        if let Some(row) = clicked_task_row {
            if let Some(new_content) = toggle_task_in_content(&self.content, row) {
                self.content = new_content;
                self.title_buf = display_title(&self.content, &stem);
                self.mark_dirty();
                if self.find_open {
                    self.find_pending_scroll = true;
                }
            }
        }
        if did_scroll || scroll_char.is_some() {
            self.find_pending_scroll = false;
        }

        // 底栏：安静的反馈 —— 只有保存中 / 失败 / 冲突才显示状态
        let foot = Rect::from_min_max(pos2(paper.left() + 44.0, paper.bottom() - 34.0), pos2(paper.right() - 44.0, paper.bottom() - 8.0));
        let paint = ui.painter();
        paint.line_segment([foot.left_top(), foot.right_top()], Stroke::new(1.0_f32, t.outline));
        let saving = self.dirty_since.is_some();
        let (dot_color, status_text) = if self.conflict.is_some() {
            (t.accent, "存在版本冲突，已暂停自动保存".to_string())
        } else if let Some(err) = &self.last_error {
            (t.accent, cut(err, 46))
        } else if saving {
            (t.primary, "保存中…".to_string())
        } else {
            (Color32::TRANSPARENT, String::new())
        };
        if !status_text.is_empty() {
            paint.circle_filled(pos2(foot.left() + 4.0, foot.center().y), 3.0, dot_color);
            paint.text(
                pos2(foot.left() + 14.0, foot.center().y),
                egui::Align2::LEFT_CENTER,
                status_text,
                FontId::proportional(10.0),
                t.date_text,
            );
        }
        if self.settings.show_shortcuts {
            paint.text(
                pos2(foot.right(), foot.center().y),
                egui::Align2::RIGHT_CENTER,
                "Ctrl+N 新建 · Ctrl+F 查找 · Ctrl+E 阅读 · Ctrl+S 保存",
                FontId::proportional(10.0),
                t.date_text,
            );
        }
    }

    fn render_find(&mut self, ctx: &Context) {
        if !self.find_open {
            return;
        }
        let t = self.theme();
        let screen = ctx.screen_rect();
        let mut close = false;
        let mut step: Option<bool> = None;
        let width = 300.0_f32.min(screen.width() - 32.0);
        egui::Area::new(Id::new("find_bar"))
            .order(Order::Middle)
            .fixed_pos(pos2(screen.right() - width - 18.0, 44.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(t.surface)
                    .stroke(Stroke::new(1.0_f32, t.outline))
                    .corner_radius(CornerRadius::same(9))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 16,
                        spread: 0,
                        color: Color32::from_black_alpha(if t.is_dark { 120 } else { 36 }),
                    })
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                TextEdit::singleline(&mut self.find_query)
                                    .id(Id::new("find_input"))
                                    .hint_text("在文中查找…")
                                    .font(FontId::proportional(12.0))
                                    .text_color(t.on_bg)
                                    .desired_width((width - 182.0).max(96.0))
                                    .margin(Margin::symmetric(8, 5)),
                            );
                            if self.find_focus {
                                resp.request_focus();
                                self.find_focus = false;
                            }
                            if resp.changed() {
                                self.find_index = 0;
                                self.find_pending_scroll = true;
                            }
                            let matches = self.find_matches_now().len();
                            let label = if self.find_query.trim().is_empty() {
                                String::new()
                            } else if matches == 0 {
                                "无匹配".to_string()
                            } else {
                                format!("{} / {}", self.find_index.min(matches - 1) + 1, matches)
                            };
                            if !label.is_empty() {
                                ui.label(
                                    RichText::new(label)
                                        .size(10.0)
                                        .color(if matches == 0 { t.accent } else { t.date_text }),
                                );
                            }
                            let enter = ui.input(|i| i.key_pressed(Key::Enter));
                            let shift = ui.input(|i| i.modifiers.shift);
                            if enter && (resp.has_focus() || resp.lost_focus()) {
                                step = Some(!shift);
                                self.find_focus = true;
                            }
                            if compact_icon_button(ui, "↑", t, "上一个 (Shift+Enter)") {
                                step = Some(false);
                                self.find_focus = true;
                            }
                            if compact_icon_button(ui, "↓", t, "下一个 (Enter)") {
                                step = Some(true);
                                self.find_focus = true;
                            }
                            if compact_icon_button(ui, "×", t, "关闭 (Esc)") {
                                close = true;
                            }
                        });
                    });
            });
        if let Some(forward) = step {
            self.find_step(forward);
            ctx.memory_mut(|m| m.request_focus(Id::new("find_input")));
        }
        if close {
            self.close_find();
        }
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
                                .stroke(Stroke::new(1.0_f32, if is_sel { t.accent } else { t.outline }))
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
                paint_pin(ui.painter(), pin_rect.center(), pin_col, pinned);
                if pin.on_hover_text(if pinned { "取消置顶" } else { "窗口置顶" }).clicked() {
                    do_pin = true;
                }
            });

        if do_close {
            self.request_close(ctx);
        }
        if do_min {
            if self.settings.minimize_to_tray {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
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
        let win_w = 760.0_f32.min((screen.width() - 60.0).max(480.0));
        let mut picked: Option<usize> = None;
        let mut close = false;
        let mut open_dir = false;
        let mut new_font: Option<usize> = None;
        let mut new_line: Option<usize> = None;
        let mut new_width: Option<usize> = None;
        let mut new_shortcuts: Option<bool> = None;
        let mut new_min: Option<bool> = None;
        let mut new_close: Option<bool> = None;
        let mut new_tear: Option<bool> = None;
        let mut new_auto: Option<bool> = None;
        let mut new_hotkey: Option<bool> = None;
        let mut new_lines: Option<bool> = None;
        let mut new_combo: Option<hotkey::HotkeyCombo> = None;
        let mut new_summon_today: Option<bool> = None;
        let mut switch_tab: Option<usize> = None;
        let mut start_record = false;
        let mut stop_record = false;

        let theme_idx = self.settings.theme;
        let cur_font = self.settings.font_size.min(FONT_SIZE_CHOICES.len() - 1);
        let cur_line = self.settings.line_height.min(LINE_HEIGHT_CHOICES.len() - 1);
        let cur_width = self.settings.content_width.min(CONTENT_WIDTH_CHOICES.len() - 1);
        let cur_shortcuts = self.settings.show_shortcuts;
        let cur_min = self.settings.minimize_to_tray;
        let cur_close = self.settings.close_to_tray;
        let cur_tear = self.settings.paper_tear;
        let cur_auto = self.autostart;
        let cur_hotkey = self.settings.quick_hotkey;
        let cur_lines = self.settings.paper_lines;
        let cur_combo = hotkey::HotkeyCombo::from_setting(&self.settings.hotkey_combo);
        let cur_summon_today = self.settings.summon_to_today;
        let root_display = self.storage.root().display().to_string();
        let tab = self.settings_tab.min(SETTINGS_TABS.len() - 1);
        let nav_w = 134.0;
        let body_h = (screen.height() - 210.0).clamp(280.0, 540.0);
        let right_w = (win_w - nav_w - 48.0).max(240.0);
        let recording = self.hotkey_recording;
        let pending_label = self.hotkey_pending.map(|c| c.label());

        egui::Window::new("设置")
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    // ---------- 左栏：分类导航 ----------
                    ui.allocate_ui_with_layout(
                        Vec2::new(nav_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            for (i, name) in SETTINGS_TABS.iter().enumerate() {
                                let is_cur = i == tab;
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(nav_w - 10.0, 30.0), Sense::click());
                                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                let p = ui.painter();
                                if is_cur {
                                    p.rect_filled(rect, CornerRadius::same(6), rgba(t.accent, 30));
                                    p.rect_filled(
                                        Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
                                        CornerRadius::same(2),
                                        t.accent,
                                    );
                                } else if resp.hovered() {
                                    p.rect_filled(rect, CornerRadius::same(6), rgba(t.on_surface, 14));
                                }
                                p.text(
                                    pos2(rect.left() + 14.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    *name,
                                    FontId::proportional(12.0),
                                    if is_cur { t.on_bg } else { t.on_surface_variant },
                                );
                                if resp.clicked() {
                                    switch_tab = Some(i);
                                }
                                ui.add_space(3.0);
                            }
                        },
                    );

                    ui.add_space(10.0);
                    let sep = ui.available_rect_before_wrap();
                    ui.painter().line_segment(
                        [pos2(sep.left(), sep.top()), pos2(sep.left(), sep.top() + body_h)],
                        Stroke::new(1.0_f32, rgba(t.outline, 90)),
                    );
                    ui.add_space(12.0);

                    // ---------- 右栏：当前分类 ----------
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("settings_body")
                                .max_height(body_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_min_width(right_w - 8.0);
                                    if tab == 0 {
                                        ui.horizontal_wrapped(|ui| {
                                            for (i, th) in THEMES.iter().enumerate() {
                                                theme_card(ui, i, th, theme_idx, &mut picked);
                                                ui.add_space(4.0);
                                            }
                                        });
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new("选中的主题会立即应用并记住，所有便签共用同一主题。")
                                                .size(10.0)
                                                .color(t.date_text),
                                        );
                                    } else if tab == 1 {
                                        if let Some(i) = choice_row(ui, "正文字号", &TIER_LABELS, cur_font, t) {
                                            new_font = Some(i);
                                        }
                                        ui.add_space(6.0);
                                        if let Some(i) = choice_row(ui, "行距", &LINE_LABELS, cur_line, t) {
                                            new_line = Some(i);
                                        }
                                        ui.add_space(6.0);
                                        if let Some(i) = choice_row(ui, "编辑区宽度", &WIDTH_LABELS, cur_width, t) {
                                            new_width = Some(i);
                                        }
                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(8.0);
                                        let v = toggle_row(
                                            ui,
                                            "纸面显示横线",
                                            "像信纸一样在正文下方画淡横线，写字时更好对齐",
                                            cur_lines,
                                            t,
                                        );
                                        if v != cur_lines {
                                            new_lines = Some(v);
                                        }
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "当前正文 {:.1}px · 行距 {:.2} 倍 · {}",
                                                FONT_SIZE_CHOICES[cur_font],
                                                LINE_HEIGHT_CHOICES[cur_line],
                                                if CONTENT_WIDTH_CHOICES[cur_width].is_some() {
                                                    "正文居中留白"
                                                } else {
                                                    "正文铺满纸面"
                                                }
                                            ))
                                            .size(9.5)
                                            .color(t.date_text),
                                        );
                                    } else if tab == 2 {
                                        let v = toggle_row(ui, "底栏显示快捷键提示", "关闭后底栏只保留必要状态，界面更安静", cur_shortcuts, t);
                                        if v != cur_shortcuts {
                                            new_shortcuts = Some(v);
                                        }
                                        ui.add_space(6.0);
                                        let v = toggle_row(ui, "删除时播放撕纸动效", "便签卡被撕下后落入回收站（约 0.6 秒）；关闭后点删除立即移除", cur_tear, t);
                                        if v != cur_tear {
                                            new_tear = Some(v);
                                        }
                                        ui.add_space(6.0);
                                        let v = toggle_row(ui, "最小化时隐藏到系统托盘", "点最小化后收进托盘，点击托盘图标恢复", cur_min, t);
                                        if v != cur_min {
                                            new_min = Some(v);
                                        }
                                        ui.add_space(6.0);
                                        let v = toggle_row(ui, "关闭窗口时最小化到托盘", "点关闭只隐藏到托盘；从托盘菜单“退出纸签”才真正退出", cur_close, t);
                                        if v != cur_close {
                                            new_close = Some(v);
                                        }
                                        ui.add_space(6.0);
                                        let v = toggle_row(
                                            ui,
                                            "开机自动启动",
                                            "登录 Windows 后自动打开纸签（只写入当前用户，不需要管理员权限）",
                                            cur_auto,
                                            t,
                                        );
                                        if v != cur_auto {
                                            new_auto = Some(v);
                                        }
                                    } else if tab == 3 {
                                        let v = toggle_row(
                                            ui,
                                            "启用全局快捷键",
                                            "在哪都能一键把纸签叫到最前，光标直接落进正文；隐藏到托盘时同样有效",
                                            cur_hotkey,
                                            t,
                                        );
                                        if v != cur_hotkey {
                                            new_hotkey = Some(v);
                                        }
                                        ui.add_space(6.0);
                                        let v = toggle_row(
                                            ui,
                                            "呼出后直接进入今日速记",
                                            "全局快捷键和托盘「快速记录」都把光标放进今日工作台的速记框；关闭则回到当前便签正文",
                                            cur_summon_today,
                                            t,
                                        );
                                        if v != cur_summon_today {
                                            new_summon_today = Some(v);
                                        }
                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(8.0);
                                        ui.label(RichText::new("呼出快捷键").size(11.0).color(t.date_text));
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            let shown = if recording {
                                                pending_label.clone().unwrap_or_else(|| "请按下组合键…".into())
                                            } else {
                                                cur_combo.label()
                                            };
                                            let (rect, resp) =
                                                ui.allocate_exact_size(Vec2::new(200.0, 32.0), Sense::click());
                                            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                            let p = ui.painter();
                                            p.rect_filled(
                                                rect,
                                                CornerRadius::same(6),
                                                if recording { rgba(t.accent, 38) } else { rgba(t.on_surface, 12) },
                                            );
                                            p.rect_stroke(
                                                rect,
                                                CornerRadius::same(6),
                                                Stroke::new(
                                                    if recording { 1.6_f32 } else { 1.0_f32 },
                                                    if recording { t.accent } else { rgba(t.outline, 120) },
                                                ),
                                                StrokeKind::Inside,
                                            );
                                            p.text(
                                                rect.center(),
                                                Align2::CENTER_CENTER,
                                                shown,
                                                FontId::proportional(13.0),
                                                if recording { t.accent } else { t.on_bg },
                                            );
                                            if resp.clicked() {
                                                start_record = true;
                                            }
                                            ui.add_space(8.0);
                                            if recording {
                                                if ghost_button(ui, "取消", t, false) {
                                                    stop_record = true;
                                                }
                                            } else if ghost_button(ui, "恢复默认", t, false) {
                                                new_combo = Some(hotkey::DEFAULT_COMBO);
                                            }
                                        });
                                        ui.add_space(6.0);
                                        if recording {
                                            ui.label(
                                                RichText::new("直接按下组合键；至少要带 Ctrl / Alt / Shift 之一（单键会干扰打字），Esc 取消。")
                                                    .size(9.5)
                                                    .color(t.accent),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("建议用 Ctrl / Alt + 字母或 F 键，避免和常用软件撞车；改完立即生效。")
                                                    .size(9.5)
                                                    .color(t.date_text),
                                            );
                                        }
                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(8.0);
                                        ui.label(RichText::new("其他快捷键").size(11.0).color(t.date_text));
                                        ui.add_space(4.0);
                                        for line in [
                                            "Ctrl+N 新建便签　Ctrl+F 文内查找　Ctrl+K 搜索笔记",
                                            "Ctrl+E 阅读/编辑切换　Ctrl+S 立即保存",
                                            "列表回车自动续写；粘贴网址自动包成 Markdown 链接",
                                        ] {
                                            ui.label(RichText::new(line).size(10.0).color(t.on_surface_variant));
                                        }
                                    } else {
                                        ui.label(RichText::new("笔记目录").size(11.0).color(t.date_text));
                                        ui.add_space(4.0);
                                        ui.label(RichText::new(&root_display).size(11.0).color(t.on_bg));
                                        ui.add_space(6.0);
                                        if ghost_button(ui, "打开笔记文件夹", t, false) {
                                            open_dir = true;
                                        }
                                        ui.add_space(10.0);
                                        ui.label(
                                            RichText::new("每条便签都是这个目录里的一个 .md 文件，没有私有数据库；换电脑时拷走整个目录即可。")
                                                .size(10.0)
                                                .color(t.date_text),
                                        );
                                    }
                                });
                        },
                    );
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "完成", t) {
                        close = true;
                    }
                    ui.label(RichText::new("Esc 也可关闭 · 修改会立即生效并记住").size(9.5).color(t.date_text));
                });
            });

        // 录制态：捕获组合键（Esc 结束录制）
        if recording {
            let cancel = ctx.input(|i| i.key_pressed(Key::Escape));
            if cancel {
                stop_record = true;
            } else if let Some(c) = capture_combo(ctx) {
                self.hotkey_pending = Some(c);
                self.hotkey_recording = false;
                new_combo = Some(c);
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
        }

        if let Some(i) = switch_tab {
            self.settings_tab = i;
        }
        if start_record {
            self.hotkey_recording = true;
            self.hotkey_pending = None;
        }
        if stop_record {
            self.hotkey_recording = false;
            self.hotkey_pending = None;
        }
        if let Some(i) = picked {
            self.set_theme(i);
        }
        if let Some(i) = new_font {
            self.change_settings(|s| s.font_size = i);
        }
        if let Some(i) = new_line {
            self.change_settings(|s| s.line_height = i);
        }
        if let Some(i) = new_width {
            self.change_settings(|s| s.content_width = i);
        }
        if let Some(v) = new_shortcuts {
            self.change_settings(|s| s.show_shortcuts = v);
        }
        if let Some(v) = new_min {
            self.change_settings(|s| s.minimize_to_tray = v);
        }
        if let Some(v) = new_close {
            self.change_settings(|s| s.close_to_tray = v);
        }
        if let Some(v) = new_tear {
            self.change_settings(|s| s.paper_tear = v);
        }
        if let Some(v) = new_hotkey {
            self.change_settings(|s| s.quick_hotkey = v);
            hotkey::set_enabled(v);
            self.notify(if v { "已开启全局快捷键" } else { "已关闭全局快捷键" });
        }
        if let Some(v) = new_summon_today {
            self.change_settings(|s| s.summon_to_today = v);
            self.notify(if v { "呼出后将直接进入今日速记" } else { "呼出后将回到当前便签正文" });
        }
        if let Some(v) = new_lines {
            self.change_settings(|s| s.paper_lines = v);
            self.notify(if v { "已开启纸面横线" } else { "已关闭纸面横线" });
        }
        if let Some(c) = new_combo {
            self.apply_hotkey_combo(c);
        }
        if let Some(v) = new_auto {
            match autostart::set_enabled(v) {
                Ok(()) => self.notify(if v { "已开启开机自启" } else { "已关闭开机自启" }),
                Err(e) => self.notify(format!("设置开机自启失败：{}", cut(&e, 26))),
            }
            self.autostart = autostart::is_enabled();
        }
        if open_dir {
            self.open_folder();
        }
        if close {
            self.settings_open = false;
            self.hotkey_recording = false;
            self.hotkey_pending = None;
        }
    }

    /// 导出对话框：选格式（Markdown / 网页）与范围（当前 / 全部），导出到笔记目录旁的
    /// `纸签导出` 文件夹并打开它——不弹系统文件对话框，少一步操作。
    fn render_export(&mut self, ctx: &Context) {
        if !self.export_open {
            return;
        }
        let t = self.theme();
        modal_backdrop(ctx, t);
        let mut close = false;
        let mut do_export = false;
        let mut open_dir_after: Option<PathBuf> = None;
        let cur_stem = display_title(&self.content, &stem_of(&self.current));
        let count = self.notes.len();
        let format = self.export_format;
        let all = self.export_all;
        let err = self.export_error.clone();
        egui::Window::new("导出")
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.set_min_width(400.0);
                ui.label(RichText::new("格式").size(11.0).color(t.date_text));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    for f in [export::ExportFormat::Markdown, export::ExportFormat::Html] {
                        let sel = f == format;
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(180.0, 34.0), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let p = ui.painter();
                        p.rect_filled(
                            rect,
                            CornerRadius::same(7),
                            if sel { rgba(t.primary, if t.is_dark { 70 } else { 46 }) } else { rgba(t.on_surface, 12) },
                        );
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(7),
                            Stroke::new(if sel { 1.4_f32 } else { 1.0_f32 }, if sel { t.accent } else { rgba(t.outline, 110) }),
                            StrokeKind::Inside,
                        );
                        p.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            f.label(),
                            FontId::proportional(11.5),
                            if sel { t.accent } else { t.on_surface_variant },
                        );
                        if resp.clicked() {
                            self.export_format = f;
                        }
                        ui.add_space(8.0);
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(match format {
                        export::ExportFormat::Markdown => "原样导出 .md，保留全部 Markdown 标记，方便带到别处继续编辑。",
                        export::ExportFormat::Html => "带排版的单文件网页，双击即可在浏览器打开、直接发给别人。",
                    })
                    .size(9.5)
                    .color(t.date_text),
                );

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                ui.label(RichText::new("范围").size(11.0).color(t.date_text));
                ui.add_space(6.0);
                let v = toggle_row(
                    ui,
                    "导出全部便签",
                    &format!("关闭时只导出当前这张（{}）；开启后目录里 {} 张会各导出一个文件", cut(&cur_stem, 14), count),
                    all,
                    t,
                );
                if v != all {
                    self.export_all = v;
                }
                ui.add_space(10.0);
                if let Some(e) = &err {
                    ui.label(RichText::new(cut(e, 60)).size(10.0).color(Color32::from_rgb(190, 84, 74)));
                    ui.add_space(6.0);
                }
                ui.horizontal(|ui| {
                    if primary_button(ui, "开始导出", t) {
                        do_export = true;
                    }
                    if ghost_button(ui, "取消", t, false) {
                        close = true;
                    }
                    ui.label(RichText::new("导出不会改动原笔记").size(9.5).color(t.date_text));
                });
            });

        if do_export {
            match self.perform_export() {
                Ok(dir) => {
                    self.export_open = false;
                    self.export_error = None;
                    self.notify(format!("已导出到 {}", cut(&dir.display().to_string(), 34)));
                    open_dir_after = Some(dir);
                }
                Err(e) => {
                    self.export_error = Some(format!("导出失败：{}", e));
                }
            }
        }
        if let Some(dir) = open_dir_after {
            let _ = Command::new("explorer").arg(dir).spawn();
        }
        if close {
            self.export_open = false;
            self.export_error = None;
        }
    }

    /// 真正执行导出，返回导出所在的目录。
    fn perform_export(&mut self) -> Result<PathBuf, String> {
        let dir = self.storage.root().join("纸签导出");
        let format = self.export_format;
        if self.export_all {
            let mut done = 0usize;
            for note in self.notes.clone() {
                let mut content = note.content.clone();
                if note.path == self.current {
                    content = self.content.clone();
                }
                let stem = display_title(&content, &stem_of(&note.path));
                export::export_one(&dir, &stem, &content, format).map_err(|e| e.to_string())?;
                done += 1;
            }
            if done == 0 {
                return Err("还没有便签可导出".into());
            }
        } else {
            if self.current.is_empty() {
                return Err("当前没有打开便签".into());
            }
            // 先把未保存的修改落盘，导出的一定是眼前所见
            let _ = self.flush_current();
            let stem = display_title(&self.content, &stem_of(&self.current));
            export::export_one(&dir, &stem, &self.content, format).map_err(|e| e.to_string())?;
        }
        Ok(dir)
    }

    fn render_trash(&mut self, ctx: &Context) {
        if !self.trash_open {
            return;
        }
        let t = self.theme();
        modal_backdrop(ctx, t);
        let screen = ctx.screen_rect();
        let win_w = 590.0_f32.min((screen.width() - 48.0).max(340.0));
        let now = Instant::now();
        let mut restore_id: Option<String> = None;
        let mut delete_id: Option<String> = None;
        let mut set_confirm: Option<(String, Instant)> = None;
        let mut empty_now = false;
        let mut set_empty_confirm = false;
        let mut close = false;
        let entries = self.trash_entries.clone();
        let total = entries.len();
        let err = self.trash_error.clone();
        let confirm_delete = self.trash_confirm_delete.clone();
        let empty_until = self.trash_confirm_empty_until;
        egui::Window::new("回收站")
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .show(ctx, |ui| {
                ui.set_max_width(win_w - 16.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("共 {} 项", total)).size(11.0).color(t.on_surface_variant));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if total > 0 {
                            let armed = empty_until.map(|u| now < u).unwrap_or(false);
                            if ghost_button(ui, if armed { "再次点击确认清空" } else { "清空回收站" }, t, true) {
                                if armed {
                                    empty_now = true;
                                } else {
                                    set_empty_confirm = true;
                                }
                            }
                        }
                    });
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new("删除的便签先进入这里，30 天后自动清理；恢复会回到原来的位置。")
                        .size(10.0)
                        .color(t.date_text),
                );
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                if let Some(e) = &err {
                    ui.label(RichText::new(format!("操作失败：{}", cut(e, 72))).size(10.5).color(t.accent));
                    ui.add_space(4.0);
                }
                let list_h = (screen.height() - 290.0).clamp(130.0, 380.0);
                ScrollArea::vertical()
                    .id_salt("trash_list")
                    .max_height(list_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if entries.is_empty() {
                            ui.add_space(26.0);
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("回收站是空的").font(kai(17.0)).color(t.on_surface_variant));
                                ui.add_space(4.0);
                                ui.label(RichText::new("在便签上右键，或点击右上角“删除”即可移到回收站").size(10.0).color(t.date_text));
                            });
                            ui.add_space(26.0);
                            return;
                        }
                        for e in &entries {
                            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::hover());
                            let armed = confirm_delete
                                .as_ref()
                                .map(|(id, until)| id == &e.id && now < *until)
                                .unwrap_or(false);
                            let p = ui.painter();
                            p.rect_filled(row_rect, CornerRadius::same(7), rgba(t.on_bg, if t.is_dark { 12 } else { 6 }));
                            p.rect_stroke(
                                row_rect,
                                CornerRadius::same(7),
                                Stroke::new(1.0_f32, if armed { rgba(t.accent, 170) } else { rgba(t.on_bg, 16) }),
                                StrokeKind::Inside,
                            );
                            let text_rect = Rect::from_min_max(
                                pos2(row_rect.left() + 12.0, row_rect.top() + 9.0),
                                pos2(row_rect.right() - 196.0, row_rect.bottom() - 7.0),
                            );
                            let mut child =
                                ui.new_child(egui::UiBuilder::new().max_rect(text_rect).layout(Layout::top_down(Align::LEFT)));
                            child.label(RichText::new(cut(&e.display_name, 28)).font(kai(14.0)).color(t.on_bg));
                            child.add_space(1.0);
                            child.label(
                                RichText::new(format!(
                                    "{}  ·  删除于 {}  ·  {}",
                                    cut(&e.original_rel, 24),
                                    clock::format_datetime(e.deleted_at),
                                    fmt_size(e.size)
                                ))
                                .size(9.5)
                                .color(t.date_text),
                            );
                            let btn_rect = Rect::from_min_max(
                                pos2(row_rect.right() - 186.0, row_rect.top() + 14.0),
                                pos2(row_rect.right() - 8.0, row_rect.bottom() - 14.0),
                            );
                            let mut bui =
                                ui.new_child(egui::UiBuilder::new().max_rect(btn_rect).layout(Layout::right_to_left(Align::Center)));
                            if ghost_button(&mut bui, if armed { "确认彻底删除" } else { "彻底删除" }, t, true) {
                                if armed {
                                    delete_id = Some(e.id.clone());
                                } else {
                                    set_confirm = Some((e.id.clone(), now + Duration::from_secs(4)));
                                }
                            }
                            if ghost_button(&mut bui, "恢复", t, false) {
                                restore_id = Some(e.id.clone());
                            }
                            ui.add_space(6.0);
                        }
                    });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "完成", t) {
                        close = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("Esc 关闭").size(9.5).color(t.date_text));
                    });
                });
            });
        if let Some((id, until)) = set_confirm {
            self.trash_confirm_delete = Some((id, until));
        }
        if set_empty_confirm {
            self.trash_confirm_empty_until = Some(now + Duration::from_secs(4));
        }
        if let Some(id) = restore_id {
            self.restore_trash_entry(&id);
        }
        if let Some(id) = delete_id {
            self.trash_confirm_delete = None;
            self.delete_trash_entry(&id);
        }
        if empty_now {
            self.trash_confirm_empty_until = None;
            self.empty_trash_all();
        }
        if close {
            self.close_trash();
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
            .order(Order::Middle)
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
    // 遮罩放在 Middle 层：盖住底层主界面、吞掉外侧点击，但永远低于 Foreground 的对话框。
    // 若与对话框同层，遮罩被点到后会被 egui 提到顶层，反过来盖住对话框，表现为“打开后卡住、点什么都没反应”。
    egui::Area::new(Id::new("zhiqian_modal_backdrop"))
        .order(Order::Middle)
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

fn compact_icon_button(ui: &mut Ui, glyph: &str, t: &Theme, tip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(5), rgba(t.primary, 40));
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(13.0),
        if resp.hovered() { t.accent } else { t.on_surface_variant },
    );
    resp.clicked()
}

fn primary_button(ui: &mut Ui, label: &str, t: &Theme) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(12.0), t.on_primary);
    let size = Vec2::new((galley.size().x + 32.0).max(72.0), 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let p = ui.painter();
    let fill = if hovered { rgba(t.primary, 220) } else { t.primary };
    p.rect_filled(rect, CornerRadius::same(6), fill);
    p.galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        t.on_primary,
    );
    resp.clicked()
}

fn ghost_button(ui: &mut Ui, label: &str, t: &Theme, danger: bool) -> bool {
    let color = if danger { t.accent } else { t.on_surface_variant };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(11.0), color);
    let size = Vec2::new((galley.size().x + 20.0).max(56.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let p = ui.painter();
    if hovered {
        p.rect_filled(rect, CornerRadius::same(6), rgba(t.primary, 36));
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, if hovered { rgba(t.accent, 160) } else { rgba(t.on_surface_variant, 70) }),
        StrokeKind::Inside,
    );
    p.galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    resp.clicked()
}

fn toggle_row(ui: &mut Ui, label: &str, hint: &str, value: bool, t: &Theme) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 20.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            clicked = true;
        }
        let p = ui.painter();
        let track = if value { t.primary } else { rgba(t.on_bg, if t.is_dark { 46 } else { 34 }) };
        p.rect_filled(rect, CornerRadius::same(10), track);
        let cx = if value { rect.right() - 10.0 } else { rect.left() + 10.0 };
        let knob = if t.is_dark { t.on_bg } else { Color32::WHITE };
        p.circle_filled(pos2(cx, rect.center().y), 7.0, knob);
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(label).size(11.5).color(t.on_bg));
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(9.5).color(t.date_text));
            }
        });
    });
    if clicked {
        !value
    } else {
        value
    }
}

fn choice_row(ui: &mut Ui, label: &str, options: &[&str], current: usize, t: &Theme) -> Option<usize> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(Vec2::new(64.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
            ui.label(RichText::new(label).size(11.5).color(t.on_surface_variant));
        });
        for (i, opt) in options.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(64.0, 28.0), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let sel = i == current;
            let p = ui.painter();
            if sel {
                p.rect_filled(rect, CornerRadius::same(6), rgba(t.primary, if t.is_dark { 70 } else { 46 }));
                p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0_f32, rgba(t.accent, 170)), StrokeKind::Inside);
            } else if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(6), rgba(t.on_bg, 12));
            }
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                *opt,
                FontId::proportional(11.0),
                if sel { t.accent } else { t.on_surface_variant },
            );
            if resp.clicked() && !sel {
                picked = Some(i);
            }
            ui.add_space(4.0);
        }
    });
    picked
}

/// 设置 →「外观主题」里的一张主题预览卡（纸面缩略 + 名称 + 选中标记）。
fn theme_card(ui: &mut Ui, i: usize, th: &Theme, current: usize, picked: &mut Option<usize>) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(102.0, 80.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let is_cur = i == current;
    let border = if is_cur {
        Stroke::new(1.6_f32, th.accent)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, th.on_surface_variant)
    } else {
        Stroke::new(1.0_f32, th.outline)
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(7), th.bg);
    p.rect_stroke(rect, CornerRadius::same(7), border, StrokeKind::Inside);
    let paper = rect.shrink(8.0);
    let header = Rect::from_min_size(pos2(paper.left(), paper.top()), Vec2::new(paper.width(), 24.0));
    p.rect_filled(header, CornerRadius::same(3), th.surface);
    p.circle_filled(pos2(paper.left() + 8.0, paper.top() + 8.0), 2.4, th.primary);
    p.line_segment(
        [pos2(paper.left() + 15.0, paper.top() + 8.0), pos2(paper.left() + 42.0, paper.top() + 8.0)],
        Stroke::new(2.2_f32, th.on_bg),
    );
    p.circle_filled(pos2(paper.left() + 5.0, paper.top() + 22.0), 2.4, th.accent);
    p.line_segment(
        [pos2(paper.left() + 13.0, paper.top() + 22.0), pos2(paper.right() - 8.0, paper.top() + 22.0)],
        Stroke::new(2.0_f32, rgba(th.on_surface_variant, 170)),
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
        *picked = Some(i);
    }
}

/// 从本帧的键盘事件里读出一个完整组合键（修饰键 + 一个主键）。
/// 只有修饰键的按键先忽略；Esc 取消录制。
fn capture_combo(ctx: &Context) -> Option<hotkey::HotkeyCombo> {
    let mut out = None;
    let mut cancel = false;
    ctx.input(|i| {
        if i.key_pressed(Key::Escape) {
            cancel = true;
            return;
        }
        let m = i.modifiers;
        for ev in &i.events {
            if let Event::Key { key, pressed: true, .. } = ev {
                if let Some(vk) = egui_key_to_vk(*key) {
                    out = Some(hotkey::HotkeyCombo { ctrl: m.ctrl, shift: m.shift, alt: m.alt, vk });
                }
            }
        }
    });
    if cancel {
        return None;
    }
    out
}

/// egui 的按键 → Win32 虚拟键码（够设置界面用即可）。
fn egui_key_to_vk(key: Key) -> Option<u32> {
    use Key::*;
    let vk = match key {
        Space => 0x20,
        Enter => 0x0D,
        Tab => 0x09,
        Backspace => 0x08,
        Insert => 0x2D,
        Delete => 0x2E,
        Home => 0x24,
        End => 0x23,
        PageUp => 0x21,
        PageDown => 0x22,
        ArrowLeft => 0x25,
        ArrowUp => 0x26,
        ArrowRight => 0x27,
        ArrowDown => 0x28,
        Num0 => 0x30,
        Num1 => 0x31,
        Num2 => 0x32,
        Num3 => 0x33,
        Num4 => 0x34,
        Num5 => 0x35,
        Num6 => 0x36,
        Num7 => 0x37,
        Num8 => 0x38,
        Num9 => 0x39,
        A => 0x41,
        B => 0x42,
        C => 0x43,
        D => 0x44,
        E => 0x45,
        F => 0x46,
        G => 0x47,
        H => 0x48,
        I => 0x49,
        J => 0x4A,
        K => 0x4B,
        L => 0x4C,
        M => 0x4D,
        N => 0x4E,
        O => 0x4F,
        P => 0x50,
        Q => 0x51,
        R => 0x52,
        S => 0x53,
        T => 0x54,
        U => 0x55,
        V => 0x56,
        W => 0x57,
        X => 0x58,
        Y => 0x59,
        Z => 0x5A,
        F1 => 0x70,
        F2 => 0x71,
        F3 => 0x72,
        F4 => 0x73,
        F5 => 0x74,
        F6 => 0x75,
        F7 => 0x76,
        F8 => 0x77,
        F9 => 0x78,
        F10 => 0x79,
        F11 => 0x7A,
        F12 => 0x7B,
        _ => return None,
    };
    Some(vk)
}

/// Enter inserted one newline at `cursor_char`; if it was pressed on a list
/// item, continue the list (task / bullet / ordered) or exit on an empty item.
fn try_continue_list(prev: &str, now: &str, cursor_char: usize) -> Option<(String, usize)> {
    if now.len() != prev.len() + 1 {
        return None;
    }
    let byte = markdown::char_to_byte(now, cursor_char);
    if byte == 0 || byte > now.len() || !now[..byte].ends_with('\n') {
        return None;
    }
    let mut without = String::with_capacity(prev.len());
    without.push_str(&now[..byte - 1]);
    without.push_str(&now[byte..]);
    if without != prev {
        return None;
    }
    markdown::apply_list_continuation(now, cursor_char)
}

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

/// Rich reading view: headings, paragraphs, lists/tasks, quotes with a side bar,
/// fenced code blocks with a language tag, GFM tables with per-column alignment
/// and zebra rows, rules. Returns (scrolled_to_find_match, clicked_task_line).
#[allow(clippy::too_many_arguments)]
fn paint_read_blocks(
    ui: &mut Ui,
    ctx: &Context,
    blocks: &[Block],
    width: f32,
    base: f32,
    line_mul: f32,
    query: &str,
    t: &Theme,
    scroll_line: Option<usize>,
) -> (bool, Option<usize>) {
    let left = ui.cursor().min.x;
    let y0 = ui.cursor().min.y;
    let right = left + width;
    let mut y = y0;
    let mut scroll_rect: Option<Rect> = None;
    let mut toggled: Option<usize> = None;
    let body = FontId::proportional(base);
    let line_h = base * line_mul;
    let mono = FontId::monospace(base * 0.88);

    for b in blocks {
        let by_start = y;
        match &b.kind {
            BlockKind::Heading { level, text } => {
                // The first H1 is already shown in the title field above the paper.
                if *level == 1 && b.line_start == 0 {
                    continue;
                }
                if y > y0 {
                    y += base * if *level <= 1 { 0.8 } else { 0.6 };
                }
                let size = match level {
                    1 => base * 1.78,
                    2 => base * 1.45,
                    _ => base * 1.2,
                };
                let g = inline_galley(ctx, text, width, kai(size), base * 0.88, line_mul * 1.2, t.on_bg, true, query, t);
                let h = g.size().y.max(size * 1.36);
                ui.painter().galley(pos2(left, y), g, t.on_bg);
                y += h + base * 0.42;
            }
            BlockKind::Paragraph(text) => {
                if text.trim().is_empty() {
                    y += line_h * 0.55;
                } else {
                    let g = inline_galley(ctx, text, width, body.clone(), base * 0.88, line_mul, t.on_bg, true, query, t);
                    let h = g.size().y;
                    ui.painter().galley(pos2(left, y), g, t.on_bg);
                    y += h + line_h * 0.42;
                }
            }
            BlockKind::List { marker, task, text } => {
                let indent = 4.0;
                let text_x = left + 28.0;
                let text_w = (width - 28.0).max(40.0);
                if let Some(done) = task {
                    let g = inline_galley(
                        ctx,
                        text,
                        text_w,
                        body.clone(),
                        base * 0.88,
                        line_mul,
                        if *done { t.date_text } else { t.on_bg },
                        true,
                        query,
                        t,
                    );
                    let h = g.size().y.max(line_h);
                    let box_size = (base * 0.92).clamp(13.0, 18.0);
                    let box_rect = Rect::from_min_size(
                        pos2(left + indent, y + (line_h - box_size) * 0.5),
                        Vec2::splat(box_size),
                    );
                    let p = ui.painter();
                    let fill = if *done {
                        t.primary
                    } else if t.is_dark {
                        rgba(t.on_bg, 16)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 180)
                    };
                    p.rect_filled(box_rect, CornerRadius::same(3), fill);
                    p.rect_stroke(
                        box_rect,
                        CornerRadius::same(3),
                        Stroke::new(
                            1.2_f32,
                            if *done { t.primary } else { rgba(t.on_surface_variant, 150) },
                        ),
                        StrokeKind::Inside,
                    );
                    if *done {
                        let p1 = pos2(box_rect.left() + box_size * 0.24, box_rect.center().y + box_size * 0.02);
                        let p2 = pos2(box_rect.left() + box_size * 0.43, box_rect.center().y + box_size * 0.21);
                        let p3 = pos2(box_rect.left() + box_size * 0.78, box_rect.center().y - box_size * 0.22);
                        p.line_segment([p1, p2], Stroke::new(1.6_f32, t.on_primary));
                        p.line_segment([p2, p3], Stroke::new(1.6_f32, t.on_primary));
                    }
                    ui.painter().galley(pos2(text_x, y), g, t.on_bg);
                    if ui
                        .interact(box_rect.expand(4.0), Id::new(("read_task", b.line_start)), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        toggled = Some(b.line_start);
                    }
                    y += h + line_h * 0.24;
                } else {
                    let g = inline_galley(ctx, text, text_w, body.clone(), base * 0.88, line_mul, t.on_bg, true, query, t);
                    let h = g.size().y.max(line_h);
                    if marker == "•" {
                        ui.painter().circle_filled(
                            pos2(left + indent + 4.0, y + line_h * 0.5),
                            (base * 0.13).clamp(2.0, 3.4),
                            t.accent,
                        );
                    } else {
                        ui.painter().text(
                            pos2(left + indent + 2.0, y + line_h * 0.5),
                            Align2::LEFT_CENTER,
                            marker,
                            FontId::proportional(base * 0.9),
                            t.accent,
                        );
                    }
                    ui.painter().galley(pos2(text_x, y), g, t.on_bg);
                    y += h + line_h * 0.24;
                }
            }
            BlockKind::Quote(lines) => {
                let text = lines.join("\n");
                let g = inline_galley(
                    ctx,
                    &text,
                    (width - 38.0).max(40.0),
                    kai(base * 1.02),
                    base * 0.88,
                    line_mul * 1.02,
                    t.on_surface_variant,
                    true,
                    query,
                    t,
                );
                let pad_y = base * 0.55;
                let h = g.size().y.max(line_h) + pad_y * 2.0;
                let rect = Rect::from_min_size(pos2(left, y), Vec2::new(width, h));
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(5), rgba(t.primary, if t.is_dark { 26 } else { 18 }));
                p.rect_filled(
                    Rect::from_min_size(pos2(left, y + 2.0), Vec2::new(3.0, (h - 4.0).max(0.0))),
                    CornerRadius::same(2),
                    t.accent,
                );
                p.galley(pos2(left + 18.0, y + pad_y), g, t.on_surface_variant);
                y += h + line_h * 0.42;
            }
            BlockKind::Code { lang, lines } => {
                let pad_x = base * 0.9;
                let pad_y = base * 0.7;
                let code_lh = (base * line_mul * 0.84).max(base * 1.3);
                let has_lang = !lang.trim().is_empty();
                let top_extra = if has_lang { base * 1.15 } else { 0.0 };
                let mut galleys: Vec<(Arc<Galley>, f32)> = Vec::with_capacity(lines.len());
                let mut inner_h = 0.0;
                for line in lines {
                    let shown = if line.is_empty() { " " } else { line.as_str() };
                    let g = plain_galley(ctx, shown, (width - pad_x * 2.0).max(40.0), mono.clone(), code_lh, t.on_bg, query, t);
                    let gh = g.size().y.max(code_lh);
                    inner_h += gh;
                    galleys.push((g, gh));
                }
                if lines.is_empty() {
                    inner_h = code_lh;
                }
                let h = inner_h + pad_y * 2.0 + top_extra;
                let rect = Rect::from_min_size(pos2(left, y), Vec2::new(width, h));
                let bg = if t.is_dark {
                    Color32::from_rgb(20, 21, 23)
                } else {
                    Color32::from_rgb(244, 241, 236)
                };
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(6), bg);
                p.rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, rgba(t.on_bg, if t.is_dark { 28 } else { 18 })),
                    StrokeKind::Inside,
                );
                if has_lang {
                    p.text(
                        pos2(right - pad_x, y + base * 0.62),
                        Align2::RIGHT_CENTER,
                        lang.trim(),
                        FontId::monospace(base * 0.68),
                        t.date_text,
                    );
                }
                let mut cy = y + pad_y + top_extra;
                for (g, gh) in galleys {
                    p.galley(pos2(left + pad_x, cy), g, t.on_bg);
                    cy += gh;
                }
                y += h + line_h * 0.5;
            }
            BlockKind::Table { header, aligns, rows } => {
                let ncol = header
                    .len()
                    .max(aligns.len())
                    .max(rows.iter().map(|r| r.len()).max().unwrap_or(0))
                    .max(1);
                let cell_size = base * 0.92;
                let cell_font = FontId::proportional(cell_size);
                let head_font = bold(cell_size);
                let cell_lh = (line_mul * cell_size).max(base * 1.35);
                let pad_x = base * 0.62;
                let pad_y = base * 0.4;
                let cell_text = |row: &[String], c: usize| -> String { row.get(c).cloned().unwrap_or_default() };
                let mut col_w = vec![base * 3.2; ncol];
                for c in 0..ncol {
                    let hg = plain_galley(ctx, &cell_text(header, c), f32::INFINITY, head_font.clone(), cell_lh, t.on_bg, "", t);
                    col_w[c] = col_w[c].max(hg.size().x + pad_x * 2.0);
                    for r in rows {
                        let g = plain_galley(ctx, &cell_text(r, c), f32::INFINITY, cell_font.clone(), cell_lh, t.on_bg, "", t);
                        col_w[c] = col_w[c].max(g.size().x + pad_x * 2.0);
                    }
                }
                let natural: f32 = col_w.iter().sum();
                if natural > width && natural > 0.0 {
                    let k = width / natural;
                    for w in col_w.iter_mut() {
                        *w *= k;
                    }
                }
                let total_w: f32 = col_w.iter().sum::<f32>().min(width);
                let head_cells: Vec<Arc<Galley>> = (0..ncol)
                    .map(|c| {
                        let w = (col_w[c] - pad_x * 2.0).max(8.0);
                        plain_galley(ctx, &cell_text(header, c), w, head_font.clone(), cell_lh, t.on_bg, query, t)
                    })
                    .collect();
                let head_h = head_cells
                    .iter()
                    .map(|g| g.size().y)
                    .fold(cell_lh, f32::max)
                    + pad_y * 2.0;
                let mut body_galleys: Vec<Vec<Arc<Galley>>> = Vec::new();
                let mut row_heights: Vec<f32> = Vec::new();
                for r in rows {
                    let gs: Vec<Arc<Galley>> = (0..ncol)
                        .map(|c| {
                            let w = (col_w[c] - pad_x * 2.0).max(8.0);
                            plain_galley(ctx, &cell_text(r, c), w, cell_font.clone(), cell_lh, t.on_bg, query, t)
                        })
                        .collect();
                    let rh = gs.iter().map(|g| g.size().y).fold(cell_lh, f32::max) + pad_y * 2.0;
                    row_heights.push(rh);
                    body_galleys.push(gs);
                }
                let table_h = head_h + row_heights.iter().sum::<f32>();
                let p = ui.painter();
                let mut ry = y + head_h;
                for (ri, gs) in body_galleys.iter().enumerate() {
                    if ri % 2 == 1 {
                        p.rect_filled(
                            Rect::from_min_size(pos2(left, ry), Vec2::new(total_w, row_heights[ri])),
                            CornerRadius::ZERO,
                            rgba(t.on_bg, if t.is_dark { 10 } else { 6 }),
                        );
                    }
                    let mut cx = left;
                    for c in 0..ncol {
                        let g = &gs[c];
                        let align = aligns.get(c).copied().unwrap_or(MdAlign::Left);
                        let gx = match align {
                            MdAlign::Left => cx + pad_x,
                            MdAlign::Center => cx + (col_w[c] - g.size().x) * 0.5,
                            MdAlign::Right => cx + col_w[c] - pad_x - g.size().x,
                        };
                        p.galley(pos2(gx, ry + (row_heights[ri] - g.size().y) * 0.5), g.clone(), t.on_bg);
                        cx += col_w[c];
                    }
                    ry += row_heights[ri];
                }
                let mut cx = left;
                for c in 0..ncol {
                    let g = &head_cells[c];
                    let align = aligns.get(c).copied().unwrap_or(MdAlign::Left);
                    let gx = match align {
                        MdAlign::Left => cx + pad_x,
                        MdAlign::Center => cx + (col_w[c] - g.size().x) * 0.5,
                        MdAlign::Right => cx + col_w[c] - pad_x - g.size().x,
                    };
                    p.galley(pos2(gx, y + (head_h - g.size().y) * 0.5), g.clone(), t.on_bg);
                    p.line_segment([pos2(cx, y), pos2(cx, y + table_h)], Stroke::new(1.0_f32, rgba(t.on_bg, 18)));
                    cx += col_w[c];
                }
                let line_col = rgba(t.on_bg, if t.is_dark { 80 } else { 90 });
                let soft = rgba(t.on_bg, if t.is_dark { 22 } else { 26 });
                p.line_segment([pos2(left, y), pos2(left + total_w, y)], Stroke::new(1.2_f32, line_col));
                p.line_segment([pos2(left, y + head_h), pos2(left + total_w, y + head_h)], Stroke::new(1.4_f32, line_col));
                p.line_segment([pos2(left + total_w, y), pos2(left + total_w, y + table_h)], Stroke::new(1.0_f32, soft));
                let mut hy = y + head_h;
                for rh in &row_heights {
                    hy += *rh;
                    p.line_segment([pos2(left, hy), pos2(left + total_w, hy)], Stroke::new(1.0_f32, soft));
                }
                p.line_segment([pos2(left, y + table_h), pos2(left + total_w, y + table_h)], Stroke::new(1.2_f32, line_col));
                y += table_h + line_h * 0.68;
            }
            BlockKind::Rule => {
                y += line_h * 0.4;
                ui.painter()
                    .line_segment([pos2(left, y), pos2(right, y)], Stroke::new(1.1_f32, rgba(t.on_surface_variant, 100)));
                y += line_h * 0.6 + 4.0;
            }
            BlockKind::Blank => {
                y += line_h * 0.55;
            }
        }
        let by_end = y;
        if scroll_rect.is_none() {
            if let Some(line) = scroll_line {
                if line >= b.line_start && line < b.line_end.max(b.line_start + 1) {
                    scroll_rect = Some(Rect::from_min_max(pos2(left, by_start), pos2(right, by_end.max(by_start + 1.0))));
                }
            }
        }
    }

    let total_h = (y - y0).max(1.0);
    ui.allocate_space(Vec2::new(width, total_h));
    let mut scrolled = false;
    if let Some(r) = scroll_rect {
        ui.scroll_to_rect(r.expand2(Vec2::new(0.0, base * line_mul * 2.0)), Some(Align::Center));
        scrolled = true;
    }
    (scrolled, toggled)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // 工作台开着跨过午夜时自动进入新的一天；手动翻看历史日期则不打扰。
        self.sync_today_rollover();

        // 系统关闭（Alt+F4 等）与自绘 × 共用同一条保存拦截；“关闭时最小化到托盘”改为隐藏窗口
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.flush_current().is_ok() {
                if self.settings.close_to_tray && !self.force_close {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                }
            } else {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.report_close_blocked();
            }
        }

        // 托盘“退出纸签”：保存后真正关闭（try_close 会置 force_close）
        if tray::take_quit_request() {
            self.try_close(ctx);
        }

        // Esc：依次关闭最上层的查找、重命名、设置、回收站或历史对话框（冲突框必须明确选择，不能用 Esc 跳过）
        if self.conflict.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.review_open {
                self.review_open = false;
            } else if self.find_open {
                self.close_find();
            } else if self.rename.is_some() {
                self.rename = None;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.trash_open {
                self.close_trash();
            } else if self.history_open {
                self.close_history();
            } else if self.more_open {
                self.more_open = false;
            }
        }

        // 撕纸动效播放完毕：真正把便签移入回收站（列表在下一帧补位）
        if let Some(anim) = &self.tear {
            if anim.started.elapsed().as_millis() as u64 >= TEAR_MS {
                self.finish_tear();
            }
        }

        // 快捷键（模态框打开时只响应关闭，避免在后台误改状态）
        let modal_open = self.conflict.is_some()
            || self.history_open
            || self.settings_open
            || self.rename.is_some()
            || self.trash_open
            || self.review_open;

        // 托盘“新建便签”：没有模态框时新建一张并显示窗口
        if tray::take_new_note_request() && !modal_open && self.conflict.is_none() {
            if self.flush_current().is_ok() {
                self.create("未命名便签", None);
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            }
        }

        // 全局热键 / 托盘“快速记录”：把窗口提到前台（热键线程已完成，托盘线程已恢复）
        // 并关掉挡在前面的对话框，光标直接落进正文，抬手就能写。
        if hotkey::trigger_seq() != self.last_hotkey_seq || tray::take_quick_request() {
            self.last_hotkey_seq = hotkey::trigger_seq();
            self.focus_editor_from_summon(ctx);
        }
        self.release_hold_if_focus_lost(ctx);

        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        if ctrl && ctx.input(|i| i.key_pressed(Key::S)) {
            if modal_open {
                self.notify("请先处理当前对话框");
            } else if self.today_view {
                self.notify("今日记录已即时保存");
            } else {
                self.save_now_explicit();
            }
        }
        if !modal_open && ctrl && ctx.input(|i| i.key_pressed(Key::N)) {
            self.create("未命名便签", None);
        }
        if !modal_open && !self.today_view && ctrl && ctx.input(|i| i.key_pressed(Key::E)) {
            self.read_mode = !self.read_mode;
        }
        if !modal_open && ctrl && ctx.input(|i| i.key_pressed(Key::K)) {
            ctx.memory_mut(|m| m.request_focus(Id::new("search_box")));
        }
        if !modal_open && ctrl && ctx.input(|i| i.key_pressed(Key::F)) {
            if self.today_view {
                // 在今日工作台里 Ctrl+F 不打开普通便签的文内查找，
                // 而是聚焦侧栏的便签搜索（提示文案已明确是“普通便签”）。
                ctx.memory_mut(|m| m.request_focus(Id::new("search_box")));
            } else {
                self.open_find(ctx);
            }
        }

        // 450ms 防抖自动保存；失败后保留 dirty，2 秒后再试
        if self.dirty_since.is_some() && self.conflict.is_none() {
            let delay = if self.last_error.is_some() { 2000 } else { 450 };
            if self.last_save_attempt.elapsed().as_millis() >= delay {
                let _ = self.flush_current();
            }
        }

        // 确认删除 4 秒过期、撤销条 8 秒过期、回收站二段确认 4 秒过期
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
        if let Some((_, until)) = &self.trash_confirm_delete {
            if now >= *until {
                self.trash_confirm_delete = None;
            }
        }
        if let Some(until) = self.trash_confirm_empty_until {
            if now >= until {
                self.trash_confirm_empty_until = None;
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
        if t.wood {
            // 木质手帐：整窗铺深胡桃木纹，侧栏与主纸面浮在木面上
            paint_wood(
                &bg,
                screen,
                t.desk,
                Color32::from_rgb(72, 46, 26),
                Color32::from_rgb(176, 132, 88),
                66,
                0.0,
            );
        } else {
            bg.rect_filled(screen, CornerRadius::ZERO, t.desk);
            if let Some(ref tex) = self.desk_noise {
                bg.image(
                    tex.id(),
                    screen,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(screen.width() / 128.0, screen.height() / 128.0)),
                    Color32::from_white_alpha(22),
                );
            }
        }

        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let full = ui.available_rect_before_wrap();
            let side_rect = Rect::from_min_max(full.min, pos2(full.left() + 286.0, full.bottom()));
            let stage_rect = Rect::from_min_max(pos2(full.left() + 286.0, full.top()), full.max);
            let mut side_ui = ui.new_child(egui::UiBuilder::new().max_rect(side_rect).layout(Layout::top_down(Align::LEFT)));
            let mut stage_ui = ui.new_child(egui::UiBuilder::new().max_rect(stage_rect).layout(Layout::top_down(Align::LEFT)));
            self.render_sidebar(ctx, &mut side_ui);
            if self.today_view {
                self.render_today_stage(ctx, &mut stage_ui);
            } else {
                self.render_stage(ctx, &mut stage_ui);
            }
        });

        // 自绘窗口标题栏：右上角三大金刚键 + 置顶（拖拽/双击最大化也在这里统一处理）
        self.render_window_chrome(ctx);

        // 文内查找条（非模态）与模态框（后画的在上层）
        self.render_find(ctx);
        self.render_conflict(ctx);
        self.render_settings(ctx);
        self.render_export(ctx);
        self.render_trash(ctx);
        self.render_rename(ctx);
        self.render_history(ctx);
        self.render_review(ctx);
        self.render_undo_bar(ctx);

        if let Some((msg, at)) = &self.toast {
            if at.elapsed().as_millis() < 2200 {
                let toast_rect = Rect::from_min_size(pos2(screen.center().x - 150.0, screen.bottom() - 48.0), Vec2::new(300.0, 32.0));
                ctx.layer_painter(LayerId::new(egui::Order::Foreground, Id::new("toast")))
                    .rect_filled(toast_rect, CornerRadius::same(7), rgba(t.on_bg, 238));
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
        if self.tear.is_some() {
            // 撕纸动效播放中：约 60fps 重绘，播完立刻停
            wait_ms = wait_ms.min(16);
        }
        if let Some((_, until)) = &self.trash_confirm_delete {
            let rem = (until.saturating_duration_since(Instant::now()).as_millis() as u64).max(16);
            wait_ms = wait_ms.min(rem);
        }
        if let Some(until) = self.trash_confirm_empty_until {
            let rem = (until.saturating_duration_since(Instant::now()).as_millis() as u64).max(16);
            wait_ms = wait_ms.min(rem);
        }
        if let Some((_, at)) = &self.toast {
            let rem = 2200u64.saturating_sub(at.elapsed().as_millis() as u64).max(16);
            wait_ms = wait_ms.min(rem);
        }
        // 保持前台期间要勤快一些，才能及时察觉用户切走并停止抢焦点
        if self.summon_hold_started.is_some() {
            wait_ms = wait_ms.min(120);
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
    // 系统托盘：左键恢复窗口，右键菜单可打开 / 快速记录 / 新建便签 / 退出（退出仍走保存拦截）
    tray::spawn();
    // 全局快捷键：Ctrl+Shift+Space 把主窗口叫到最前并聚焦正文（设置里可关闭）
    let initial_settings = Storage::for_user().load_settings();
    hotkey::spawn(
        initial_settings.quick_hotkey,
        hotkey::HotkeyCombo::from_setting(&initial_settings.hotkey_combo),
    );
    let options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1220.0, 800.0])
            .with_min_inner_size([860.0, 560.0])
            .with_decorations(false)
            .with_active(test_theme().is_none())
            .with_window_level(WindowLevel::Normal)
            .with_app_id("zhiqian.notes")
            .with_icon(assets::icon_data()),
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
        assert_eq!(reloaded.settings.theme, 2, "theme survives a restart");
        assert_eq!(reloaded.current, before);

        // Switching notes never changes the global theme anymore.
        app.open("关于笔记方式的一点想法.md");
        assert_eq!(app.settings.theme, 2);
        app.activate_note(&app.notes[0].clone());
        assert_eq!(app.settings.theme, 2);
        app.set_theme(9);
        assert_eq!(app.settings.theme, 2, "out-of-range themes are ignored");

        // v0.3.0：第 6 套「木质手帐」可选并持久化
        app.set_theme(5);
        assert_eq!(app.theme().name, "木质手帐");
        assert!(app.theme().wood);
        assert_eq!(storage.load_settings().theme, 5);
        assert_eq!(App::from_storage(&Context::default(), storage.clone()).settings.theme, 5);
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

    #[test]
    fn typography_and_tray_settings_persist_and_update_live() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        app.change_settings(|s| {
            s.font_size = 2;
            s.line_height = 0;
            s.content_width = 2;
            s.show_shortcuts = false;
            s.minimize_to_tray = true;
            s.close_to_tray = true;
        });
        assert_eq!(app.settings.font_px(), FONT_SIZE_CHOICES[2]);
        assert_eq!(app.settings.line_mul(), LINE_HEIGHT_CHOICES[0]);
        assert_eq!(app.settings.content_max_width(), CONTENT_WIDTH_CHOICES[2]);
        let saved = storage.load_settings();
        assert_eq!(saved.font_size, 2);
        assert_eq!(saved.line_height, 0);
        assert_eq!(saved.content_width, 2);
        assert!(!saved.show_shortcuts && saved.minimize_to_tray && saved.close_to_tray);

        // Out-of-range values are clamped before saving instead of breaking the UI.
        app.change_settings(|s| {
            s.font_size = 99;
            s.line_height = 99;
            s.content_width = 99;
        });
        assert_eq!(app.settings.font_size, 2);
        assert_eq!(app.settings.content_max_width(), CONTENT_WIDTH_CHOICES[2]);
        let ctx2 = Context::default();
        let reloaded = App::from_storage(&ctx2, storage.clone());
        assert_eq!(reloaded.settings.font_size, 2);
        assert!(reloaded.settings.close_to_tray && reloaded.settings.minimize_to_tray);
        assert!(!reloaded.settings.show_shortcuts);
    }

    #[test]
    fn enter_on_a_list_line_continues_tasks_bullets_and_numbers() {
        // Task item: Enter at the end of "买牛奶" appends a fresh "- [ ] ".
        let (text, cur) = try_continue_list("- [ ] 买牛奶", "- [ ] 买牛奶\n", 10).unwrap();
        assert_eq!(text, "- [ ] 买牛奶\n- [ ] ");
        assert_eq!(cur, 16);
        // Bullet list repeats its marker.
        let (text, cur) = try_continue_list("hello\n- item", "hello\n- item\n", 13).unwrap();
        assert_eq!(text, "hello\n- item\n- ");
        assert_eq!(cur, 15);
        // Ordered list increments.
        let (text, cur) = try_continue_list("1. first", "1. first\n", 9).unwrap();
        assert_eq!(text, "1. first\n2. ");
        assert_eq!(cur, 12);
        // Enter on an empty list item exits the list (marker removed, blank line kept).
        let (text, cur) = try_continue_list("- [ ] ", "- [ ] \n", 7).unwrap();
        assert_eq!(text, "\n");
        assert_eq!(cur, 1);
        // Plain lines and non-newline edits are left alone.
        assert!(try_continue_list("plain", "plain\n", 6).is_none());
        assert!(try_continue_list("- item", "- item!", 7).is_none());
    }

    #[test]
    fn find_matches_step_and_wrap_across_the_note() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        app.content = "# 今日必做\n\nalpha Beta alpha\n".into();
        app.find_open = true;
        app.find_query = "ALPHA".into();
        let m = app.find_matches_now();
        assert_eq!(m.len(), 2);
        assert_eq!(app.find_index, 0);
        app.find_pending_scroll = false;
        app.find_step(true);
        assert_eq!(app.find_index, 1);
        assert!(app.find_pending_scroll);
        app.find_step(true);
        assert_eq!(app.find_index, 0, "search wraps around");
        app.find_step(false);
        assert_eq!(app.find_index, 1, "reverse search wraps backwards");
        app.close_find();
        assert!(!app.find_open && app.find_query.is_empty());
        assert!(app.find_matches_now().is_empty());
    }

    #[test]
    fn trash_page_restores_deletes_and_empties_entries() {
        let vault = TempVault::new();
        let (_ctx, mut app, _storage) = app_with_vault(&vault);
        let other = "关于笔记方式的一点想法.md";
        app.delete_note_by_path(other);
        app.open_trash();
        assert!(app.trash_open);
        assert_eq!(app.trash_entries.len(), 1);
        let id = app.trash_entries[0].id.clone();
        assert_eq!(app.trash_entries[0].original_rel, other);

        app.trash_confirm_delete = Some((id.clone(), Instant::now() + Duration::from_secs(4)));
        app.restore_trash_entry(&id);
        assert!(vault.root.join(other).exists());
        assert!(app.notes.iter().any(|n| n.path == other));
        assert!(app.trash_entries.is_empty());
        assert_eq!(app.trash_count, 0);
        assert!(app.undo_delete.is_none(), "restoring clears the matching undo entry");

        app.delete_note_by_path(other);
        app.reload_trash();
        let id = app.trash_entries[0].id.clone();
        app.delete_trash_entry(&id);
        assert!(app.trash_entries.is_empty());
        assert!(!vault.root.join(".zhiqian/trash").join(&id).exists());

        let recreated = app.storage.create_note("", "关于笔记方式的一点想法", FIXTURE_IDEA).unwrap();
        app.notes.push(recreated);
        app.delete_note_by_path(other);
        app.reload_trash();
        assert_eq!(app.trash_entries.len(), 1);
        app.empty_trash_all();
        assert!(app.trash_entries.is_empty());
        assert_eq!(app.trash_count, 0);
        assert!(app.trash_open, "emptying keeps the trash page open with its empty state");
        app.close_trash();
        assert!(!app.trash_open);
    }

    #[test]
    fn markdown_toolbar_actions_update_content_selection_and_title() {
        let vault = TempVault::new();
        let (ctx, mut app, _storage) = app_with_vault(&vault);
        let editor_id = Id::new("editor_body");
        let stem = stem_of(&app.current);
        app.content = "买牛奶".into();
        app.editor_sel = Some((3, 3));
        app.apply_format_action(&ctx, editor_id, &stem, markdown::FormatAction::Task);
        assert_eq!(app.content, "- [ ] 买牛奶");
        assert_eq!(app.editor_sel, Some((9, 9)));
        assert!(app.dirty_since.is_some(), "toolbar edits go through the normal autosave path");
        assert_eq!(ctx.memory(|m| m.focused()), Some(editor_id), "focus returns to the editor after a toolbar click");

        // Inline bold wraps the stored selection and keeps the inner text selected.
        app.content = "重点内容".into();
        app.editor_sel = Some((0, 2));
        app.apply_format_action(&ctx, editor_id, &stem, markdown::FormatAction::Bold);
        assert_eq!(app.content, "**重点**内容");
        assert_eq!(app.editor_sel, Some((2, 4)));

        // The title buffer follows the content when a heading prefix is applied.
        app.content = "正文".into();
        app.editor_sel = Some((1, 1));
        app.apply_format_action(&ctx, editor_id, &stem, markdown::FormatAction::Heading);
        assert_eq!(app.content, "## 正文");
        assert_eq!(app.editor_sel, Some((4, 4)));
        assert_eq!(app.title_buf, display_title(&app.content, &stem));
    }

    #[test]
    fn workbench_capture_routes_by_prefix_into_three_markdown_files() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        assert!(app.today_view, "启动默认进入工作台");
        let date = app.today_key.clone();

        app.today_capture = "完成供应商报价核对".into();
        assert!(app.capture_today_entry());
        app.today_capture = "#t 整理渠道名单".into();
        assert!(app.capture_today_entry());
        app.today_capture = "#n 需求评审要补验收标准".into();
        assert!(app.capture_today_entry());
        assert!(app.today_capture.is_empty());

        let inbox = daily::parse_items(&storage.read_inbox().unwrap());
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].text, "完成供应商报价核对");
        assert!(!inbox[0].done && !inbox[0].checkbox, "inbox lines stay plain notes");
        let tasks = daily::parse_items(&storage.read_daily_log(&date).unwrap());
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].text, "整理渠道名单");
        assert!(tasks[0].checkbox && !tasks[0].done, "#t becomes an open task");
        let thoughts = daily::parse_items(&storage.read_thoughts(&date).unwrap());
        assert_eq!(thoughts.len(), 1);
        assert_eq!(thoughts[0].text, "需求评审要补验收标准");
        assert_eq!(tasks[0].time.len(), 5, "capture stamps HH:MM");
        assert!(storage.list_notes(&std::collections::HashMap::new()).iter().all(|n| n.path.ends_with(".md")), "workbench files never join the notes list");

        let reloaded = App::from_storage(&Context::default(), storage.clone());
        assert_eq!(daily::parse_items(&reloaded.inbox_log).len(), 1, "restart reloads the inbox");
        assert_eq!(daily::parse_items(&reloaded.today_log).len(), 1);
        assert_eq!(daily::parse_items(&reloaded.thoughts_log).len(), 1);
    }

    #[test]
    fn workbench_moves_items_between_columns_both_ways() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        app.today_capture = "下班去公园".into();
        assert!(app.capture_today_entry());
        assert_eq!(daily::parse_items(&app.inbox_log).len(), 1);

        // Inbox -> 今日待办: the item leaves the inbox and becomes an open task.
        assert!(app.move_item(workbench::Column::Inbox, 0, workbench::Column::Tasks));
        assert!(daily::parse_items(&app.inbox_log).is_empty());
        let tasks = daily::parse_items(&app.today_log);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].text, "下班去公园");
        assert!(tasks[0].checkbox && !tasks[0].done);
        assert!(storage.read_inbox().unwrap().contains("# 收件箱"));

        // Moving to 思路整理 then back to the inbox keeps exactly one copy.
        assert!(app.move_item(workbench::Column::Tasks, 0, workbench::Column::Thoughts));
        assert!(daily::parse_items(&app.today_log).is_empty());
        assert_eq!(daily::parse_items(&app.thoughts_log)[0].text, "下班去公园");
        assert!(app.move_item(workbench::Column::Thoughts, 0, workbench::Column::Inbox));
        let inbox = daily::parse_items(&app.inbox_log);
        assert_eq!(inbox.len(), 1);
        assert!(!inbox[0].checkbox, "returning to the inbox restores a plain note line");
        assert!(daily::parse_items(&app.thoughts_log).is_empty());
        assert!(app.today_deleted.is_some(), "the move leaves an undoable removal");
        assert!(app.undo_today_delete());
        assert_eq!(daily::parse_items(&app.thoughts_log).len(), 1, "undo restores the source line");
    }

    #[test]
    fn workbench_tasks_toggle_and_report_only_uses_tasks() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        for text in ["#t 完成报价核对", "#t 整理渠道名单", "随手记在收件箱"] {
            app.today_capture = text.into();
            assert!(app.capture_today_entry());
        }
        app.today_capture = "#n 评审要补验收标准".into();
        assert!(app.capture_today_entry());
        assert!(app.generate_today_report().is_ok(), "open tasks already produce a report");
        let first_report = app.current.clone();
        let first = fs::read_to_string(vault.root.join(&first_report)).unwrap();
        assert!(first.contains("## 待跟进 / 明日计划\n\n- 完成报价核对\n"));
        assert!(!first.contains("随手记在收件箱"), "inbox rows never enter the report");
        assert!(!first.contains("评审要补验收标准"), "思路整理 entries never enter the report");

        app.today_view = true;
        assert!(app.toggle_task(0));
        let done = daily::parse_items(&storage.read_daily_log(&app.today_key).unwrap());
        assert!(done[0].done);
        assert!(app.generate_today_report().is_ok());
        let second = fs::read_to_string(vault.root.join(&app.current)).unwrap();
        assert!(second.contains("## 今日完成\n\n- 完成报价核对\n"));
        assert!(second.contains("## 待跟进 / 明日计划\n\n- 整理渠道名单\n"));
        assert!(!second.contains("随手记在收件箱"));

        // Unchecking returns the task to 待跟进.
        app.today_view = true;
        assert!(app.toggle_task(0));
        let open = daily::parse_items(&storage.read_daily_log(&app.today_key).unwrap());
        assert!(!open[0].done);
    }

    #[test]
    fn workbench_can_backfill_other_days_without_mixing_them() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        app.today_capture = "#t 今天完成的事".into();
        assert!(app.capture_today_entry());
        let today = app.today_key.clone();
        let yesterday = clock::add_days_to_key(&today, -1).unwrap();

        app.load_today_date(yesterday.clone(), false);
        assert_eq!(app.today_key, yesterday);
        assert!(!app.today_following, "browsing yesterday does not auto-roll with midnight");
        assert!(app.today_log.is_empty());
        app.today_capture = "#t 补记昨天的一件事".into();
        assert!(app.capture_today_entry());
        assert!(storage.read_daily_log(&yesterday).unwrap().contains("补记昨天的一件事"));
        assert!(!storage.read_daily_log(&today).unwrap().contains("补记昨天的一件事"));

        app.enter_today(true);
        assert_eq!(app.today_key, today, "sidebar home always returns to the real today");
        assert!(app.today_following);
        let tasks = daily::parse_items(&app.today_log);
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].text, "今天完成的事");
    }

    #[test]
    fn pinned_notes_sort_first_in_pin_order_and_survive_rename() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let idea = "关于笔记方式的一点想法.md";
        let today = "今日必做.md";
        assert!(!app.is_pinned(idea));

        app.toggle_pin(idea);
        assert!(app.is_pinned(idea));
        assert_eq!(storage.load_pins(), vec![idea.to_string()], "pins live in .zhiqian/pins.json");
        app.toggle_pin(today);
        assert_eq!(
            storage.load_pins(),
            vec![today.to_string(), idea.to_string()],
            "newest pinned note goes first"
        );

        let mut list = app.notes.clone();
        list.sort_by(|a, b| note_list_order(a, b, &app.pins));
        assert_eq!(list[0].path, today);
        assert_eq!(list[1].path, idea);

        app.toggle_pin(today);
        assert!(!app.is_pinned(today));
        assert_eq!(storage.load_pins(), vec![idea.to_string()]);

        // 星标跟随重命名，并且不改动 .md 内容中的任何标记
        app.begin_rename(idea);
        app.rename.as_mut().unwrap().buf = "改名后的想法".into();
        app.confirm_rename();
        assert!(app.is_pinned("改名后的想法.md"), "pin follows the rename");
        assert!(!app.is_pinned(idea));
        assert_eq!(storage.load_pins(), vec!["改名后的想法.md".to_string()]);

        let reloaded = App::from_storage(&Context::default(), storage.clone());
        assert!(reloaded.is_pinned("改名后的想法.md"), "pins survive a restart");
        assert_eq!(reloaded.notes.len(), 2);
    }

    #[test]
    fn deleting_with_paper_tear_animation_defers_removal_until_finished() {
        let vault = TempVault::new();
        let (_ctx, mut app, storage) = app_with_vault(&vault);
        let other = "关于笔记方式的一点想法.md";
        let card = Rect::from_min_size(pos2(14.0, 100.0), Vec2::new(250.0, 90.0));
        app.card_rects.insert(other.to_string(), card);
        assert!(app.settings.paper_tear, "animation is on by default");

        app.request_delete(other);
        assert!(app.tear.is_some(), "animation starts before the note is removed");
        assert!(vault.root.join(other).exists(), "file stays on disk while the card is tearing");
        assert!(app.notes.iter().any(|n| n.path == other));
        assert!(app.undo_delete.is_none());

        app.finish_tear();
        assert!(app.tear.is_none());
        assert!(!vault.root.join(other).exists(), "note moves to trash once the tear finishes");
        assert!(app.undo_delete.is_some(), "undo bar still appears after the animation");
        app.undo_delete_last();
        assert!(vault.root.join(other).exists(), "undo restores the torn note");

        // 关闭动效开关后立即删除，不再等待
        let current = app.current.clone();
        app.change_settings(|s| s.paper_tear = false);
        app.card_rects.insert(current.clone(), card);
        app.request_delete(&current);
        assert!(app.tear.is_none(), "no animation when the switch is off");
        assert!(!vault.root.join(&current).exists());
        assert!(!storage.load_settings().paper_tear, "switch persists");
        let reloaded = App::from_storage(&Context::default(), storage.clone());
        assert!(!reloaded.settings.paper_tear);
    }

    #[test]
    fn summon_clears_dialogs_and_opens_today_quick_capture_by_default() {
        let vault = TempVault::new();
        let (ctx, mut app, _storage) = app_with_vault(&vault);
        // 呼出前在普通便签里开着几个浮层，模拟“翻了下设置就去别的程序了”。
        app.today_view = false;
        app.read_mode = true;
        app.settings_open = true;
        app.more_open = true;
        app.export_open = true;

        app.focus_editor_from_summon(&ctx);

        assert!(!app.settings_open, "设置对话框会被关掉，不能挡住正文");
        assert!(!app.more_open);
        assert!(!app.export_open);
        assert!(app.today_view, "默认呼出到今日工作台");
        assert!(app.today_focus, "光标应落在今日速记框");
        assert!(!app.editor_focus, "今日速记和普通便签编辑焦点互斥");
        assert!(app.review_open == false);
    }

    #[test]
    fn summon_can_still_return_to_the_current_note_when_preferred() {
        let vault = TempVault::new();
        let (ctx, mut app, _storage) = app_with_vault(&vault);
        app.change_settings(|s| s.summon_to_today = false);
        app.today_view = true;
        app.read_mode = true;
        app.settings_open = true;

        app.focus_editor_from_summon(&ctx);

        assert!(!app.today_view, "旧习惯：呼出后回到当前便签");
        assert!(!app.read_mode);
        assert!(app.editor_focus);
        assert!(!app.today_focus);
        assert!(!app.current.is_empty());
    }

    #[test]
    fn legacy_summon_creates_a_note_when_the_folder_is_empty() {
        let vault = TempVault::new();
        let ctx = Context::default();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let mut app = App::from_storage(&ctx, storage.clone());
        app.change_settings(|s| s.summon_to_today = false);
        assert!(app.current.is_empty(), "空目录启动时没有当前便签");

        app.focus_editor_from_summon(&ctx);

        assert!(!app.current.is_empty(), "呼出后直接有一张可写的便签");
        assert!(storage.list_notes(&std::collections::HashMap::new()).iter().any(|n| n.path == app.current));
        assert!(app.editor_focus);
        assert!(!app.today_view);
    }

    #[test]
    fn summon_does_not_steal_focus_from_a_conflict_dialog() {
        let vault = TempVault::new();
        let (ctx, mut app, _storage) = app_with_vault(&vault);
        app.conflict = Some(Conflict { path: app.current.clone(), disk_content: Some(String::new()) });
        app.editor_focus = false;

        app.focus_editor_from_summon(&ctx);

        assert!(app.conflict.is_some(), "冲突必须由用户明确选择，弹窗不能被关掉");
        assert!(!app.editor_focus, "有冲突时不抢焦点，避免误改内容");
        assert!(!app.today_focus);
    }
}
