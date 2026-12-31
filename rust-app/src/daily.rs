//! Daily workbench logic: timestamped work entries stored as plain Markdown,
//! plus deterministic report drafts and chat-friendly plain text.
//!
//! No egui or filesystem dependencies live here; the UI and storage layers call
//! these helpers so status changes and report generation stay easy to test.

/// How an entry contributes to the end-of-day report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryStatus {
    /// Kept in the daily timeline only; not included in the report.
    #[allow(dead_code)]
    Note,
    /// Included under "今日完成".
    Done,
    /// Included under "待跟进 / 明日计划".
    FollowUp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyEntry {
    /// `HH:MM` for entries captured through the workbench; older/hand-written
    /// lines without a clock prefix are still accepted.
    pub time: String,
    pub text: String,
    pub status: EntryStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyReport {
    /// Markdown document saved as a normal note under `工作日报/`.
    pub markdown: String,
    /// Chat-friendly version copied to the clipboard with one click.
    pub plain: String,
}

/// Source line removed from a daily log, kept in memory so an accidental
/// deletion can be put back exactly as it was (including its status marker).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletedEntry {
    pub line_index: usize,
    pub line: String,
}

// The free-form `DailyEntry` layer below backs the old timeline tests; the
// workbench now renders `WorkItem` columns through `parse_items`.
#[allow(dead_code)]
fn marker(status: EntryStatus) -> &'static str {
    match status {
        EntryStatus::Note => "- ",
        EntryStatus::Done => "- [x] ",
        EntryStatus::FollowUp => "- [ ] ",
    }
}

#[allow(dead_code)]
fn single_line(input: &str) -> String {
    input
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

fn split_time(rest: &str) -> (String, String) {
    let bytes = rest.as_bytes();
    let clock = bytes.len() >= 5
        && bytes[0].is_ascii_digit()
        && bytes[1].is_ascii_digit()
        && bytes[2] == b':'
        && bytes[3].is_ascii_digit()
        && bytes[4].is_ascii_digit()
        && (bytes.len() == 5 || bytes[5] == b' ');
    if clock {
        let text = rest.get(6..).unwrap_or("").trim().to_string();
        (rest[..5].to_string(), text)
    } else {
        (String::new(), rest.trim().to_string())
    }
}

#[allow(dead_code)]
fn parse_line(line: &str) -> Option<DailyEntry> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let (status, rest) = if let Some(rest) = line.strip_prefix("- [x] ") {
        (EntryStatus::Done, rest)
    } else if let Some(rest) = line.strip_prefix("- [X] ") {
        (EntryStatus::Done, rest)
    } else if let Some(rest) = line.strip_prefix("- [ ] ") {
        (EntryStatus::FollowUp, rest)
    } else if let Some(rest) = line.strip_prefix("- ") {
        (EntryStatus::Note, rest)
    } else {
        return None;
    };
    let (time, text) = split_time(rest);
    if text.is_empty() {
        return None;
    }
    Some(DailyEntry { time, text, status })
}

/// Entry index -> zero-based source line index. Continuation lines and headers
/// are preserved untouched whenever a single entry is rewritten.
#[allow(dead_code)]
fn entry_lines(log: &str) -> Vec<(usize, DailyEntry)> {
    log.split('\n')
        .enumerate()
        .filter_map(|(line_idx, line)| parse_line(line).map(|entry| (line_idx, entry)))
        .collect()
}

/// All work entries in display order, ignoring headings and blank lines.
#[allow(dead_code)]
pub fn parse_entries(log: &str) -> Vec<DailyEntry> {
    entry_lines(log).into_iter().map(|(_, entry)| entry).collect()
}

#[allow(dead_code)]
pub fn new_log(date_key: &str) -> String {
    format!("# {date_key} 工作日志\n\n")
}

