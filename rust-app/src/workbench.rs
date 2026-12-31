//! The "today" workbench: a calm three-column landing page that separates
//! captured thoughts (收件箱), committed work (今日待办) and free-form thinking
//! (思路整理), plus the end-of-day wrap-up flow. All state is plain Markdown;
//! `daily.rs` owns parsing and report building so this file stays UI-only.

use super::*;
use crate::daily::{self, WorkItem};

/// Which column a row belongs to. Kept identical to the order the three panels
/// are drawn in, so it also serves as a stable UI salt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Column {
    Inbox,
    Tasks,
    Thoughts,
}

impl Column {
    fn index(self) -> u8 {
        match self {
            Column::Inbox => 0,
            Column::Tasks => 1,
            Column::Thoughts => 2,
        }
    }
}

#[derive(Clone, Debug)]
enum TodayAction {
    Capture,
    Review,
    PreviousDay,
    NextDay,
    BackToToday,
    /// Move the row `index` into the given column.
    Move(Column, usize, Column),
    /// Return a task to the inbox (or a thought back to the inbox).
    ToggleDone(usize),
    BeginEdit(Column, usize),
    SaveEdit(Column, usize),
    CancelEdit,
    Delete(Column, usize),
    UndoDelete,
    ToggleHideDone,
}

#[derive(Clone, Debug)]
enum ReviewAction {
    ToggleDone(usize),
    CopyPlain,
    Generate,
    Close,
}

/// The line removed by the last `take_item`, enough to put it back untouched.
#[derive(Clone, Debug)]
pub(super) struct DeletedToday {
    pub(super) date_key: String,
    pub(super) column: Column,
    pub(super) removed: daily::DeletedEntry,
    pub(super) text: String,
    pub(super) at: Instant,
}

impl App {
    /// Follow the wall clock while the user is on the live day.
    pub(super) fn sync_today_rollover(&mut self) {
        if !self.today_following {
            return;
        }
        let real = clock::local_date_string();
        if self.today_key != real {
            self.load_today_date(real, true);
        }
    }

    /// Reload all three columns for `key`. A failed read leaves the previous
    /// day on screen so a transient IO error never blanks the workbench.
    pub(super) fn load_today_date(&mut self, key: String, follow_real_today: bool) {
        if clock::parse_date_key(&key).is_none() {
            self.notify("日期无效，未切换工作日志");
            return;
        }
        let tasks = self.storage.read_daily_log(&key);
        let thoughts = self.storage.read_thoughts(&key);
        match (tasks, thoughts) {
            (Ok(tasks), Ok(thoughts)) => {
                self.today_key = key;
                self.today_log = tasks;
                self.thoughts_log = thoughts;
                self.today_following = follow_real_today;
                self.today_editing_col = None;
                self.today_edit_buf.clear();
                self.today_edit_focus = false;
                self.today_deleted = None;
                self.review_open = false;
            }
            (Err(e), _) | (_, Err(e)) => {
                self.today_following = false;
                self.notify(format!("读取工作台失败：{}", cut(&e.to_string(), 36)));
            }
        }
    }

    /// Open today's workbench (always the real current day).
    pub(super) fn enter_today(&mut self, focus_capture: bool) {
        let real = clock::local_date_string();
        if self.today_key != real || !self.today_following {
            self.load_today_date(real, true);
        }
        self.today_view = true;
        self.more_open = false;
        self.today_focus = focus_capture;
        if focus_capture {
            self.editor_focus = false;
        }
    }

    fn current_time(&self) -> String {
        let now = clock::local_now();
        format!("{:02}:{:02}", now.hour, now.minute)
    }

    fn column_log(&self, column: Column) -> &str {
        match column {
            Column::Inbox => &self.inbox_log,
            Column::Tasks => &self.today_log,
            Column::Thoughts => &self.thoughts_log,
        }
    }

    fn set_column_log(&mut self, column: Column, log: String) {
        match column {
            Column::Inbox => self.inbox_log = log,
            Column::Tasks => self.today_log = log,
            Column::Thoughts => self.thoughts_log = log,
        }
    }

    fn write_column(&self, column: Column, content: &str) -> Result<(), String> {
        let result = match column {
            Column::Inbox => self.storage.write_inbox(content),
            Column::Tasks => self.storage.write_daily_log(&self.today_key, content),
            Column::Thoughts => self.storage.write_thoughts(&self.today_key, content),
        };
        result.map_err(|e| e.to_string())
    }

