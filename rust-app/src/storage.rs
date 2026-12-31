//! File-backed note storage: plain `.md` files with atomic writes, history
//! snapshots, a recoverable trash, and external-change detection.

use crate::clock;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

pub const HISTORY_LIMIT: usize = 20;
const MAX_WALK_DEPTH: usize = 8;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);
static NAME_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct StorageError {
    pub action: &'static str,
    pub path: PathBuf,
    pub detail: String,
}

impl StorageError {
    fn io(action: &'static str, path: &Path, err: io::Error) -> Self {
        Self { action, path: path.to_path_buf(), detail: err.to_string() }
    }

    fn msg(action: &'static str, path: &Path, detail: impl Into<String>) -> Self {
        Self { action, path: path.to_path_buf(), detail: detail.into() }
    }
}

impl std::fmt::Display for StorageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}失败：{}（{}）", self.action, self.detail, self.path.display())
    }
}

impl std::error::Error for StorageError {}

pub type SResult<T> = Result<T, StorageError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileSig {
    pub len: u64,
    pub mtime_ms: u64,
}

#[derive(Clone, Debug)]
pub struct Note {
    pub path: String,
    pub name: String,
    /// Legacy per-note folder on disk; kept for path handling, not shown as a category.
    #[allow(dead_code)]
    pub folder: String,
    pub content: String,
    pub color: usize,
    pub updated_at: u64,
    pub disk_sig: FileSig,
}

#[allow(dead_code)] // `wrote` / `snapshot` are used by tests and callers that want save details
#[derive(Clone, Debug)]
pub struct SaveOutcome {
    pub wrote: bool,
    pub snapshot: Option<String>,
    pub updated_at: u64,
}

#[derive(Clone, Debug)]
pub struct HistoryEntry {
    pub name: String,
    pub label: String,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct TrashEntry {
    pub id: String,
    /// Vault-relative path the note will be restored to.
    pub original_rel: String,
    pub display_name: String,
    /// Unix milliseconds when the note was moved to the trash.
    pub deleted_at: u64,
    /// Size of the trashed `.md` file in bytes.
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalState {
    Current,
    Changed(String),
    Missing,
    Unreadable(String),
}

#[derive(Serialize, Deserialize)]
struct TrashMeta {
    original_rel: String,
    file_name: String,
    deleted_at: u64,
}

/// How long a note may sit in `.zhiqian/trash/` before startup cleans it up.
pub const TRASH_TTL_DAYS: u64 = 30;

/// Three-step choices exposed in Settings → 显示与排版.
pub const FONT_SIZE_CHOICES: [f32; 3] = [14.0, 16.0, 18.5];
pub const LINE_HEIGHT_CHOICES: [f32; 3] = [1.65, 1.95, 2.3];
/// `None` means "fill the stage" (no max width).
pub const CONTENT_WIDTH_CHOICES: [Option<f32>; 3] = [Some(560.0), Some(720.0), None];
pub const TIER_LABELS: [&str; 3] = ["小", "中", "大"];
pub const LINE_LABELS: [&str; 3] = ["紧凑", "标准", "宽松"];
pub const WIDTH_LABELS: [&str; 3] = ["窄", "适中", "铺满"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Index into the app's built-in themes; clamped by `sanitize` on load.
    pub theme: usize,
    /// Index into `FONT_SIZE_CHOICES`.
    pub font_size: usize,
    /// Index into `LINE_HEIGHT_CHOICES`.
    pub line_height: usize,
    /// Index into `CONTENT_WIDTH_CHOICES`.
    pub content_width: usize,
    /// Show the shortcut reminder in the bottom-right corner of the paper.
    pub show_shortcuts: bool,
    /// Minimizing hides the window to the system tray instead of the taskbar.
    pub minimize_to_tray: bool,
    /// Closing the window (X / Alt+F4) hides to tray; quit from the tray menu.
    pub close_to_tray: bool,
    /// Play the "tear the note off" animation when a note is deleted (v0.3.0).
    pub paper_tear: bool,
    /// `Ctrl+Shift+Space` summons the main window from anywhere (v0.4.0).
    pub quick_hotkey: bool,
    /// 纸面横线：像信纸一样在正文下画淡横线（v0.4.1）。
    pub paper_lines: bool,
    /// 呼出纸签的全局快捷键写法，如 `Ctrl+Shift+Space`（v0.5.0 起可自定义）。
    pub hotkey_combo: String,
    /// 全局快捷键 / 托盘“快速记录”是否直接进入今日速记；关闭后保留旧行为，回到当前便签正文。
    pub summon_to_today: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: 0,
            font_size: 1,
            line_height: 1,
            content_width: 1,
            show_shortcuts: true,
            minimize_to_tray: false,
            close_to_tray: false,
            paper_tear: true,
            quick_hotkey: true,
            paper_lines: false,
            hotkey_combo: String::from("Ctrl+Shift+Space"),
            summon_to_today: true,
        }
    }
}

impl Settings {
    /// Clamp every tier index into range so a hand-edited JSON can't panic the UI.
    pub fn sanitize(&mut self) {
        self.theme = self.theme.min(5);
        self.font_size = self.font_size.min(FONT_SIZE_CHOICES.len() - 1);
        self.line_height = self.line_height.min(LINE_HEIGHT_CHOICES.len() - 1);
        self.content_width = self.content_width.min(CONTENT_WIDTH_CHOICES.len() - 1);
    }

    pub fn font_px(&self) -> f32 {
        FONT_SIZE_CHOICES[self.font_size.min(FONT_SIZE_CHOICES.len() - 1)]
    }

    pub fn line_mul(&self) -> f32 {
        LINE_HEIGHT_CHOICES[self.line_height.min(LINE_HEIGHT_CHOICES.len() - 1)]
    }

    pub fn content_max_width(&self) -> Option<f32> {
        CONTENT_WIDTH_CHOICES[self.content_width.min(CONTENT_WIDTH_CHOICES.len() - 1)]
    }
}

#[derive(Clone, Debug)]
pub struct Storage {
    root: PathBuf,
}