/// Append one captured thought/result at the end of the daily log, creating
/// the dated header when the file is new. Existing text is never rewritten.
#[allow(dead_code)]
pub fn append_entry(log: &str, date_key: &str, time: &str, text: &str) -> String {
    let text = single_line(text);
    if text.is_empty() {
        return log.to_string();
    }
    let mut out = if log.trim().is_empty() {
        new_log(date_key)
    } else {
        log.to_string()
    };
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("- ");
    out.push_str(time.trim());
    out.push(' ');
    out.push_str(&text);
    out.push('\n');
    out
}

#[allow(dead_code)]
fn rewrite_entry<F>(log: &str, index: usize, edit: F) -> Option<String>
where
    F: FnOnce(&mut DailyEntry) -> bool,
{
    let (line_idx, mut entry) = entry_lines(log).into_iter().nth(index)?;
    if !edit(&mut entry) {
        return None;
    }
    let mut line = String::from(marker(entry.status));
    if !entry.time.is_empty() {
        line.push_str(&entry.time);
        line.push(' ');
    }
    line.push_str(&entry.text);
    let mut lines: Vec<String> = log.split('\n').map(str::to_string).collect();
    *lines.get_mut(line_idx)? = line;
    Some(lines.join("\n"))
}

/// Change only the status marker of an existing entry, preserving its clock
/// and wording. Returns `None` for an out-of-range index.
#[allow(dead_code)]
pub fn set_entry_status(log: &str, index: usize, status: EntryStatus) -> Option<String> {
    rewrite_entry(log, index, |entry| {
        entry.status = status;
        true
    })
}

/// Rewrite an entry's wording; empty drafts are rejected. The clock and status
/// remain unchanged.
#[allow(dead_code)]
pub fn set_entry_text(log: &str, index: usize, text: &str) -> Option<String> {
    let text = single_line(text);
    if text.is_empty() {
        return None;
    }
    rewrite_entry(log, index, |entry| {
        entry.text = text;
        true
    })
}

/// Remove one work entry and return the new log together with the exact line
/// needed to undo it. Headers, blank lines and unrelated entries are preserved.
#[allow(dead_code)]
pub fn delete_entry(log: &str, index: usize) -> Option<(String, DeletedEntry)> {
    let (line_idx, _) = entry_lines(log).into_iter().nth(index)?;
    let mut lines: Vec<String> = log.split('\n').map(str::to_string).collect();
    let removed = lines.get(line_idx)?.clone();
    lines.remove(line_idx);
    Some((lines.join("\n"), DeletedEntry { line_index: line_idx, line: removed }))
}

/// Put a previously removed line back at its original position, as long as
/// the log still has enough lines for that position.
pub fn restore_deleted_entry(log: &str, deleted: &DeletedEntry) -> Option<String> {
    let mut lines: Vec<String> = log.split('\n').map(str::to_string).collect();
    if deleted.line_index > lines.len() {
        return None;
    }
    lines.insert(deleted.line_index, deleted.line.clone());
    Some(lines.join("\n"))
}

// ---------- 三栏工作台：收件箱 / 今日待办 / 思路整理 ----------

/// A single line of a workbench column. Unlike a daily entry it can be a plain
/// checkbox as well, because 今日待办 is a normal Markdown task list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkItem {
    pub time: String,
    pub text: String,
    /// `- [ ]` = open, `- [x]` = done, a bare `- ` line = note (only used by
    /// older daily logs; purely captured thoughts never lose their checkbox).
    pub done: bool,
    pub checkbox: bool,
}

fn parse_work_line(line: &str) -> Option<WorkItem> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let (checkbox, done, rest) = if let Some(rest) = line.strip_prefix("- [x] ") {
        (true, true, rest)
    } else if let Some(rest) = line.strip_prefix("- [X] ") {
        (true, true, rest)
    } else if let Some(rest) = line.strip_prefix("- [ ] ") {
        (true, false, rest)
    } else if let Some(rest) = line.strip_prefix("- ") {
        (false, false, rest)
    } else {
        return None;
    };
    let (time, text) = split_time(rest);
    if text.is_empty() {
        return None;
    }
    Some(WorkItem { time, text, done, checkbox })
}