    fn column_title(column: Column) -> &'static str {
        match column {
            Column::Inbox => "收件箱",
            Column::Tasks => "今日待办",
            Column::Thoughts => "思路整理",
        }
    }

    /// Quick capture: `#t` goes straight to 今日待办, `#n` to 思路整理, and
    /// anything else lands in 收件箱. The input is cleared only after the write
    /// succeeded so a failed save never loses what the user typed.
    pub(super) fn capture_today_entry(&mut self) -> bool {
        let raw = self.today_capture.trim().to_string();
        if raw.is_empty() {
            return false;
        }
        let (column, text) = match split_capture_prefix(&raw) {
            Some((column, rest)) => (column, rest),
            None => (Column::Inbox, raw.clone()),
        };
        if text.is_empty() {
            return false;
        }
        let time = self.current_time();
        let kind = Self::column_title(column);
        let next = daily::append_item(self.column_log(column).to_string().as_str(), kind, &time, &text, column == Column::Tasks);
        if next == self.column_log(column) {
            return false;
        }
        match self.write_column(column, &next) {
            Ok(()) => {
                self.set_column_log(column, next);
                self.today_capture.clear();
                self.today_editing_col = None;
                self.today_edit_buf.clear();
                self.today_edit_focus = false;
                self.review_open = false;
                if column != Column::Inbox {
                    self.notify(if column == Column::Tasks { "已加入今日待办" } else { "已加入思路整理" });
                }
                true
            }
            Err(e) => {
                self.notify(format!("记录失败：{}", cut(&e, 36)));
                false
            }
        }
    }

    /// Moving an item is a two-step write: append to the destination first, then
    /// remove from the source. If the second write fails the item is simply in
    /// both columns, which is recoverable; losing it is not.
    pub(super) fn move_item(&mut self, from: Column, index: usize, to: Column) -> bool {
        if from == to {
            return true;
        }
        let Some((_, item)) = daily::work_items_public(self.column_log(from)).into_iter().nth(index) else {
            self.notify("这条记录已不存在");
            return false;
        };
        let time = if item.time.is_empty() { self.current_time() } else { item.time.clone() };
        let kind = Self::column_title(to);
        let dest = daily::append_item(self.column_log(to).to_string().as_str(), kind, &time, &item.text, to == Column::Tasks);
        if dest != self.column_log(to) {
            if let Err(e) = self.write_column(to, &dest) {
                self.notify(format!("移动失败：{}", cut(&e, 36)));
                return false;
            }
            self.set_column_log(to, dest);
        }
        if let Some((source, removed)) = daily::take_item(self.column_log(from), index).map(|(l, d, _)| (l, d)) {
            if let Err(e) = self.write_column(from, &source) {
                // The destination already has the item, so the source copy is
                // harmless; report so the user can delete one of the two.
                self.notify(format!("已复制到目标栏，但源栏未删除：{}", cut(&e, 30)));
                return false;
            }
            self.set_column_log(from, source);
            self.today_deleted = Some(DeletedToday {
                date_key: self.today_key.clone(),
                column: from,
                removed,
                text: item.text.clone(),
                at: Instant::now(),
            });
        }
        self.today_editing_col = None;
        true
    }

    pub(super) fn toggle_task(&mut self, index: usize) -> bool {
        let Some(item) = daily::parse_items(&self.today_log).get(index).cloned() else {
            self.notify("这条待办已不存在");
            return false;
        };
        let Some(next) = daily::set_item_done(&self.today_log, index, !item.done) else {
            self.notify("无法更新这条待办");
            return false;
        };
        match self.storage.write_daily_log(&self.today_key, &next) {
            Ok(()) => {
                self.today_log = next;
                true
            }
            Err(e) => {
                self.notify(format!("更新待办失败：{}", cut(&e.to_string(), 36)));
                false
            }
        }
    }

    pub(super) fn begin_today_edit(&mut self, column: Column, index: usize) {
        if let Some(item) = daily::parse_items(self.column_log(column)).get(index) {
            self.today_editing_col = Some((column, index));
            self.today_edit_buf = item.text.clone();
            self.today_edit_focus = true;
            self.today_focus = false;
        }
    }

    pub(super) fn save_today_edit(&mut self, column: Column, index: usize) -> bool {
        let text = self.today_edit_buf.trim().to_string();
        if text.is_empty() {
            self.notify("内容不能为空");
            return false;
        }
        let Some(next) = daily::set_item_text(self.column_log(column), index, &text) else {
            self.notify("这条记录已不存在");
            return false;
        };
        match self.write_column(column, &next) {
            Ok(()) => {
                self.set_column_log(column, next);
                self.today_editing_col = None;
                self.today_edit_buf.clear();
                self.today_edit_focus = false;
                true
            }
            Err(e) => {
                self.notify(format!("修改失败：{}", cut(&e, 36)));
                false
            }
        }
    }

    pub(super) fn delete_today_entry(&mut self, column: Column, index: usize) -> bool {
        let Some((next, removed, item)) = daily::take_item(self.column_log(column), index) else {
            self.notify("这条记录已不存在");
            return false;
        };
        match self.write_column(column, &next) {
            Ok(()) => {
                self.set_column_log(column, next);
                self.today_editing_col = None;
                self.today_edit_buf.clear();
                self.today_edit_focus = false;
                self.today_deleted = Some(DeletedToday {
                    date_key: self.today_key.clone(),
                    column,
                    removed,
                    text: item.text,
                    at: Instant::now(),
                });
                true
            }
            Err(e) => {
                self.notify(format!("删除失败：{}", cut(&e, 36)));
                false
            }
        }
    }

    pub(super) fn undo_today_delete(&mut self) -> bool {
        let Some(deleted) = self.today_deleted.clone() else {
            return false;
        };
        if deleted.date_key != self.today_key {
            self.today_deleted = None;
            return false;
        }
        let Some(next) = daily::restore_deleted_entry(self.column_log(deleted.column), &deleted.removed) else {
            self.today_deleted = None;
            self.notify("记录已变化，无法撤销这次删除");
            return false;
        };
        match self.write_column(deleted.column, &next) {
            Ok(()) => {
                self.set_column_log(deleted.column, next);
                self.today_deleted = None;
                true
            }
            Err(e) => {
                self.notify(format!("撤销失败：{}", cut(&e, 36)));
                false
            }
        }
    }

    /// Daily report from 今日待办 only: checked items are "今日完成", open ones
    /// become "待跟进 / 明日计划". Inbox and 思路整理 stay out by design.
    pub(super) fn generate_today_report(&mut self) -> Result<String, String> {
        let tasks = daily::parse_items(&self.today_log);
        let report = daily::build_task_report(&self.today_key, &tasks)
            .ok_or_else(|| "今日待办还是空的，先记几条待办".to_string())?;
        let title = daily::report_title(&self.today_key);
        let note = self
            .storage
            .create_note("工作日报", &title, &report.markdown)
            .map_err(|e| e.to_string())?;
        self.notes.insert(0, note.clone());
        self.today_view = false;
        self.review_open = false;
        self.today_editing_col = None;
        self.today_edit_focus = false;
        self.activate_note(&note);
        self.last_error = None;
        Ok(note.path)
    }

    fn copy_today_plain(&mut self, ctx: &Context) {
        let tasks = daily::parse_items(&self.today_log);
        if let Some(report) = daily::build_task_report(&self.today_key, &tasks) {
            ctx.copy_text(report.plain);
            self.notify("已复制日报，可直接粘贴发送");
        } else {
            self.notify("今日待办还是空的");
        }
    }

    fn apply_today_action(&mut self, action: TodayAction) {
        match action {
            TodayAction::Capture => {
                let _ = self.capture_today_entry();
                self.today_focus = true;
            }
            TodayAction::Review => {
                self.review_open = true;
                self.today_focus = false;
            }
            TodayAction::PreviousDay => {
                if let Some(key) = clock::add_days_to_key(&self.today_key, -1) {
                    self.load_today_date(key, false);
                }
            }
            TodayAction::NextDay => {
                if let Some(key) = clock::add_days_to_key(&self.today_key, 1) {
                    let real = clock::local_date_string();
                    let follow = key == real;
                    self.load_today_date(key, follow);
                }
            }
            TodayAction::BackToToday => {
                let real = clock::local_date_string();
                self.load_today_date(real, true);
            }
            TodayAction::Move(from, index, to) => {
                let _ = self.move_item(from, index, to);
            }
            TodayAction::ToggleDone(index) => {
                let _ = self.toggle_task(index);
            }
            TodayAction::BeginEdit(column, index) => self.begin_today_edit(column, index),
            TodayAction::SaveEdit(column, index) => {
                let _ = self.save_today_edit(column, index);
            }
            TodayAction::CancelEdit => {
                self.today_editing_col = None;
                self.today_edit_buf.clear();
                self.today_edit_focus = false;
            }
            TodayAction::Delete(column, index) => {
                let _ = self.delete_today_entry(column, index);
            }
            TodayAction::UndoDelete => {
                let _ = self.undo_today_delete();
            }
            TodayAction::ToggleHideDone => {
                self.hide_done_tasks = !self.hide_done_tasks;
            }
        }
    }

    /// Today's paper page with three columns. It shares the editor's paper,
    /// theme and typography instead of introducing a separate dashboard look.
    pub(super) fn render_today_stage(&mut self, ctx: &Context, ui: &mut Ui) {
        if self
            .today_deleted
            .as_ref()
            .map(|d| d.date_key != self.today_key || d.at.elapsed() >= Duration::from_secs(6))
            .unwrap_or(false)
        {
            self.today_deleted = None;
        }
        let stage = ui.available_rect_before_wrap();
        let t = self.theme();
        let pad = 34.0;
        let paper = Rect::from_min_max(
            pos2(stage.left() + pad, stage.top() + pad + 4.0),
            pos2(stage.right() - pad, stage.bottom() - pad),
        );
        if let Some(ref tex) = self.noise {
            paint_paper_ruled(ui.painter(), paper, t.bg, tex, None, false, true, t);
        }
        let drag_top = Rect::from_min_max(pos2(stage.left(), 0.0), pos2(stage.right(), 38.0));
        if ui.interact(drag_top, Id::new("stage_drag"), Sense::click_and_drag()).dragged() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let content_rect = Rect::from_min_max(
            pos2(paper.left() + 40.0, paper.top() + 22.0),
            pos2(paper.right() - 40.0, paper.bottom() - 34.0),
        );
        let real_today = clock::local_date_string();
        let viewing_past = self.today_key != real_today;
        let (_, month, day) = clock::parse_date_key(&self.today_key).unwrap_or((0, 1, 1));
        let weekday = clock::weekday_cn(&self.today_key).unwrap_or("");
        let headline = format!("{month}月{day}日  ·  {weekday}");
        let eyebrow = if viewing_past { "回看工作日志" } else { "工作台" };
        let font_px = (self.settings.font_px() * 0.88).clamp(12.5, 16.5);
        let capture_px = (font_px + 0.8).clamp(13.5, 18.0);
        let deleted_hint = self.today_deleted.clone().filter(|d| d.date_key == self.today_key);

        let inbox = daily::parse_items(&self.inbox_log);
        let tasks = daily::parse_items(&self.today_log);
        let thoughts = daily::parse_items(&self.thoughts_log);
        let counts = (inbox.len(), tasks.iter().filter(|i| !i.done).count(), thoughts.len());
        let mut action: Option<TodayAction> = None;

        {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(content_rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            child.horizontal(|ui| {
                let controls_w = if viewing_past { 236.0 } else { 160.0 };
                let title_w = (ui.available_width() - controls_w).max(150.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(title_w, 52.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.label(RichText::new(eyebrow).size(9.0).color(if viewing_past { t.accent } else { t.date_text }));
                        ui.add_space(1.0);
                        ui.label(RichText::new(&headline).font(kai(26.0)).color(t.on_bg));
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, "收工整理", t) && action.is_none() {
                        action = Some(TodayAction::Review);
                    }
                    ui.add_space(4.0);
                    if compact_icon_button(ui, "›", t, "后一天") && action.is_none() {
                        action = Some(TodayAction::NextDay);
                    }
                    if compact_icon_button(ui, "‹", t, "前一天") && action.is_none() {
                        action = Some(TodayAction::PreviousDay);
                    }
                    if viewing_past && ghost_button(ui, "回到今天", t, false) && action.is_none() {
                        action = Some(TodayAction::BackToToday);
                    }
                });
            });
            child.add_space(8.0);

            if render_capture_card(&mut child, t, &mut self.today_capture, self.today_focus, capture_px) {
                if action.is_none() {
                    action = Some(TodayAction::Capture);
                }
            }
            if self.today_focus {
                self.today_focus = false;
            }
            child.add_space(8.0);

            if let Some(deleted) = deleted_hint {
                let label = format!("已从「{}」删除「{}」", column_label(deleted.column), cut(&deleted.text, 22));
                Frame::new()
                    .fill(rgba(t.accent, if t.is_dark { 26 } else { 18 }))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(&mut child, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).size(9.5).color(t.on_surface_variant));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if mini_text_button(ui, "撤销", Id::new("today_undo_delete"), t, true) && action.is_none() {
                                    action = Some(TodayAction::UndoDelete);
                                }
                            });
                        });
                    });
                child.add_space(6.0);
            }

            // `child` is a new_child UI whose available_height is clipped, so
            // derive the column height from the page rectangle instead: leave
            // room for header, capture card, hint line and the footer text.
            let columns_h = (content_rect.bottom() - child.cursor().top() - 8.0).max(160.0);
            let gap = 12.0;
            let total_w = child.available_width();
            let col_w = ((total_w - gap * 2.0) / 3.0).max(170.0);
            // Lay the three panels out by explicit rectangles: a nested
            // right-to-left ui inside horizontal_top cannot give the next
            // sibling a usable width, which pushed the third column off-screen.
            let columns_top = child.cursor().top();
            let mut pending: Option<TodayAction> = None;
            for (slot, (column, items)) in [
                (Column::Inbox, &inbox),
                (Column::Tasks, &tasks),
                (Column::Thoughts, &thoughts),
            ]
            .into_iter()
            .enumerate()
            {
                if pending.is_some() {
                    break;
                }
                let left = content_rect.left() + (col_w + gap) * slot as f32;
                let rect = Rect::from_min_max(
                    pos2(left, columns_top),
                    pos2(left + col_w, columns_top + columns_h),
                );
                let mut column_ui = child.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                if let Some(found) = render_column(
                    &mut column_ui,
                    column,
                    items,
                    t,
                    font_px,
                    columns_h,
                    col_w,
                    self.today_editing_col,
                    &mut self.today_edit_buf,
                    self.today_edit_focus,
                    self.hide_done_tasks,
                    &mut self.inbox_hovered,
                ) {
                    pending = Some(found);
                }
            }
            if let Some(found) = pending {
                action = Some(found);
            }
        }

        ui.painter().text(
            pos2(paper.left() + 40.0, paper.bottom() - 18.0),
            Align2::LEFT_CENTER,
            format!(
                "收件箱 {} · 待办 {} · 思路 {}  ·  全部写入本地 Markdown",
                counts.0, counts.1, counts.2
            ),
            FontId::proportional(9.0),
            rgba(t.date_text, 220),
        );
        if let Some(action) = action {
            self.apply_today_action(action);
        }
    }

    /// End-of-day wrap-up: the daily report follows 今日待办 only.
    pub(super) fn render_review(&mut self, ctx: &Context) {
        if !self.review_open {
            return;
        }
        let t = self.theme();
        modal_backdrop(ctx, t);
        let screen = ctx.screen_rect();
        let win_w = 920.0_f32.min((screen.width() - 48.0).max(380.0));
        let tasks = daily::parse_items(&self.today_log);
        let report = daily::build_task_report(&self.today_key, &tasks);
        let pretty_date = clock::pretty_date(&self.today_key).unwrap_or_else(|| self.today_key.clone());
        let done = tasks.iter().filter(|i| i.done).count();
        let open = tasks.iter().filter(|i| !i.done).count();
        let wide = win_w >= 800.0;
        let body_h = ((screen.height() - 255.0) * 0.68).clamp(190.0, 420.0);
        let narrow_list_h = ((screen.height() - 320.0) * 0.58).clamp(110.0, 300.0);
        let narrow_preview_h = ((screen.height() - 390.0) * 0.32).clamp(70.0, 180.0);
        let body_px = (self.settings.font_px() * 0.86).clamp(12.0, 16.5);
        let preview_px = (self.settings.font_px() * 0.84).clamp(11.0, 15.5);
        let mut action: Option<ReviewAction> = None;

        egui::Window::new("收工整理")
            .order(Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(win_w)
            .show(ctx, |ui| {
                ui.set_width(win_w - 28.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("收工整理  ·  {pretty_date}")).size(9.0).color(t.date_text));
                        ui.add_space(2.0);
                        ui.label(RichText::new("把今天收个尾").font(kai(23.0)).color(t.on_bg));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} 条待办  ·  {} 完成  ·  {} 未完成", tasks.len(), done, open))
                                .size(9.0)
                                .color(t.date_text),
                        );
                    });
                });
                ui.add_space(3.0);
                ui.label(
                    RichText::new("日报只取今日待办：勾选过的写进「今日完成」，没勾的写进「待跟进 / 明日计划」。")
                        .size(9.5)
                        .color(t.on_surface_variant),
                );
                ui.add_space(7.0);

                if tasks.is_empty() {
                    ui.add_space(18.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("今日待办还是空的").font(kai(17.0)).color(t.on_surface_variant));
                        ui.add_space(5.0);
                        ui.label(RichText::new("先回工作台从收件箱转几条待办过来，再回来收工。").size(10.0).color(t.date_text));
                    });
                    ui.add_space(18.0);
                } else if wide {
                    let inner_w = win_w - 28.0;
                    let gap = 18.0;
                    let left_w = ((inner_w - gap) * 0.53).max(220.0);
                    let right_w = (inner_w - gap - left_w).max(200.0);
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(Vec2::new(left_w, body_h), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_width(left_w);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("逐条确认").size(10.5).color(t.on_surface_variant));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new("点方框改完成状态").size(9.0).color(t.date_text));
                                });
                            });
                            ui.add_space(4.0);
                            ScrollArea::vertical()
                                .id_salt("review_tasks")
                                .max_height((body_h - 24.0).max(90.0))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (index, item) in tasks.iter().enumerate() {
                                        if render_review_row(ui, index, item, t, body_px) && action.is_none() {
                                            action = Some(ReviewAction::ToggleDone(index));
                                        }
                                        ui.add_space(5.0);
                                    }
                                });
                        });
                        ui.add_space(gap);
                        ui.allocate_ui_with_layout(Vec2::new(right_w, body_h), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_width(right_w);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("日报预览").size(10.5).color(t.on_surface_variant));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new("纯文本 · 复制即可发送").size(9.0).color(t.date_text));
                                });
                            });
                            ui.add_space(4.0);
                            render_review_preview(ui, &report, t, preview_px, (body_h - 52.0).max(70.0));
                        });
                    });
                } else {
                    ScrollArea::vertical()
                        .id_salt("review_tasks")
                        .max_height(narrow_list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (index, item) in tasks.iter().enumerate() {
                                if render_review_row(ui, index, item, t, body_px) && action.is_none() {
                                    action = Some(ReviewAction::ToggleDone(index));
                                }
                                ui.add_space(5.0);
                            }
                        });
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("日报预览 · 纯文本").size(10.5).color(t.on_surface_variant));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new("复制即可发送").size(9.0).color(t.date_text));
                        });
                    });
                    ui.add_space(4.0);
                    render_review_preview(ui, &report, t, preview_px, narrow_preview_h);
                }
                ui.add_space(9.0);
                ui.separator();
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if report.is_some() {
                        if primary_button(ui, "复制日报", t) && action.is_none() {
                            action = Some(ReviewAction::CopyPlain);
                        }
                        if ghost_button(ui, "保存为便签", t, false) && action.is_none() {
                            action = Some(ReviewAction::Generate);
                        }
                    } else if tasks.is_empty() {
                        ui.label(RichText::new("先记几条今日待办，再回来收工。").size(10.0).color(t.date_text));
                    } else {
                        ui.label(RichText::new("勾选做完的，日报会自动成稿。").size(10.0).color(t.date_text));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, "关闭", t, false) && action.is_none() {
                            action = Some(ReviewAction::Close);
                        }
                    });
                });
            });

        match action {
            Some(ReviewAction::ToggleDone(index)) => {
                let _ = self.toggle_task(index);
            }
            Some(ReviewAction::CopyPlain) => self.copy_today_plain(ctx),
            Some(ReviewAction::Generate) => match self.generate_today_report() {
                Ok(path) => self.notify(format!("已保存为便签：{}", cut(&path, 40))),
                Err(e) => self.notify(format!("保存失败：{}", cut(&e, 46))),
            },
            Some(ReviewAction::Close) => self.review_open = false,
            None => {}
        }
    }
}