impl Storage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn default_root() -> PathBuf {
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
        let docs = PathBuf::from(&home).join("Documents");
        if docs.is_dir() {
            docs.join("纸签笔记")
        } else {
            PathBuf::from(&home).join("纸签笔记")
        }
    }

    pub fn for_user() -> Self {
        Self::new(Self::default_root())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn meta_dir(&self) -> PathBuf {
        self.root.join(".zhiqian")
    }

    fn history_root(&self) -> PathBuf {
        self.meta_dir().join("history")
    }

    fn trash_root(&self) -> PathBuf {
        self.meta_dir().join("trash")
    }

    fn daily_root(&self) -> PathBuf {
        self.meta_dir().join("daily")
    }

    fn daily_log_path(&self, date_key: &str) -> SResult<PathBuf> {
        if clock::parse_date_key(date_key).is_none() {
            return Err(StorageError::msg(
                "读取工作日志",
                &self.daily_root(),
                format!("无效的日期：{date_key}"),
            ));
        }
        Ok(self.daily_root().join(format!("{date_key}.md")))
    }

    /// One plain Markdown working log per day, under `.zhiqian/daily/` so it
    /// stays out of the flat notes list while remaining easy to inspect/backup.
    pub fn read_daily_log(&self, date_key: &str) -> SResult<String> {
        let path = self.daily_log_path(date_key)?;
        match fs::read_to_string(&path) {
            Ok(content) => Ok(content),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(StorageError::io("读取工作日志", &path, e)),
        }
    }

    pub fn write_daily_log(&self, date_key: &str, content: &str) -> SResult<()> {
        let path = self.daily_log_path(date_key)?;
        atomic_write(&path, content.as_bytes())
    }

    fn inbox_path(&self) -> PathBuf {
        self.meta_dir().join("inbox.md")
    }

    fn thinking_path(&self, date_key: &str) -> SResult<PathBuf> {
        if clock::parse_date_key(date_key).is_none() {
            return Err(StorageError::msg(
                "读取思路整理",
                &self.meta_dir(),
                format!("无效的日期：{date_key}"),
            ));
        }
        Ok(self.meta_dir().join("thoughts").join(format!("{date_key}.md")))
    }

    /// 收件箱 is a single long-lived file.
    pub fn read_inbox(&self) -> SResult<String> {
        let path = self.inbox_path();
        match fs::read_to_string(&path) {
            Ok(content) => Ok(content),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(StorageError::io("读取收件箱", &path, e)),
        }
    }

    pub fn write_inbox(&self, content: &str) -> SResult<()> {
        atomic_write(&self.inbox_path(), content.as_bytes())
    }

    /// 思路整理 lives next to the daily logs but in its own folder, so the two
    /// sections never mix when the report only reads 今日待办.
    pub fn read_thoughts(&self, date_key: &str) -> SResult<String> {
        let path = self.thinking_path(date_key)?;
        match fs::read_to_string(&path) {
            Ok(content) => Ok(content),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(StorageError::io("读取思路整理", &path, e)),
        }
    }

    pub fn write_thoughts(&self, date_key: &str, content: &str) -> SResult<()> {
        let path = self.thinking_path(date_key)?;
        atomic_write(&path, content.as_bytes())
    }

    fn seed_marker(&self) -> PathBuf {
        self.meta_dir().join("initialized")
    }

    fn colors_file(&self) -> PathBuf {
        self.root.join(".zhiqian_colors.json")
    }

    fn settings_file(&self) -> PathBuf {
        self.meta_dir().join("settings.json")
    }

    /// 星标收藏：只存相对路径列表，不改动任何 `.md` 文件。
    fn pins_file(&self) -> PathBuf {
        self.meta_dir().join("pins.json")
    }

    /// Create the vault and metadata directories. New notes live directly in
    /// the vault root: no categories or sample notes are created, and existing
    /// `.md` files are never touched (legacy sub-folder notes stay readable).
    pub fn initialize(&self) -> SResult<()> {
        fs::create_dir_all(&self.root).map_err(|e| StorageError::io("创建笔记目录", &self.root, e))?;
        let meta = self.meta_dir();
        fs::create_dir_all(&meta).map_err(|e| StorageError::io("创建配置目录", &meta, e))?;
        let marker = self.seed_marker();
        if !marker.exists() {
            atomic_write(&marker, b"v2\n")?;
        }
        // Notes older than 30 days in the trash are cleaned up on every startup.
        let _ = self.purge_trash_older_than(TRASH_TTL_DAYS);
        Ok(())
    }

    pub fn load_colors(&self) -> HashMap<String, usize> {
        fs::read_to_string(self.colors_file())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Legacy per-note color map (older builds tinted single notes). Kept so
    /// existing `.zhiqian_colors.json` files keep loading; the UI now stores the
    /// app-wide theme in `Settings`.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn save_colors(&self, map: &HashMap<String, usize>) -> SResult<()> {
        let json = serde_json::to_vec_pretty(map)
            .map_err(|e| StorageError::msg("保存纸色设置", &self.colors_file(), e.to_string()))?;
        atomic_write(&self.colors_file(), &json)
    }

    /// App-wide preferences. Missing or unreadable files fall back to defaults
    /// so a damaged settings file can never block startup.
    pub fn load_settings(&self) -> Settings {
        let mut settings = fs::read_to_string(self.settings_file())
            .ok()
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_default();
        settings.sanitize();
        settings
    }

    pub fn save_settings(&self, settings: &Settings) -> SResult<()> {
        let mut clean = settings.clone();
        clean.sanitize();
        let json = serde_json::to_vec_pretty(&clean)
            .map_err(|e| StorageError::msg("保存设置", &self.settings_file(), e.to_string()))?;
        atomic_write(&self.settings_file(), &json)
    }

    /// 读取星标收藏（`.zhiqian/pins.json`，相对路径数组）。缺失或损坏时返回空列表。
    pub fn load_pins(&self) -> Vec<String> {
        fs::read_to_string(self.pins_file())
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_pins(&self, pins: &[String]) -> SResult<()> {
        let json = serde_json::to_vec_pretty(pins)
            .map_err(|e| StorageError::msg("保存星标", &self.pins_file(), e.to_string()))?;
        atomic_write(&self.pins_file(), &json)
    }

    pub fn safe_path(&self, rel: &str) -> Option<PathBuf> {
        if rel.is_empty() || rel.starts_with('/') || rel.starts_with('\\') || rel.contains(':') {
            return None;
        }
        let normalized = rel.replace('\\', "/");
        if normalized.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
            return None;
        }
        Some(self.root.join(&normalized))
    }

    fn scan_md_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        walk_md(&self.root, &self.root, &mut out, 0);
        out.sort();
        out
    }

    /// List notes sorted by last-modified time (newest first).
    pub fn list_notes(&self, colors: &HashMap<String, usize>) -> Vec<Note> {
        let mut notes: Vec<Note> = self
            .scan_md_paths()
            .iter()
            .filter_map(|rel| self.read_note(rel, colors))
            .collect();
        notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.path.cmp(&b.path)));
        notes
    }

    pub fn read_note(&self, rel: &str, colors: &HashMap<String, usize>) -> Option<Note> {
        let full = self.safe_path(rel)?;
        let content = fs::read_to_string(&full).ok()?;
        let meta = fs::metadata(&full).ok()?;
        let updated_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let disk_sig = signature_of(&meta, content.len() as u64);
        let stem = stem_of(rel);
        Some(Note {
            path: rel.replace('\\', "/"),
            name: display_title(&content, &stem),
            folder: folder_of(rel),
            content,
            color: *colors.get(&rel.replace('\\', "/")).unwrap_or(&0),
            updated_at,
            disk_sig,
        })
    }

    /// Create a new note. An empty `folder` puts the note directly in the vault
    /// root (the normal UI path); a safe relative folder is still accepted for
    /// legacy notes and conflict copies. The filename is fixed from `title` and
    /// never renamed implicitly when the H1 changes later.
    pub fn create_note(&self, folder: &str, title: &str, content: &str) -> SResult<Note> {
        fs::create_dir_all(&self.root).map_err(|e| StorageError::io("创建笔记目录", &self.root, e))?;
        let folder = folder.trim().replace('\\', "/");
        let folder = folder.trim_matches('/').to_string();
        let valid = folder.is_empty()
            || folder.split('/').all(|p| {
                !p.is_empty()
                    && p != "."
                    && p != ".."
                    && !p.starts_with('.')
                    && !p.contains(':')
                    && !p.chars().any(|c| c.is_control())
            });
        if !valid {
            return Err(StorageError::msg("新建便签", &self.root, format!("无效的保存目录：{}", folder)));
        }
        if !folder.is_empty() {
            let folder_path = self.root.join(&folder);
            fs::create_dir_all(&folder_path)
                .map_err(|e| StorageError::io("创建保存目录", &folder_path, e))?;
        }
        let base = sanitize_filename(title);

        for n in 1..=9999u32 {
            let file_stem = if n == 1 { base.clone() } else { format!("{} {}", base, n) };
            let rel = if folder.is_empty() {
                format!("{}.md", file_stem)
            } else {
                format!("{}/{}.md", folder, file_stem)
            };
            let full = self.root.join(&rel);
            match OpenOptions::new().write(true).create_new(true).open(&full) {
                Ok(mut file) => {
                    let written = file.write_all(content.as_bytes()).and_then(|_| file.sync_all());
                    drop(file);
                    if let Err(e) = written {
                        let _ = fs::remove_file(&full);
                        return Err(StorageError::io("新建便签", &full, e));
                    }
                    let colors = self.load_colors();
                    return self.read_note(&rel, &colors).ok_or_else(|| {
                        StorageError::msg("新建便签", &full, "文件写入后无法读取")
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(StorageError::io("新建便签", &full, e)),
            }
        }
        Err(StorageError::msg("新建便签", &self.root, "同名文件过多，无法生成新文件名"))
    }

    /// Save a note atomically. When the existing file differs, its previous
    /// bytes are copied to history first. A failure leaves the caller's dirty
    /// state untouched and preserves the previous file.
    pub fn save_note(&self, rel: &str, content: &str) -> SResult<SaveOutcome> {
        let full = self
            .safe_path(rel)
            .ok_or_else(|| StorageError::msg("保存", &self.root, format!("无效的便签路径：{}", rel)))?;
        if !rel.replace('\\', "/").to_ascii_lowercase().ends_with(".md") {
            return Err(StorageError::msg("保存", &full, "只允许保存 .md 便签"));
        }

        let old = match fs::read(&full) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(StorageError::io("读取现有便签", &full, e)),
        };

        if let Some(old_bytes) = &old {
            if old_bytes.as_slice() == content.as_bytes() {
                let updated_at = fs::metadata(&full)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or_else(clock::now_ms);
                return Ok(SaveOutcome { wrote: false, snapshot: None, updated_at });
            }
            let snapshot = self.write_snapshot(rel, old_bytes)?;
            atomic_write(&full, content.as_bytes())?;
            Ok(SaveOutcome { wrote: true, snapshot: Some(snapshot), updated_at: clock::now_ms() })
        } else {
            atomic_write(&full, content.as_bytes())?;
            Ok(SaveOutcome { wrote: true, snapshot: None, updated_at: clock::now_ms() })
        }
    }

    /// Compare the file on disk with the content the editor last loaded/saved.
    pub fn check_external(&self, rel: &str, baseline: &str) -> ExternalState {
        let Some(full) = self.safe_path(rel) else {
            return ExternalState::Unreadable("无效的便签路径".into());
        };
        match fs::read(&full) {
            Ok(bytes) => {
                if bytes.as_slice() == baseline.as_bytes() {
                    ExternalState::Current
                } else {
                    ExternalState::Changed(String::from_utf8_lossy(&bytes).into_owned())
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => ExternalState::Missing,
            Err(e) => ExternalState::Unreadable(e.to_string()),
        }
    }

    pub fn file_signature(&self, rel: &str) -> Option<FileSig> {
        let full = self.safe_path(rel)?;
        let meta = fs::metadata(&full).ok()?;
        Some(signature_of(&meta, meta.len()))
    }

    // ---------- history ----------

    fn history_dir(&self, rel: &str) -> PathBuf {
        self.history_root().join(format!("{}.d", rel.replace('\\', "/")))
    }

    fn write_snapshot(&self, rel: &str, bytes: &[u8]) -> SResult<String> {
        let dir = self.history_dir(rel);
        fs::create_dir_all(&dir).map_err(|e| StorageError::io("创建历史目录", &dir, e))?;
        let name = format!("{}-{:04}.md", clock::stamp_now(), next_counter());
        atomic_write(&dir.join(&name), bytes)?;
        prune_directory(&dir, HISTORY_LIMIT);
        Ok(name)
    }

    /// History entries for a note, newest first.
    pub fn list_history(&self, rel: &str) -> SResult<Vec<HistoryEntry>> {
        let dir = self.history_dir(rel);
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(StorageError::io("读取历史目录", &dir, e)),
        };
        let mut entries = Vec::new();
        for entry in rd.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else { continue };
            if name.starts_with('.') || !name.ends_with(".md") {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let stem = name.trim_end_matches(".md");
            let prefix: String = stem.split('-').take(3).collect::<Vec<_>>().join("-");
            let label = clock::display_stamp(&prefix).unwrap_or_else(|| stem.to_string());
            entries.push(HistoryEntry { name: name.to_string(), label, size });
        }
        entries.sort_by(|a, b| b.name.cmp(&a.name));
        Ok(entries)
    }

    pub fn read_history(&self, rel: &str, snapshot_name: &str) -> SResult<String> {
        let path = self.history_snapshot_path(rel, snapshot_name)?;
        fs::read_to_string(&path).map_err(|e| StorageError::io("读取历史版本", &path, e))
    }

    fn history_snapshot_path(&self, rel: &str, snapshot_name: &str) -> SResult<PathBuf> {
        if snapshot_name.is_empty()
            || snapshot_name.contains('/')
            || snapshot_name.contains('\\')
            || snapshot_name.contains("..")
            || !snapshot_name.ends_with(".md")
        {
            let dir = self.history_dir(rel);
            return Err(StorageError::msg("读取历史版本", &dir, "无效的历史快照名称"));
        }
        Ok(self.history_dir(rel).join(snapshot_name))
    }

    /// Restore an old snapshot into the note file. The content being replaced
    /// is itself snapshotted first, so a restore can be undone from history.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn restore_history(&self, rel: &str, snapshot_name: &str) -> SResult<String> {
        let content = self.read_history(rel, snapshot_name)?;
        self.save_note(rel, &content)?;
        Ok(content)
    }

    // ---------- rename ----------

    /// Rename a note's file (keeping it in the same directory) and, when the
    /// file starts with an H1, update that heading too. Refuses to overwrite a
    /// different existing note. History snapshots follow the new path.
    pub fn rename_note(&self, rel: &str, new_title: &str) -> SResult<String> {
        let old_full = self
            .safe_path(rel)
            .ok_or_else(|| StorageError::msg("重命名", &self.root, format!("无效的便签路径：{}", rel)))?;
        if !old_full.is_file() {
            return Err(StorageError::msg("重命名", &old_full, "文件不存在或已被移走"));
        }
        let raw_title = new_title.trim();
        if raw_title.is_empty() {
            return Err(StorageError::msg("重命名", &old_full, "名称不能为空"));
        }
        let folder = folder_of(rel);
        let base = sanitize_filename(raw_title);
        let new_rel = if folder.is_empty() {
            format!("{}.md", base)
        } else {
            format!("{}/{}.md", folder, base)
        };
        let new_full = self
            .safe_path(&new_rel)
            .ok_or_else(|| StorageError::msg("重命名", &self.root, format!("无效的新路径：{}", new_rel)))?;

        let content = fs::read_to_string(&old_full).map_err(|e| StorageError::io("读取便签", &old_full, e))?;
        let updated = if extract_h1(&content).is_some() {
            set_title_in_content(&content, raw_title)
        } else {
            content.clone()
        };
        let case_only = new_rel != rel && new_rel.to_lowercase() == rel.to_lowercase();
        if new_rel != rel && !case_only && new_full.exists() {
            return Err(StorageError::msg("重命名", &new_full, "已存在同名便签"));
        }

        if new_rel != rel && !case_only {
            atomic_write(&new_full, updated.as_bytes())?;
            if let Err(e) = fs::remove_file(&old_full) {
                let _ = fs::remove_file(&new_full);
                return Err(StorageError::io("重命名", &old_full, e));
            }
            let old_history = self.history_dir(rel);
            let new_history = self.history_dir(&new_rel);
            if old_history.exists() && !new_history.exists() {
                if let Some(parent) = new_history.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::rename(&old_history, &new_history);
            }
            return Ok(new_rel);
        }

        if updated != content || case_only {
            atomic_write(&old_full, updated.as_bytes())?;
        }
        if case_only {
            fs::rename(&old_full, &new_full).map_err(|e| StorageError::io("重命名", &new_full, e))?;
        }
        Ok(new_rel)
    }

    // ---------- trash ----------

    /// Move a note to `.zhiqian/trash/<id>/` instead of deleting it forever.
    pub fn delete_note(&self, rel: &str) -> SResult<TrashEntry> {
        let full = self
            .safe_path(rel)
            .ok_or_else(|| StorageError::msg("移到回收站", &self.root, format!("无效的便签路径：{}", rel)))?;
        if !full.is_file() {
            return Err(StorageError::msg("移到回收站", &full, "文件不存在或已被移走"));
        }
        let original_content = fs::read_to_string(&full).unwrap_or_default();
        let display_name = display_title(&original_content, &stem_of(rel));

        let id = format!("{}-{:04}", clock::stamp_now(), next_counter());
        let dir = self.trash_root().join(&id);
        fs::create_dir_all(&dir).map_err(|e| StorageError::io("创建回收站目录", &dir, e))?;
        let file_name = full
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| StorageError::msg("移到回收站", &full, "文件名无效"))?
            .to_string();
        let trash_file = dir.join(&file_name);
        fs::rename(&full, &trash_file).map_err(|e| StorageError::io("移到回收站", &full, e))?;

        let meta = TrashMeta {
            original_rel: rel.replace('\\', "/"),
            file_name: file_name.clone(),
            deleted_at: clock::now_ms(),
        };
        let meta_bytes = match serde_json::to_vec_pretty(&meta) {
            Ok(b) => b,
            Err(e) => {
                let _ = fs::rename(&trash_file, &full);
                let _ = fs::remove_dir_all(&dir);
                return Err(StorageError::msg("移到回收站", &dir, e.to_string()));
            }
        };
        if let Err(e) = atomic_write(&dir.join("meta.json"), &meta_bytes) {
            let _ = fs::rename(&trash_file, &full);
            let _ = fs::remove_dir_all(&dir);
            return Err(e);
        }
        let size = fs::metadata(self.trash_root().join(&id).join(&file_name))
            .map(|m| m.len())
            .unwrap_or(original_content.len() as u64);
        Ok(TrashEntry { id, original_rel: meta.original_rel, display_name, deleted_at: meta.deleted_at, size })
    }

    /// Validate a trash id and return its directory. Rejects path escapes.
    fn trash_dir(&self, id: &str) -> SResult<PathBuf> {
        if id.is_empty()
            || id.starts_with('.')
            || id.contains('/')
            || id.contains('\\')
            || id.contains("..")
            || id.contains(':')
        {
            return Err(StorageError::msg("回收站", &self.trash_root(), "无效的回收站条目编号"));
        }
        Ok(self.trash_root().join(id))
    }

    fn read_trash_entry(root: &Path, id: &str) -> Option<TrashEntry> {
        let dir = root.join(id);
        let raw = fs::read_to_string(dir.join("meta.json")).ok()?;
        let meta: TrashMeta = serde_json::from_str(&raw).ok()?;
        let file = dir.join(&meta.file_name);
        let size = fs::metadata(&file).ok()?.len();
        let content = fs::read_to_string(&file).unwrap_or_default();
        let display_name = display_title(&content, &stem_of(&meta.original_rel));
        Some(TrashEntry {
            id: id.to_string(),
            original_rel: meta.original_rel,
            display_name,
            deleted_at: meta.deleted_at,
            size,
        })
    }

    fn trash_ids(&self) -> Vec<String> {
        let Ok(rd) = fs::read_dir(self.trash_root()) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .filter(|id| !id.starts_with('.'))
            .collect();
        ids.sort();
        ids.reverse(); // stamp-named ids sort newest first
        ids
    }

    /// Every recoverable note in the trash, newest deletion first. Malformed
    /// entries are skipped instead of blocking the trash dialog.
    pub fn list_trash(&self) -> Vec<TrashEntry> {
        let root = self.trash_root();
        let mut entries: Vec<TrashEntry> = self
            .trash_ids()
            .iter()
            .filter_map(|id| Self::read_trash_entry(&root, id))
            .collect();
        entries.sort_by(|a, b| b.deleted_at.cmp(&a.deleted_at).then_with(|| b.id.cmp(&a.id)));
        entries
    }

    /// Permanently remove one trashed note. Nothing outside `.zhiqian/trash/`
    /// is ever touched.
    pub fn delete_trash_forever(&self, id: &str) -> SResult<()> {
        let dir = self.trash_dir(id)?;
        if !dir.is_dir() {
            return Err(StorageError::msg("彻底删除", &dir, "条目已不存在"));
        }
        fs::remove_dir_all(&dir).map_err(|e| StorageError::io("彻底删除", &dir, e))
    }

    /// Permanently remove everything in the trash; returns how many entries were removed.
    pub fn empty_trash(&self) -> SResult<usize> {
        let mut removed = 0;
        for id in self.trash_ids() {
            if self.delete_trash_forever(&id).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Remove trashed notes whose deletion time is older than `cutoff_ms`.
    pub fn purge_trash_before(&self, cutoff_ms: u64) -> usize {
        let root = self.trash_root();
        let mut removed = 0;
        for id in self.trash_ids() {
            let Some(entry) = Self::read_trash_entry(&root, &id) else {
                continue;
            };
            if entry.deleted_at < cutoff_ms && fs::remove_dir_all(root.join(&id)).is_ok() {
                removed += 1;
            }
        }
        removed
    }

    pub fn purge_trash_older_than(&self, days: u64) -> usize {
        let cutoff = clock::now_ms().saturating_sub(days.saturating_mul(86_400_000));
        self.purge_trash_before(cutoff)
    }

    /// Undo a deletion made by `delete_note`. Refuses to overwrite a note that
    /// currently occupies the original path.
    pub fn restore_trash(&self, id: &str) -> SResult<String> {
        if id.is_empty() || id.contains('/') || id.contains('\\') || id.contains("..") {
            return Err(StorageError::msg("恢复便签", &self.trash_root(), "无效的回收站编号"));
        }
        let dir = self.trash_root().join(id);
        let meta_path = dir.join("meta.json");
        let raw = fs::read_to_string(&meta_path).map_err(|e| StorageError::io("读取回收站记录", &meta_path, e))?;
        let meta: TrashMeta = serde_json::from_str(&raw)
            .map_err(|e| StorageError::msg("读取回收站记录", &meta_path, e.to_string()))?;
        let target = self
            .safe_path(&meta.original_rel)
            .ok_or_else(|| StorageError::msg("恢复便签", &meta_path, "回收站记录中的路径无效"))?;
        if target.exists() {
            return Err(StorageError::msg(
                "恢复便签",
                &target,
                "原位置已有同名文件，回收站副本仍然保留",
            ));
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| StorageError::io("恢复便签", parent, e))?;
        }
        let source = dir.join(&meta.file_name);
        fs::rename(&source, &target).map_err(|e| StorageError::io("恢复便签", &source, e))?;
        let _ = fs::remove_file(&meta_path);
        let _ = fs::remove_dir(&dir);
        Ok(meta.original_rel)
    }
}

fn walk_md(dir: &Path, root: &Path, out: &mut Vec<String>, depth: usize) {
    if depth > MAX_WALK_DEPTH {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else { continue };
        if fname.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk_md(&path, root, out, depth + 1);
        } else if path.extension().and_then(|s| s.to_str()) == Some("md") {
            if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

fn signature_of(meta: &fs::Metadata, fallback_len: u64) -> FileSig {
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    FileSig { len: meta.len().max(fallback_len), mtime_ms }
}

fn next_counter() -> u64 {
    NAME_COUNTER.fetch_add(1, Ordering::Relaxed)
}

/// Write bytes to a sibling temp file, flush it to disk and atomically replace
/// the destination. Readers never observe a half-written note.
fn atomic_write(path: &Path, bytes: &[u8]) -> SResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| StorageError::msg("写入", path, "目标路径没有父目录"))?;
    fs::create_dir_all(parent).map_err(|e| StorageError::io("创建目录", parent, e))?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| StorageError::msg("写入", path, "文件名无效"))?;
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{}.{}.{}.tmp", file_name, std::process::id(), seq));

    let write_result = (|| -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(StorageError::io("写入", path, e));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(StorageError::io("替换文件", path, e));
    }
    Ok(())
}