fn work_items(log: &str) -> Vec<(usize, WorkItem)> {
    log.split('\n')
        .enumerate()
        .filter_map(|(line_idx, line)| parse_work_line(line).map(|item| (line_idx, item)))
        .collect()
}

/// Public view of `work_items` for the UI: (source line index, item).
pub fn work_items_public(log: &str) -> Vec<(usize, WorkItem)> {
    work_items(log)
}

/// All lines of a column in display order.
pub fn parse_items(log: &str) -> Vec<WorkItem> {
    work_items(log).into_iter().map(|(_, item)| item).collect()
}

fn item_line(item: &WorkItem) -> String {
    let mut line = if item.checkbox {
        if item.done { "- [x] " } else { "- [ ] " }.to_string()
    } else {
        "- ".to_string()
    };
    if !item.time.is_empty() {
        line.push_str(&item.time);
        line.push(' ');
    }
    line.push_str(&item.text);
    line
}

/// Header used by every workbench column file; keeps the raw file readable.
pub fn column_title(kind: &str) -> String {
    format!("# {kind}\n\n")
}

/// Append one captured line to a column file, creating its header on demand.
pub fn append_item(log: &str, kind: &str, time: &str, text: &str, checkbox: bool) -> String {
    let text = single_line(text);
    if text.is_empty() {
        return log.to_string();
    }
    let mut out = if log.trim().is_empty() {
        column_title(kind)
    } else {
        log.to_string()
    };
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&item_line(&WorkItem {
        time: time.trim().to_string(),
        text,
        done: false,
        checkbox,
    }));
    out.push('\n');
    out
}

/// Toggle or rewrite one item, leaving every other line untouched.
pub fn set_item_done(log: &str, index: usize, done: bool) -> Option<String> {
    let (line_idx, mut item) = work_items(log).into_iter().nth(index)?;
    item.done = done;
    item.checkbox = true;
    let mut lines: Vec<String> = log.split('\n').map(str::to_string).collect();
    *lines.get_mut(line_idx)? = item_line(&item);
    Some(lines.join("\n"))
}

pub fn set_item_text(log: &str, index: usize, text: &str) -> Option<String> {
    let text = single_line(text);
    if text.is_empty() {
        return None;
    }
    let (line_idx, mut item) = work_items(log).into_iter().nth(index)?;
    item.text = text;
    let mut lines: Vec<String> = log.split('\n').map(str::to_string).collect();
    *lines.get_mut(line_idx)? = item_line(&item);
    Some(lines.join("\n"))
}

/// Remove one item and return the exact line for undo.
pub fn take_item(log: &str, index: usize) -> Option<(String, DeletedEntry, WorkItem)> {
    let (line_idx, item) = work_items(log).into_iter().nth(index)?;
    let mut lines: Vec<String> = log.split('\n').map(str::to_string).collect();
    let removed = lines.get(line_idx)?.clone();
    lines.remove(line_idx);
    Some((lines.join("\n"), DeletedEntry { line_index: line_idx, line: removed }, item))
}