/// `#t` / `#todo` route into 今日待办, `#n` / `#note` into 思路整理.
fn split_capture_prefix(raw: &str) -> Option<(Column, String)> {
    let trimmed = raw.trim_start();
    let lower = trimmed.to_lowercase();
    for (tag, column) in [("#todo", Column::Tasks), ("#note", Column::Thoughts), ("#t", Column::Tasks), ("#n", Column::Thoughts)] {
        let head = format!("{tag} ");
        if let Some(rest) = lower.strip_prefix(&head) {
            let body = trimmed.get(tag.len()..).unwrap_or("").trim().to_string();
            let _ = rest;
            return Some((column, body));
        }
        if lower == *tag {
            return Some((column, String::new()));
        }
    }
    None
}

fn column_label(column: Column) -> &'static str {
    match column {
        Column::Inbox => "收件箱",
        Column::Tasks => "今日待办",
        Column::Thoughts => "思路整理",
    }
}

/// Sidebar card that acts as the home button for the workbench.
pub(super) fn today_nav_button(ui: &mut Ui, width: f32, active: bool, count: usize, t: &Theme) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::hover());
    let resp = ui
        .interact(rect, Id::new("today_nav"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("工作台：收件箱 → 今日待办 / 思路整理，下午收工成日报");
    let p = ui.painter();
    let fill = if active {
        rgba(t.primary, if t.is_dark { 48 } else { 32 })
    } else if resp.hovered() {
        rgba(t.on_bg, if t.is_dark { 14 } else { 8 })
    } else {
        rgba(t.on_surface, if t.is_dark { 8 } else { 4 })
    };
    p.rect_filled(rect, CornerRadius::same(9), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(
            if active { 1.2_f32 } else { 1.0_f32 },
            if active { rgba(t.accent, 150) } else { rgba(t.outline, 110) },
        ),
        StrokeKind::Inside,
    );
    let cal = Rect::from_min_size(pos2(rect.left() + 14.0, rect.top() + 13.0), Vec2::splat(19.0));
    let ink = if active { t.accent } else { t.on_surface_variant };
    p.rect_stroke(cal, CornerRadius::same(4), Stroke::new(1.2_f32, ink), StrokeKind::Inside);
    p.line_segment([pos2(cal.left(), cal.top() + 6.0), pos2(cal.right(), cal.top() + 6.0)], Stroke::new(1.0_f32, ink));
    p.line_segment([pos2(cal.left() + 5.0, cal.top() - 2.0), pos2(cal.left() + 5.0, cal.top() + 2.0)], Stroke::new(1.3_f32, ink));
    p.line_segment([pos2(cal.right() - 5.0, cal.top() - 2.0), pos2(cal.right() - 5.0, cal.top() + 2.0)], Stroke::new(1.3_f32, ink));
    p.circle_filled(pos2(cal.center().x, cal.top() + 11.0), 2.2, if active { t.accent } else { t.primary });
    p.text(
        pos2(rect.left() + 43.0, rect.center().y - 5.0),
        Align2::LEFT_CENTER,
        "工作台",
        FontId::proportional(12.5),
        if active { t.on_bg } else { t.on_surface_variant },
    );
    p.text(
        pos2(rect.left() + 43.0, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        if active { "收件箱 · 待办 · 思路" } else { "随手记 · 下午收工" },
        FontId::proportional(8.8),
        t.date_text,
    );
    p.text(
        pos2(rect.right() - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        if count > 0 { format!("{count} 条") } else { "开始".into() },
        FontId::proportional(9.0),
        if active { t.accent } else { t.date_text },
    );
    resp.clicked()
}

fn render_capture_card(ui: &mut Ui, t: &Theme, capture: &mut String, focus: bool, font_px: f32) -> bool {
    let mut submitted = false;
    Frame::new()
        .fill(rgba(t.surface, if t.is_dark { 178 } else { 200 }))
        .stroke(Stroke::new(1.0_f32, rgba(t.outline, 135)))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(15, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if focus {
                    ui.memory_mut(|m| m.request_focus(Id::new("today_capture")));
                }
                let input_w = (ui.available_width() - 82.0).max(120.0);
                let resp = ui.add(
                    TextEdit::singleline(capture)
                        .id_source("today_capture")
                        .hint_text("#t 待办 · #n 思路 · 不加前缀进收件箱")
                        .font(FontId::proportional(font_px))
                        .text_color(t.on_bg)
                        .frame(true)
                        .margin(Margin::symmetric(10, 7))
                        .desired_width(input_w)
                        .background_color(rgba(t.bg, if t.is_dark { 170 } else { 215 })),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submitted = true;
                }
                ui.add_space(2.0);
                if primary_button(ui, "记下", t) {
                    submitted = true;
                }
            });
        });
    submitted
}