/// Keep the newest `limit` `.md` files in a directory (names sort by time).
fn prune_directory(dir: &Path, limit: usize) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut names: Vec<String> = rd
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            (name.ends_with(".md") && !name.starts_with('.')).then_some(name)
        })
        .collect();
    names.sort();
    if names.len() <= limit {
        return;
    }
    for name in names.iter().take(names.len() - limit) {
        let _ = fs::remove_file(dir.join(name));
    }
}

// ---------- pure helpers ----------

/// Directory part of a note's vault-relative path. Root-level notes return an
/// empty string; legacy notes inside a sub-folder return that folder.
pub fn folder_of(rel: &str) -> String {
    let normalized = rel.replace('\\', "/");
    normalized.rsplit_once('/').map(|(folder, _)| folder.to_string()).unwrap_or_default()
}

pub fn stem_of(rel: &str) -> String {
    let normalized = rel.replace('\\', "/");
    normalized
        .rsplit('/')
        .next()
        .and_then(|f| f.strip_suffix(".md").or(Some(f)))
        .unwrap_or("未命名便签")
        .to_string()
}

/// Title comes from a leading `# ` line on the very first line only. This is
/// deliberately stricter than "first non-empty line" so external Markdown
/// without an H1 is not duplicated between the title field and body.
pub fn extract_h1(content: &str) -> Option<String> {
    let first = content.lines().next()?;
    let rest = first.strip_prefix("# ")?;
    Some(rest.trim().to_string())
}