/// Report for the 今日待办 column: only checked items count as "完成", open
/// items become "待跟进 / 明日计划". The inbox and 思路整理 deliberately stay
/// out of the report so the daily output remains task-driven.
pub fn build_task_report(date_key: &str, tasks: &[WorkItem]) -> Option<DailyReport> {
    let done: Vec<&str> = tasks.iter().filter(|i| i.done && !i.text.trim().is_empty()).map(|i| i.text.trim()).collect();
    let follow: Vec<&str> = tasks.iter().filter(|i| !i.done && !i.text.trim().is_empty()).map(|i| i.text.trim()).collect();
    if done.is_empty() && follow.is_empty() {
        return None;
    }
    let mut markdown = format!("# {} 工作日报\n", date_key);
    let mut plain = format!("{} 工作日报\n", date_key);
    if !done.is_empty() {
        markdown.push_str("\n## 今日完成\n\n");
        for item in &done {
            markdown.push_str("- ");
            markdown.push_str(item);
            markdown.push('\n');
        }
        plain.push_str("\n【今日完成】\n");
        for (i, item) in done.iter().enumerate() {
            plain.push_str(&format!("{}. {}\n", i + 1, item));
        }
    }
    if !follow.is_empty() {
        markdown.push_str("\n## 待跟进 / 明日计划\n\n");
        for item in &follow {
            markdown.push_str("- ");
            markdown.push_str(item);
            markdown.push('\n');
        }
        plain.push_str("\n【待跟进 / 明日计划】\n");
        for (i, item) in follow.iter().enumerate() {
            plain.push_str(&format!("{}. {}\n", i + 1, item));
        }
    }
    Some(DailyReport { markdown, plain })
}

pub fn report_title(date_key: &str) -> String {
    format!("{date_key} 工作日报")
}