/// One column panel. Returns the first action the user triggered (egui does
/// not support widgets that outlive the frame, so only one action per frame).
#[allow(clippy::too_many_arguments)]
fn render_column(
    ui: &mut Ui,
    column: Column,
    items: &[WorkItem],
    t: &Theme,
    font_px: f32,
    height: f32,
    width: f32,
    editing: Option<(Column, usize)>,
    edit_buf: &mut String,
    edit_focus: bool,
    hide_done: bool,
    hovered: &mut Option<usize>,
) -> Option<TodayAction> {
    let mut found: Option<TodayAction> = None;
    let accent = match column {
        Column::Inbox => t.on_surface_variant,
        Column::Tasks => t.primary,
        Column::Thoughts => t.accent,
    };
    let open_count = match column {
        Column::Tasks => items.iter().filter(|i| !i.done).count(),
        _ => items.len(),
    };
    Frame::new()
        .fill(rgba(t.surface, if t.is_dark { 72 } else { 96 }))
        .stroke(Stroke::new(1.0_f32, rgba(t.outline, 110)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 11))
        .show(ui, |ui| {
            ui.set_width(width.max(150.0) - 24.0);
            // Colored top rule, like a hand-drawn notebook divider.
            let bar = Rect::from_min_size(ui.cursor().left_top(), Vec2::new(width.max(150.0) - 24.0, 3.0));
            ui.painter().rect_filled(bar, CornerRadius::same(2), rgba(accent, 150));
            ui.add_space(7.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(column_label(column)).font(kai(15.0)).color(t.on_bg));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(open_count.to_string()).size(10.0).color(t.date_text));
                    if column == Column::Tasks && items.iter().any(|i| i.done) {
                        let label = if hide_done { "显示已完成" } else { "隐藏已完成" };
                        if mini_text_button(ui, label, Id::new("hide_done_tasks"), t, false) {
                            found = Some(TodayAction::ToggleHideDone);
                        }
                    }
                });
            });
            ui.painter().line_segment(
                [ui.cursor().left_top(), ui.cursor().left_top() + Vec2::new(ui.available_width(), 0.0)],
                Stroke::new(1.0_f32, rgba(t.outline, 80)),
            );
            ui.add_space(6.0);
            let list_h = (height - 48.0).max(90.0);
            let panel_w = width.max(150.0) - 24.0;
            ScrollArea::vertical()
                .id_salt(("workbench_column", column.index()))
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // A ScrollArea with auto_shrink off keeps its original width,
                    // so each card must clamp itself to the panel explicitly.
                    ui.set_width(panel_w - 6.0);
                    let mut visible = 0usize;
                    for (index, item) in items.iter().enumerate() {
                        if column == Column::Tasks && hide_done && item.done {
                            continue;
                        }
                        visible += 1;
                        let is_editing = editing == Some((column, index));
                        if let Some(next) = render_item_card(
                            ui, column, index, item, is_editing, edit_buf, edit_focus && is_editing, t, font_px, hovered, panel_w,
                        ) {
                            if found.is_none() {
                                found = Some(next);
                            }
                        }
                        ui.add_space(6.0);
                    }
                    if visible == 0 {
                        ui.add_space(18.0);
                        ui.vertical_centered(|ui| {
                            let empty = match column {
                                Column::Inbox => "收件箱是空的",
                                Column::Tasks => "今天还没有待办",
                                Column::Thoughts => "还没有记下思路",
                            };
                            ui.label(RichText::new(empty).font(kai(14.0)).color(t.on_surface_variant));
                        });
                    }
                });
        });
    found
}