pub fn display_title(content: &str, stem: &str) -> String {
    if let Some(title) = extract_h1(content) {
        if !title.is_empty() {
            return title;
        }
    }
    let stem = stem.trim();
    if stem.is_empty() {
        "未命名便签".into()
    } else {
        stem.to_string()
    }
}

/// Replace the leading H1 in the Markdown content, or prepend one when the file
/// has no H1. Only the title line changes; the body bytes stay intact.
pub fn set_title_in_content(content: &str, title: &str) -> String {
    let first_end = content.find('\n');
    let first = match first_end {
        Some(i) => &content[..i],
        None => content,
    };
    let first_no_cr = first.strip_suffix('\r').unwrap_or(first);
    if first_no_cr.starts_with("# ") {
        let tail = &content[first_no_cr.len()..];
        format!("# {}{}", title, tail)
    } else if content.is_empty() {
        format!("# {}\n", title)
    } else if content.starts_with('\n') || content.starts_with("\r\n") {
        format!("# {}\n{}", title, content)
    } else {
        format!("# {}\n\n{}", title, content)
    }
}

pub fn toggle_task_in_content(content: &str, line_idx: usize) -> Option<String> {
    let mut out = String::with_capacity(content.len() + 1);
    let mut found = false;
    for (i, raw) in content.split_inclusive('\n').enumerate() {
        if i != line_idx {
            out.push_str(raw);
            continue;
        }
        let (line, ending) = if let Some(l) = raw.strip_suffix("\r\n") {
            (l, "\r\n")
        } else if let Some(l) = raw.strip_suffix('\n') {
            (l, "\n")
        } else {
            (raw, "")
        };
        let toggled = if let Some(rest) = line.strip_prefix("- [ ] ") {
            Some(format!("- [x] {}", rest))
        } else if let Some(rest) = line
            .strip_prefix("- [x] ")
            .or_else(|| line.strip_prefix("- [X] "))
        {
            Some(format!("- [ ] {}", rest))
        } else {
            None
        };
        match toggled {
            Some(t) => {
                out.push_str(&t);
                out.push_str(ending);
                found = true;
            }
            None => out.push_str(raw),
        }
    }
    found.then_some(out)
}