/// Build both report forms from classified entries. Entries still marked as
/// notes are intentionally excluded. Returns `None` when nothing is reportable.
#[allow(dead_code)]
pub fn build_report(date_key: &str, entries: &[DailyEntry]) -> Option<DailyReport> {
    let collect = |status: EntryStatus| -> Vec<&str> {
        entries
            .iter()
            .filter(|entry| entry.status == status && !entry.text.trim().is_empty())
            .map(|entry| entry.text.trim())
            .collect()
    };
    let done = collect(EntryStatus::Done);
    let follow = collect(EntryStatus::FollowUp);
    if done.is_empty() && follow.is_empty() {
        return None;
    }

    let mut markdown = format!("# {} 工作日报\n", date_key);
    let mut plain = format!("{} 工作日报\n", date_key);
    if !done.is_empty() {
        markdown.push_str("\n## 今日完成\n\n");
        for item in &done {
            markdown.push_str("- ");
            markdown.push_str(item);
            markdown.push('\n');
        }
        plain.push_str("\n【今日完成】\n");
        for (i, item) in done.iter().enumerate() {
            plain.push_str(&format!("{}. {}\n", i + 1, item));
        }
    }
    if !follow.is_empty() {
        markdown.push_str("\n## 待跟进 / 明日计划\n\n");
        for item in &follow {
            markdown.push_str("- ");
            markdown.push_str(item);
            markdown.push('\n');
        }
        plain.push_str("\n【待跟进 / 明日计划】\n");
        for (i, item) in follow.iter().enumerate() {
            plain.push_str(&format!("{}. {}\n", i + 1, item));
        }
    }
    Some(DailyReport { markdown, plain })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# 2026-12-28 工作日志\n\n\
- [x] 09:08 完成供应商报价核对\n\
- [ ] 10:25 领导安排：明天下午前整理渠道名单\n\
- 14:10 参加需求评审，确认周五提测\n";

    #[test]
    fn parses_timestamped_statuses_and_ignores_non_entries() {
        let entries = parse_entries(LOG);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].status, EntryStatus::Done);
        assert_eq!(entries[0].time, "09:08");
        assert_eq!(entries[0].text, "完成供应商报价核对");
        assert_eq!(entries[1].status, EntryStatus::FollowUp);
        assert_eq!(entries[2].status, EntryStatus::Note);
        assert!(parse_entries("# 只有标题\n\n普通段落").is_empty());
    }

    #[test]
    fn append_creates_header_and_keeps_existing_entries() {
        let first = append_entry("", "2026-12-28", "09:08", "完成报价核对");
        assert!(first.starts_with("# 2026-12-28 工作日志\n\n"));
        let second = append_entry(&first, "2026-12-28", "10:25", "领导安排：整理名单");
        assert_eq!(parse_entries(&second).len(), 2);
        assert!(second.contains("- 09:08 完成报价核对\n"));
        assert!(second.contains("- 10:25 领导安排：整理名单\n"));
        assert_eq!(append_entry(&second, "2026-12-28", "11:00", "   "), second, "blank text is ignored");
        assert!(append_entry("", "2026-12-28", "11:00", "第一行\n第二行").contains("- 11:00 第一行 第二行\n"));
    }

    #[test]
    fn status_and_text_updates_are_surgical() {
        let done = set_entry_status(LOG, 2, EntryStatus::Done).unwrap();
        assert!(done.contains("- [x] 14:10 参加需求评审，确认周五提测\n"));
        assert!(done.contains("- [ ] 10:25 领导安排：明天下午前整理渠道名单\n"), "other lines stay untouched");
        assert_eq!(set_entry_status(LOG, 0, EntryStatus::Note).unwrap().split('\n').nth(2), Some("- 09:08 完成供应商报价核对"));

        let rewritten = set_entry_text(LOG, 1, "领导安排：周五前整理渠道名单").unwrap();
        assert!(rewritten.contains("- [ ] 10:25 领导安排：周五前整理渠道名单\n"));
        assert!(set_entry_text(LOG, 1, "   ").is_none(), "empty wording is rejected");
        assert!(set_entry_status(LOG, 9, EntryStatus::Done).is_none());
    }

    #[test]
    fn report_keeps_only_done_and_follow_up_in_stable_order() {
        let report = build_report("2026-12-28", &parse_entries(LOG)).unwrap();
        assert_eq!(report_title("2026-12-28"), "2026-12-28 工作日报");
        assert!(report.markdown.starts_with("# 2026-12-28 工作日报\n"));
        assert!(report.markdown.contains("## 今日完成\n\n- 完成供应商报价核对\n"));
        assert!(report.markdown.contains("## 待跟进 / 明日计划\n\n- 领导安排：明天下午前整理渠道名单\n"));
        assert!(!report.markdown.contains("参加需求评审"), "note-only entries stay out of the report");
        assert!(report.plain.starts_with("2026-12-28 工作日报\n"));
        assert!(report.plain.contains("【今日完成】\n1. 完成供应商报价核对\n"));
        assert!(report.plain.contains("【待跟进 / 明日计划】\n1. 领导安排：明天下午前整理渠道名单\n"));
    }

    #[test]
    fn report_requires_at_least_one_classified_entry() {
        let notes_only = "# 2026-12-28 工作日志\n\n- 09:00 只是随手记一下\n";
        assert!(build_report("2026-12-28", &parse_entries(notes_only)).is_none());

        let done_only = "- [x] 09:00 完成一件事\n";
        let report = build_report("2026-12-28", &parse_entries(done_only)).unwrap();
        assert!(report.markdown.contains("## 今日完成"));
        assert!(!report.markdown.contains("## 待跟进"), "empty sections are omitted");
        assert!(!report.plain.contains("【待跟进"));
    }

    #[test]
    fn hand_written_entries_without_a_clock_still_parse() {
        let entries = parse_entries("- 手动记的一条\n- [ ] 跟进一下\n");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].time, "");
        assert_eq!(entries[0].text, "手动记的一条");
        assert_eq!(entries[1].status, EntryStatus::FollowUp);
    }

    #[test]
    fn deleting_and_restoring_an_entry_is_exact() {
        let (without_middle, removed) = delete_entry(LOG, 1).unwrap();
        assert_eq!(removed.line_index, 3);
        assert_eq!(removed.line, "- [ ] 10:25 领导安排：明天下午前整理渠道名单");
        assert_eq!(parse_entries(&without_middle).len(), 2);
        assert!(!without_middle.contains("10:25"));
        assert_eq!(restore_deleted_entry(&without_middle, &removed).unwrap(), LOG);

        // Appending after a deletion does not prevent restoring the exact old line.
        let appended = append_entry(&without_middle, "2026-12-28", "16:00", "后来补的一条");
        let restored = restore_deleted_entry(&appended, &removed).unwrap();
        let texts: Vec<_> = parse_entries(&restored).into_iter().map(|e| e.text).collect();
        assert_eq!(texts, vec!["完成供应商报价核对", "领导安排：明天下午前整理渠道名单", "参加需求评审，确认周五提测", "后来补的一条"]);

        assert!(delete_entry(LOG, 9).is_none());
        let beyond = DeletedEntry { line_index: 99, line: String::new() };
        assert!(restore_deleted_entry(LOG, &beyond).is_none());
    }

    #[test]
    fn work_items_parse_checkboxes_and_notes() {
        let log = "# 今日待办\n\n- [ ] 15:17 今天别忘记买水果\n- [x] 15:20 写周报\n- 15:30 只有时间的备注\n";
        let items = parse_items(log);
        assert_eq!(items.len(), 3);
        assert!(!items[0].done && items[0].checkbox);
        assert_eq!(items[0].time, "15:17");
        assert_eq!(items[0].text, "今天别忘记买水果");
        assert!(items[1].done);
        assert!(!items[2].checkbox, "plain bullet = note line");
        assert_eq!(items[2].text, "只有时间的备注");
        assert!(parse_items("").is_empty());
    }

    #[test]
    fn append_toggle_edit_take_round_trip() {
        let empty = "";
        let with_task = append_item(empty, "今日待办", "09:00", "买水果", true);
        assert!(with_task.starts_with("# 今日待办\n\n"));
        let with_note = append_item(&with_task, "今日待办", "09:05", "随手记", false);
        assert_eq!(parse_items(&with_note).len(), 2);
        assert!(!parse_items(&with_note)[1].checkbox);
        assert_eq!(append_item(&with_note, "今日待办", "09:06", "   ", false), with_note);

        let done = set_item_done(&with_note, 0, true).unwrap();
        assert!(done.contains("- [x] 09:00 买水果"));
        assert!(done.contains("- 09:05 随手记"));
        let undone = set_item_done(&done, 0, false).unwrap();
        assert!(undone.contains("- [ ] 09:00 买水果"));

        let renamed = set_item_text(&with_note, 1, "改过的随手记").unwrap();
        assert!(renamed.contains("- 09:05 改过的随手记"));
        assert!(set_item_text(&with_note, 1, " ").is_none());
        assert!(set_item_done(&with_note, 9, true).is_none());

        let (rest, removed, item) = take_item(&with_note, 0).unwrap();
        assert_eq!(item.text, "买水果");
        assert_eq!(parse_items(&rest).len(), 1);
        assert_eq!(restore_deleted_entry(&rest, &removed).unwrap(), with_note);
    }

    #[test]
    fn task_report_splits_done_and_open_and_ignores_notes() {
        let tasks = vec![
            WorkItem { time: "09:00".into(), text: "完成报价核对".into(), done: true, checkbox: true },
            WorkItem { time: "10:00".into(), text: "整理渠道名单".into(), done: false, checkbox: true },
        ];
        let report = build_task_report("2026-12-30", &tasks).unwrap();
        assert!(report.markdown.contains("## 今日完成\n\n- 完成报价核对\n"));
        assert!(report.markdown.contains("## 待跟进 / 明日计划\n\n- 整理渠道名单\n"));
        assert!(report.plain.contains("【今日完成】\n1. 完成报价核对\n"));
        assert!(build_task_report("2026-12-30", &[]).is_none());
        let open_only = vec![WorkItem { time: String::new(), text: "还没做".into(), done: false, checkbox: true }];
        let r = build_task_report("2026-12-30", &open_only).unwrap();
        assert!(!r.markdown.contains("## 今日完成"), "empty sections are omitted");
    }
}