#[allow(clippy::too_many_arguments)]
fn render_item_card(
    ui: &mut Ui,
    column: Column,
    index: usize,
    item: &WorkItem,
    editing: bool,
    edit_buf: &mut String,
    focus: bool,
    t: &Theme,
    font_px: f32,
    hovered: &mut Option<usize>,
    panel_w: f32,
) -> Option<TodayAction> {
    let mut found: Option<TodayAction> = None;
    let dom = column == Column::Inbox;
    let inner_w = (panel_w - 26.0).max(100.0);
    let card = Frame::new()
        .fill(rgba(t.on_bg, if t.is_dark { 8 } else { 4 }))
        .stroke(Stroke::new(1.0_f32, rgba(t.outline, 60)))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            if editing {
                if focus {
                    ui.memory_mut(|m| m.request_focus(Id::new(("workbench_edit", column.index(), index))));
                }
                let resp = ui.add(
                    TextEdit::singleline(edit_buf)
                        .id_source(("workbench_edit", column.index(), index))
                        .font(FontId::proportional(font_px))
                        .text_color(t.on_bg)
                        .frame(true)
                        .margin(Margin::symmetric(7, 4))
                        .desired_width(inner_w)
                        .background_color(rgba(t.bg, 210)),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    found = Some(TodayAction::SaveEdit(column, index));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if mini_text_button(ui, "保存", Id::new(("workbench_save", column.index(), index)), t, true) {
                        found = Some(TodayAction::SaveEdit(column, index));
                    }
                    if mini_text_button(ui, "取消", Id::new(("workbench_cancel", column.index(), index)), t, false) {
                        found = Some(TodayAction::CancelEdit);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if mini_text_button(ui, "删除", Id::new(("workbench_delete", column.index(), index)), t, true) {
                            found = Some(TodayAction::Delete(column, index));
                        }
                    });
                });
                return;
            }

            let checked_rect = ui.allocate_ui_with_layout(
                Vec2::new(inner_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                ui.set_width(inner_w);
                if column != Column::Thoughts {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(17.0, 17.0), Sense::click());
                    let resp = resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if column == Column::Tasks {
                            if item.done { "取消完成" } else { "标记完成" }
                        } else {
                            "删除这条"
                        });
                    if resp.hovered() {
                        hovered.replace(index);
                    }
                    let p = ui.painter();
                    p.circle_stroke(
                        rect.center(),
                        7.5,
                        Stroke::new(1.4_f32, if item.done { t.secondary } else { rgba(t.on_surface_variant, 170) }),
                    );
                    if item.done {
                        p.circle_filled(rect.center(), 5.2, t.secondary);
                        let c = rect.center();
                        p.line_segment([c + Vec2::new(-2.6, 0.0), c + Vec2::new(-0.6, 2.0)], Stroke::new(1.4_f32, t.bg));
                        p.line_segment([c + Vec2::new(-0.6, 2.0), c + Vec2::new(2.8, -2.0)], Stroke::new(1.4_f32, t.bg));
                    }
                    if resp.clicked() {
                        found = Some(if column == Column::Tasks { TodayAction::ToggleDone(index) } else { TodayAction::Delete(column, index) });
                    }
                    ui.add_space(6.0);
                }
                let color = if item.done { rgba(t.on_surface_variant, 170) } else { t.on_bg };
                let mut text = RichText::new(&item.text).size(font_px).color(color);
                if item.done {
                    text = text.strikethrough();
                }
                let resp = ui
                    .add(egui::Label::new(text).wrap().sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::Text)
                    .on_hover_text("点击修改这行文字");
                if resp.hovered() {
                    hovered.replace(index);
                }
                if resp.clicked() {
                    found = Some(TodayAction::BeginEdit(column, index));
                }
                if !item.time.is_empty() {
                    ui.add_space(2.0);
                    ui.label(RichText::new(&item.time).size(9.0).color(t.date_text));
                }
            });

            // Move buttons only show for the inbox and only while hovering: the
            // calm default is a plain list, not a wall of buttons.
            if dom && *hovered == Some(index) && found.is_none() {
                ui.add_space(5.0);
                ui.horizontal(|ui| {
                    if mini_text_button(ui, "设为今日待办", Id::new(("to_tasks", index)), t, true) {
                        found = Some(TodayAction::Move(Column::Inbox, index, Column::Tasks));
                    }
                    if mini_text_button(ui, "存入思路整理", Id::new(("to_thoughts", index)), t, false) {
                        found = Some(TodayAction::Move(Column::Inbox, index, Column::Thoughts));
                    }
                });
            }
            if column == Column::Tasks && item.done && *hovered == Some(index) && found.is_none() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if mini_text_button(ui, "退回收件箱", Id::new(("back_to_inbox", index)), t, false) {
                        found = Some(TodayAction::Move(Column::Tasks, index, Column::Inbox));
                    }
                });
            }
            let _ = checked_rect;
        });
    card.response.on_hover_text("");
    found
}