/// Count Markdown task lines, ignoring fenced code blocks.
pub fn count_tasks(content: &str) -> (usize, usize) {
    let mut done = 0;
    let mut total = 0;
    let mut in_code = false;
    for raw in content.lines() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if line.starts_with("- [ ] ") {
            total += 1;
        } else if line.starts_with("- [x] ") || line.starts_with("- [X] ") {
            done += 1;
            total += 1;
        }
    }
    (done, total)
}

/// Make a title safe as a Windows filename stem. Reserved device names,
/// leading/trailing dots, path separators and over-long titles are handled.
pub fn sanitize_filename(input: &str) -> String {
    let mut out = String::new();
    for ch in input.trim().chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    let mut s = out.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).trim().to_string();
    if s.to_ascii_lowercase().ends_with(".md") && s.chars().count() > 3 {
        let cut = s.len() - 3;
        s.truncate(cut);
        s = s.trim_end_matches(['.', ' ']).trim().to_string();
    }
    if s.is_empty() {
        s = "未命名便签".into();
    }
    let stem_upper = s.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    if reserved.contains(&stem_upper.as_str()) {
        s = format!("_{}", s);
    }
    if s.chars().count() > 80 {
        s = s.chars().take(80).collect::<String>();
        s = s.trim_end_matches(['.', ' ']).trim().to_string();
        if s.is_empty() {
            s = "未命名便签".into();
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static TEST_ROOT_COUNTER: AtomicU64 = AtomicU64::new(1);

    struct TempVault {
        root: PathBuf,
    }

    impl TempVault {
        fn new() -> Self {
            let id = TEST_ROOT_COUNTER.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "zhiqian-test-{}-{}-{}",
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

    #[test]
    fn initialize_creates_layout_without_seeding_or_touching_notes() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        assert!(storage.seed_marker().exists());
        assert!(vault.root.join(".zhiqian").is_dir());
        assert!(storage.scan_md_paths().is_empty(), "a fresh vault starts empty: no categories or sample notes");
        assert!(!vault.root.join("今日必做").exists());

        let note = vault.root.join("已有.md");
        fs::write(&note, "# 已有\n\n保留我\n").unwrap();
        storage.initialize().unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "# 已有\n\n保留我\n");
        assert_eq!(storage.scan_md_paths(), vec!["已有.md".to_string()]);
    }

    #[test]
    fn legacy_vault_without_marker_keeps_and_lists_nested_notes() {
        let vault = TempVault::new();
        let note = vault.root.join("灵感速记/已有.md");
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        fs::write(&note, "# 已有\n\n保留我\n").unwrap();
        let storage = vault.storage();
        storage.initialize().unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "# 已有\n\n保留我\n");
        assert!(storage.seed_marker().exists());
        let notes = storage.list_notes(&HashMap::new());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].path, "灵感速记/已有.md");
        assert_eq!(notes[0].folder, "灵感速记");
        assert!(!vault.root.join("今日必做").exists());
    }

    #[test]
    fn root_notes_ignore_categories_and_reject_unsafe_folders() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let a = storage.create_note("", "未命名便签", "# 未命名便签\n\n").unwrap();
        let b = storage.create_note("", "未命名便签", "# 未命名便签\n\n").unwrap();
        assert_eq!(a.path, "未命名便签.md");
        assert_eq!(b.path, "未命名便签 2.md");
        assert!(vault.root.join("未命名便签.md").is_file());
        assert_eq!(folder_of(&a.path), "");
        assert_eq!(folder_of("旧分类/旧便签.md"), "旧分类");
        assert_eq!(storage.list_notes(&HashMap::new()).len(), 2);
        assert!(storage.create_note("../越界", "坏", "x").is_err());
        assert!(storage.create_note("a/../b", "坏", "x").is_err());
    }

    #[test]
    fn settings_round_trip_old_files_and_bad_json_fall_back_safely() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let defaults = storage.load_settings();
        assert_eq!(defaults.theme, 0);
        assert_eq!((defaults.font_size, defaults.line_height, defaults.content_width), (1, 1, 1));
        assert!(defaults.show_shortcuts);
        assert!(!defaults.minimize_to_tray && !defaults.close_to_tray);
        assert!(defaults.paper_tear, "撕纸动效默认开启");
        assert!(defaults.quick_hotkey, "全局快捷键默认开启");
        assert!(defaults.summon_to_today, "呼出默认进入今日速记");
        assert!(!defaults.paper_lines, "纸面横线默认关闭，保持纸面干净");
        assert_eq!(defaults.font_px(), 16.0);
        assert_eq!(defaults.line_mul(), 1.95);
        assert_eq!(defaults.content_max_width(), Some(720.0));

        let mut changed = Settings { theme: 3, font_size: 2, line_height: 0, content_width: 2, show_shortcuts: false, minimize_to_tray: true, close_to_tray: true, paper_tear: false, quick_hotkey: false, paper_lines: true, hotkey_combo: String::from("Ctrl+Alt+Z"), summon_to_today: false };
        storage.save_settings(&changed).unwrap();
        assert_eq!(storage.load_settings(), changed);

        // Settings written by older versions only had `theme`; new fields take defaults.
        fs::write(storage.settings_file(), br#"{"theme": 2}"#).unwrap();
        let migrated = storage.load_settings();
        assert_eq!(migrated.theme, 2);
        assert_eq!(migrated.font_size, 1);
        assert!(migrated.show_shortcuts);
        assert!(migrated.paper_tear, "旧版 settings.json 没有该字段时默认开启");
        assert!(migrated.quick_hotkey, "旧版 settings.json 没有该字段时默认开启");
        assert!(migrated.summon_to_today, "旧配置没有该字段时，呼出默认进入今日速记");
        assert!(!migrated.paper_lines, "旧配置没有横线字段时默认关闭");

        // Out-of-range tiers from a hand-edited file are clamped, not trusted.
        fs::write(storage.settings_file(), br#"{"theme": 99, "font_size": 7, "line_height": 9, "content_width": 5}"#).unwrap();
        let clamped = storage.load_settings();
        assert_eq!((clamped.theme, clamped.font_size, clamped.line_height, clamped.content_width), (5, 2, 2, 2));
        assert_eq!(clamped.font_px(), FONT_SIZE_CHOICES[2]);
        assert_eq!(clamped.content_max_width(), None);

        fs::write(storage.settings_file(), b"not json").unwrap();
        assert_eq!(storage.load_settings().theme, 0);

        // Saving also sanitises so the file on disk never holds invalid indexes.
        changed.font_size = 99;
        storage.save_settings(&changed).unwrap();
        let raw = fs::read_to_string(storage.settings_file()).unwrap();
        assert!(raw.contains("\"font_size\": 2"));
    }

    #[test]
    fn rename_updates_filename_h1_and_history_and_rejects_collisions() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let a = storage.create_note("", "旧名字", "# 旧名字\n\n正文\n").unwrap();
        storage.save_note(&a.path, "# 旧名字\n\n第二版\n").unwrap();
        assert_eq!(storage.list_history(&a.path).unwrap().len(), 1);

        let renamed = storage.rename_note(&a.path, "新名字").unwrap();
        assert_eq!(renamed, "新名字.md");
        assert!(!vault.root.join(&a.path).exists());
        assert_eq!(fs::read_to_string(vault.root.join(&renamed)).unwrap(), "# 新名字\n\n第二版\n");
        assert_eq!(storage.list_history(&renamed).unwrap().len(), 1, "history follows the renamed note");
        assert!(storage.list_history(&a.path).unwrap().is_empty());
        assert!(storage.rename_note(&renamed, "   ").is_err());

        let back = storage.rename_note(&renamed, "旧名字").unwrap();
        assert_eq!(back, "旧名字.md");
        storage.create_note("", "占位", "# 占位\n").unwrap();
        let err = storage.rename_note(&back, "占位").unwrap_err();
        assert!(err.detail.contains("同名"));
        assert!(vault.root.join("占位.md").is_file());
        assert!(vault.root.join("旧名字.md").is_file());

        // Notes without an H1 keep their bytes; legacy folder notes stay in their folder.
        storage.create_note("", "无标题正文", "只有正文\n").unwrap();
        assert_eq!(storage.rename_note("无标题正文.md", "改名后").unwrap(), "改名后.md");
        assert_eq!(fs::read_to_string(vault.root.join("改名后.md")).unwrap(), "只有正文\n");
        let legacy = storage.create_note("旧分类", "旧便签", "# 旧便签\n\n旧\n").unwrap();
        assert_eq!(storage.rename_note(&legacy.path, "新便签").unwrap(), "旧分类/新便签.md");
    }

    #[test]
    fn save_is_atomic_and_snapshots_previous_content() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let rel = "灵感速记/测试.md";
        let first = storage.create_note("灵感速记", "测试", "# 测试\n\n第一版\n").unwrap();
        assert_eq!(first.path, rel);

        let out = storage.save_note(rel, "# 测试\n\n第二版\n").unwrap();
        assert!(out.wrote);
        assert!(out.snapshot.is_some());
        assert_eq!(fs::read_to_string(vault.root.join(rel)).unwrap(), "# 测试\n\n第二版\n");

        let history = storage.list_history(rel).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(storage.read_history(rel, &history[0].name).unwrap(), "# 测试\n\n第一版\n");

        let unchanged = storage.save_note(rel, "# 测试\n\n第二版\n").unwrap();
        assert!(!unchanged.wrote);
        assert!(unchanged.snapshot.is_none());
        assert_eq!(storage.list_history(rel).unwrap().len(), 1);

        // No half-written temp files are left behind.
        let leftovers: Vec<_> = fs::read_dir(vault.root.join("灵感速记"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn history_is_pruned_to_limit() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let rel = "灵感速记/版本多.md";
        storage.create_note("灵感速记", "版本多", "# 版本多\n\n0\n").unwrap();
        for i in 1..=(HISTORY_LIMIT + 5) {
            storage.save_note(rel, &format!("# 版本多\n\n{}\n", i)).unwrap();
        }
        let history = storage.list_history(rel).unwrap();
        assert_eq!(history.len(), HISTORY_LIMIT);
        assert_eq!(storage.read_history(rel, &history[0].name).unwrap(), format!("# 版本多\n\n{}\n", HISTORY_LIMIT + 4));
    }

    #[test]
    fn restore_history_keeps_the_replaced_version() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let rel = "灵感速记/恢复.md";
        storage.create_note("灵感速记", "恢复", "# 恢复\n\n旧版\n").unwrap();
        storage.save_note(rel, "# 恢复\n\n新版\n").unwrap();
        let history = storage.list_history(rel).unwrap();
        assert_eq!(history.len(), 1);

        let restored = storage.restore_history(rel, &history[0].name).unwrap();
        assert_eq!(restored, "# 恢复\n\n旧版\n");
        assert_eq!(fs::read_to_string(vault.root.join(rel)).unwrap(), "# 恢复\n\n旧版\n");
        let after = storage.list_history(rel).unwrap();
        assert_eq!(after.len(), 2);
        assert_eq!(storage.read_history(rel, &after[0].name).unwrap(), "# 恢复\n\n新版\n");
    }

    #[test]
    fn create_note_sanitizes_names_and_avoids_collisions() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();

        let a = storage.create_note("灵感速记", "未命名便签", "# 未命名便签\n\n").unwrap();
        let b = storage.create_note("灵感速记", "未命名便签", "# 未命名便签\n\n").unwrap();
        let c = storage.create_note("灵感速记", "CON", "# CON\n").unwrap();
        let d = storage.create_note("灵感速记", "..嘿嘿.md", "# ..嘿嘿.md\n").unwrap();
        assert_eq!(a.path, "灵感速记/未命名便签.md");
        assert_eq!(b.path, "灵感速记/未命名便签 2.md");
        assert_eq!(c.path, "灵感速记/_CON.md");
        assert!(d.path.starts_with("灵感速记/") && !d.path.contains(".."));
        assert!(d.path.ends_with("嘿嘿.md"));
        assert_eq!(stem_of(&d.path), "嘿嘿");
    }

    #[test]
    fn save_no_longer_renames_files_and_h1_changes_do_not_touch_path() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let rel = "灵感速记/未命名便签 2.md";
        storage.create_note("灵感速记", "未命名便签", "# 未命名便签\n\n").unwrap();
        let note = storage.create_note("灵感速记", "未命名便签", "# 未命名便签\n\n").unwrap();
        assert_eq!(note.path, rel);
        for i in 1..=5 {
            storage.save_note(rel, &format!("# 改过的标题 {}\n\n正文 {}\n", i, i)).unwrap();
            assert!(vault.root.join(rel).exists(), "file must keep its original name");
        }
        storage.initialize().unwrap();
        assert!(vault.root.join(rel).exists());
    }

    #[test]
    fn external_edits_and_deletions_are_detected() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let rel = "灵感速记/外部.md";
        storage.create_note("灵感速记", "外部", "# 外部\n\n基线\n").unwrap();
        let baseline = "# 外部\n\n基线\n";
        assert_eq!(storage.check_external(rel, baseline), ExternalState::Current);
        fs::write(vault.root.join(rel), "# 外部\n\n别人改的\n").unwrap();
        assert_eq!(
            storage.check_external(rel, baseline),
            ExternalState::Changed("# 外部\n\n别人改的\n".into())
        );
        fs::remove_file(vault.root.join(rel)).unwrap();
        assert_eq!(storage.check_external(rel, baseline), ExternalState::Missing);
    }

    #[test]
    fn delete_moves_to_trash_and_can_be_restored_once() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let rel = "工作记录/重要.md";
        storage.create_note("工作记录", "重要", "# 重要\n\n不能丢\n").unwrap();
        let entry = storage.delete_note(rel).unwrap();
        assert_eq!(entry.original_rel, rel);
        assert_eq!(entry.display_name, "重要");
        assert!(!vault.root.join(rel).exists());
        assert!(vault.root.join(".zhiqian/trash").join(&entry.id).is_dir());

        let restored = storage.restore_trash(&entry.id).unwrap();
        assert_eq!(restored, rel);
        assert_eq!(fs::read_to_string(vault.root.join(rel)).unwrap(), "# 重要\n\n不能丢\n");
        assert!(storage.restore_trash(&entry.id).is_err());

        // A conflicting note prevents silent overwrite and keeps the trash copy.
        let entry2 = storage.delete_note(rel).unwrap();
        storage.create_note("工作记录", "重要", "# 重要\n\n新文件占位\n").unwrap();
        assert!(storage.restore_trash(&entry2.id).is_err());
        assert!(vault.root.join(".zhiqian/trash").join(&entry2.id).join("meta.json").exists());
    }

    #[test]
    fn failed_save_reports_error_and_preserves_previous_file() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let rel = "灵感速记/拒绝写入.md";
        storage.create_note("灵感速记", "拒绝写入", "# 拒绝写入\n\n旧内容\n").unwrap();

        // Point the note path at a directory: reading fails, so saving must fail.
        fs::remove_file(vault.root.join(rel)).unwrap();
        fs::create_dir(vault.root.join(rel)).unwrap();
        let err = storage.save_note(rel, "# 拒绝写入\n\n新内容\n").unwrap_err();
        assert!(err.detail.contains("目录") || err.detail.contains("directory") || !err.detail.is_empty());
        assert!(vault.root.join(rel).is_dir());
    }

    #[test]
    fn colors_round_trip() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let mut colors = storage.load_colors();
        colors.insert("今日必做/今日必做.md".into(), 3);
        storage.save_colors(&colors).unwrap();
        assert_eq!(storage.load_colors().get("今日必做/今日必做.md"), Some(&3));
    }

    #[test]
    fn title_helpers_handle_h1_and_plain_markdown() {
        assert_eq!(extract_h1("# 标题\n正文"), Some("标题".into()));
        assert_eq!(extract_h1("\n# 标题"), None);
        assert_eq!(extract_h1("## 二级标题"), None);
        assert_eq!(display_title("正文第一行\n更多", "文件名"), "文件名");
        assert_eq!(display_title("# 标题\n正文", "文件名"), "标题");
        assert_eq!(display_title("# \n正文", "文件名"), "文件名");
        assert_eq!(set_title_in_content("# 旧\n\n正文\n", "新"), "# 新\n\n正文\n");
        assert_eq!(set_title_in_content("正文\n", "新"), "# 新\n\n正文\n");
        assert_eq!(set_title_in_content("", "新"), "# 新\n");
        assert_eq!(set_title_in_content("\n正文", "新"), "# 新\n\n正文");
        assert_eq!(set_title_in_content("# 旧\r\n正文\r\n", "新"), "# 新\r\n正文\r\n");
    }

    #[test]
    fn task_helpers_ignore_code_blocks_and_toggle_uppercase() {
        let content = "# 待办\n\n- [ ] 一\n- [x] 二\n- [X] 三\n\n```\n- [ ] 示例不算\n```\n";
        assert_eq!(count_tasks(content), (2, 3));
        let toggled = toggle_task_in_content(content, 2).unwrap();
        assert!(toggled.contains("- [x] 一\n"));
        assert!(toggled.contains("- [x] 二\n"));
        let toggled_second = toggle_task_in_content(content, 3).unwrap();
        assert!(toggled_second.contains("- [ ] 二\n"));
        let toggled_upper = toggle_task_in_content(content, 4).unwrap();
        assert!(toggled_upper.contains("- [ ] 三\n"));
        assert!(toggle_task_in_content(content, 0).is_none());
        let no_newline = toggle_task_in_content("# 待办\n- [ ] 唯一一行", 1).unwrap();
        assert_eq!(no_newline, "# 待办\n- [x] 唯一一行");
        let crlf = toggle_task_in_content("- [ ] 一\r\n- [x] 二\r\n", 0).unwrap();
        assert_eq!(crlf, "- [x] 一\r\n- [x] 二\r\n");
    }

    #[test]
    fn trash_lists_entries_permanently_deletes_and_empties() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let a = storage.create_note("", "旧的便签", "# 旧的便签\n\n内容一\n").unwrap();
        let b = storage.create_note("", "新的便签", "# 新的便签\n\n内容二\n").unwrap();
        let ta = storage.delete_note(&a.path).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(4));
        let tb = storage.delete_note(&b.path).unwrap();
        assert!(ta.size > 0 && tb.size > 0);

        let list = storage.list_trash();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, tb.id, "newest deletion first");
        assert_eq!(list[0].display_name, "新的便签");
        assert_eq!(list[0].original_rel, "新的便签.md");
        assert!(list[0].deleted_at >= list[1].deleted_at);
        assert_eq!(list[1].original_rel, "旧的便签.md");

        // Rejects ids that try to escape the trash directory.
        assert!(storage.delete_trash_forever("../settings.json").is_err());
        assert!(storage.delete_trash_forever("..").is_err());
        assert!(storage.delete_trash_forever("nope").is_err());

        storage.delete_trash_forever(&tb.id).unwrap();
        assert_eq!(storage.list_trash().len(), 1);
        assert!(storage.restore_trash(&tb.id).is_err(), "permanently deleted entries cannot be restored");
        assert!(vault.root.join(&b.path).exists() == false);

        assert_eq!(storage.empty_trash().unwrap(), 1);
        assert!(storage.list_trash().is_empty());
        assert!(storage.restore_trash(&ta.id).is_err());
        assert!(fs::read_dir(vault.root.join(".zhiqian/trash")).unwrap().next().is_none());
    }

    #[test]
    fn trash_purge_removes_entries_older_than_cutoff_and_keeps_recent_ones() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        let old = storage.create_note("", "很久以前", "# 很久以前\n\n旧\n").unwrap();
        let recent = storage.create_note("", "昨天", "# 昨天\n\n新\n").unwrap();
        let old_entry = storage.delete_note(&old.path).unwrap();
        let recent_entry = storage.delete_note(&recent.path).unwrap();

        // Backdate the first trash entry by rewriting its meta.json.
        let meta_path = vault.root.join(".zhiqian/trash").join(&old_entry.id).join("meta.json");
        let raw = fs::read_to_string(&meta_path).unwrap();
        let mut meta: TrashMeta = serde_json::from_str(&raw).unwrap();
        meta.deleted_at = clock::now_ms().saturating_sub(31 * 86_400_000);
        fs::write(&meta_path, serde_json::to_vec_pretty(&meta).unwrap()).unwrap();

        let list = storage.list_trash();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, recent_entry.id, "recent entry sorts first once the old one is backdated");

        // Startup (initialize) triggers the 30-day cleanup.
        storage.initialize().unwrap();
        let remaining = storage.list_trash();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, recent_entry.id);
        assert!(!vault.root.join(".zhiqian/trash").join(&old_entry.id).exists());
        assert_eq!(storage.restore_trash(&recent_entry.id).unwrap(), "昨天.md");
        assert!(vault.root.join("昨天.md").is_file());

        // Direct cutoff control: a future cutoff purges everything.
        let third = storage.create_note("", "今天", "# 今天\n").unwrap();
        storage.delete_note(&third.path).unwrap();
        assert_eq!(storage.purge_trash_before(u64::MAX), 1);
        assert!(storage.list_trash().is_empty());
    }

    #[test]
    fn sanitize_filename_covers_windows_edge_cases() {
        assert_eq!(sanitize_filename("a/b:c*d?"), "a_b_c_d_");
        assert_eq!(sanitize_filename("   "), "未命名便签");
        assert_eq!(sanitize_filename("..."), "未命名便签");
        assert_eq!(sanitize_filename(" nul "), "_nul");
        assert_eq!(sanitize_filename(".隐藏.md"), "隐藏");
        assert_eq!(sanitize_filename("长".repeat(120).as_str()).chars().count(), 80);
    }

    #[test]
    fn safe_path_rejects_escapes() {
        let vault = TempVault::new();
        let storage = vault.storage();
        assert!(storage.safe_path("../x.md").is_none());
        assert!(storage.safe_path("a/../../x.md").is_none());
        assert!(storage.safe_path("/abs.md").is_none());
        assert!(storage.safe_path("C:/x.md").is_none());
        assert!(storage.safe_path("a//b.md").is_none());
        assert!(storage.safe_path("a/b.md").is_some());
    }

    #[test]
    fn daily_logs_round_trip_under_meta_and_reject_bad_dates() {
        let vault = TempVault::new();
        let storage = vault.storage();
        storage.initialize().unwrap();
        assert_eq!(storage.read_daily_log("2026-12-28").unwrap(), "", "missing day starts blank");
        assert!(!storage.daily_root().exists(), "reading does not create directories");

        let content = "# 2026-12-28 工作日志\n\n- 09:08 完成核对\n";
        storage.write_daily_log("2026-12-28", content).unwrap();
        assert_eq!(storage.read_daily_log("2026-12-28").unwrap(), content);
        assert!(vault.root.join(".zhiqian/daily/2026-12-28.md").is_file());
        assert!(storage.list_notes(&HashMap::new()).is_empty(), "daily logs do not clutter the notes list");

        storage.write_daily_log("2026-12-28", "# 2026-12-28 工作日志\n").unwrap();
        assert_eq!(storage.read_daily_log("2026-12-28").unwrap(), "# 2026-12-28 工作日志\n");
        assert!(storage.write_daily_log("../escape", "x").is_err());
        assert!(storage.write_daily_log("2026-02-30", "x").is_err());
        assert!(storage.read_daily_log("2026-13-01").is_err());
        assert!(!vault.root.join(".zhiqian/daily/2026-13-01.md").exists());
    }
}