fn render_review_preview(ui: &mut Ui, report: &Option<daily::DailyReport>, t: &Theme, text_px: f32, scroll_h: f32) {
    Frame::new()
        .fill(t.bg)
        .stroke(Stroke::new(1.0_f32, rgba(t.outline, 150)))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(15, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .id_salt("review_preview")
                .max_height(scroll_h.max(60.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some(report) = report {
                        ui.add(
                            egui::Label::new(RichText::new(&report.plain).font(FontId::proportional(text_px)).color(t.on_bg)).wrap(),
                        );
                    } else {
                        ui.add(
                            egui::Label::new(
                                RichText::new("还没有可写进日报的待办。\n在今日待办里记几条，完成或留到明天都会自动成稿。")
                                    .font(FontId::proportional(text_px))
                                    .color(t.date_text),
                            )
                            .wrap(),
                        );
                    }
                });
        });
}

fn mini_text_button(ui: &mut Ui, label: &str, id: Id, t: &Theme, accent: bool) -> bool {
    let color = if accent { t.accent } else { t.on_surface_variant };
    let galley = ui.painter().layout_no_wrap(label.to_string(), FontId::proportional(10.0), color);
    let size = Vec2::new((galley.size().x + 18.0).max(38.0), 23.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(6), rgba(t.primary, 32));
    }
    p.galley(
        pos2(rect.center().x - galley.size().x * 0.5, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    resp.clicked()
}

fn render_review_row(ui: &mut Ui, _index: usize, item: &WorkItem, t: &Theme, font_px: f32) -> bool {
    let mut toggled = false;
    Frame::new()
        .fill(rgba(t.on_bg, if t.is_dark { 9 } else { 4 }))
        .stroke(Stroke::new(1.0_f32, rgba(t.outline, 75)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if item.done {
                    "取消完成"
                } else {
                    "标记完成"
                });
                let p = ui.painter();
                p.circle_stroke(
                    rect.center(),
                    7.5,
                    Stroke::new(1.4_f32, if item.done { t.secondary } else { rgba(t.on_surface_variant, 170) }),
                );
                if item.done {
                    p.circle_filled(rect.center(), 5.2, t.secondary);
                    let c = rect.center();
                    p.line_segment([c + Vec2::new(-2.6, 0.0), c + Vec2::new(-0.6, 2.0)], Stroke::new(1.4_f32, t.bg));
                    p.line_segment([c + Vec2::new(-0.6, 2.0), c + Vec2::new(2.8, -2.0)], Stroke::new(1.4_f32, t.bg));
                }
                if resp.clicked() {
                    toggled = true;
                }
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let color = if item.done { rgba(t.on_surface_variant, 170) } else { t.on_bg };
                    let mut text = RichText::new(&item.text).size(font_px).color(color);
                    if item.done {
                        text = text.strikethrough();
                    }
                    ui.add(egui::Label::new(text).wrap());
                    if !item.time.is_empty() {
                        ui.add_space(2.0);
                        ui.label(RichText::new(&item.time).size(9.0).color(t.date_text));
                    }
                });
            });
        });
    toggled
}
