# 架构说明

纸签是一个单二进制 Windows 桌面应用：`rust-app/src/main.rs` 负责界面与交互，其余模块
聚焦在可单测的纯逻辑与系统集成上。本文说明各模块职责、数据流与几个关键设计决策。

## 1. 模块划分

```
src/main.rs ──┬─ storage.rs ── 笔记读写 / 原子写 / 历史快照 / 回收站 / 设置
              ├─ markdown.rs ─ 块解析 / 搜索 / 列表续写 / 网址粘贴（纯函数，无 UI 依赖）
              ├─ daily.rs ───── 三栏条目解析/改写、日报 Markdown/纯文本生成（纯函数）
              ├─ workbench.rs ─ 三栏工作台（收件箱/待办/思路）、收工整理与日报预览（impl App）
              ├─ tray.rs ───── Win32 托盘图标、右键菜单、隐藏消息窗口（独立线程）
              ├─ hotkey.rs ── 全局快捷键 Ctrl+Shift+Space：独立消息线程 + 前台巩固定时器
              ├─ autostart.rs ─ 开机自启：直调 advapi32 读写 HKCU Run 值
              ├─ assets.rs ─── 内置 logo RGBA / 窗口图标
              ├─ clock.rs ──── 本地时间、MM-DD / YYYY-MM-DD HH:MM / 时间戳
              ├─ diff.rs ───── 历史版本的行级差异（LCS 风格）
              └─ single_instance.rs ─ 命名互斥体，重复启动时唤起已有窗口
```

| 模块 | 是否依赖 egui | 职责 |
| --- | --- | --- |
| `markdown.rs` | 否 | `parse_blocks` 保守块解析；`find_matches` ASCII 大小写不敏感非重叠搜索；`paste_url_into` 网址粘贴；`apply_list_continuation` 列表续写；`format_selection` 编辑工具栏格式化（行前缀切换、多行编号、行内包裹/占位、链接）；字符/字节/行号换算 |
| `daily.rs` | 否 | 每日工作日志纯逻辑：按行解析 `- [x] HH:MM 文本` / `- [ ]` / `- `；追加、仅改状态或文字且保留其余行；按完成/跟进生成 Markdown 草稿与聊天用编号纯文本 |
| `workbench.rs` | 是 | 三栏（收件箱/今日待办/思路整理）面板与卡片、悬停转换按钮、日期翻页、收工整理对话框与纯文本预览；调用 `daily` 和 `Storage`，不直接拼文件路径 |
| `storage.rs` | 否 | `Storage`：笔记列表、读取、创建、原子保存、历史、重命名、回收站、设置、星标（`pins.json`）；`Settings` 持久化与夹紧 |
| `clock.rs` | 否 | 本地时区换算与时间格式化，免去 chrono 依赖 |
| `diff.rs` | 否 | 历史对比计算 |
| `tray.rs` | 否（Win32 FFI） | 托盘图标与消息循环 |
| `hotkey.rs` | 否（Win32 FFI） | 全局快捷键：独立线程 `RegisterHotKey` + `GetMessageW` 消息循环；命中后由该线程直接 `FindWindowW` + `AttachThreadInput` + `SetForegroundWindow` 把主窗口提到前台（UI 线程可能完全空闲，不能指望它响应），再 `bump_trigger()` 用原子序号通知 UI 聚焦正文。呼出后 `FOCUS_HOLD`（3.5 秒）内用 `SetTimer` 每 120ms 巩固一次前台，避开系统约 1.6 秒的焦点回授；`release_focus_hold()` 让 UI 在用户点走时提前结束。`ZHIQIAN_NO_HOTKEY=1` 可关闭 |
| `autostart.rs` | 否（Win32 FFI） | 开机自启：`is_enabled` / `set_enabled` 直调 `RegOpenKeyExW` / `RegSetValueExW` / `RegDeleteValueW`，只写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 的 `Zhiqian` 值；不拉起 `reg.exe`。测试用 `ZHIQIAN_TEST_RUN_KEY` 指向隔离测试键 |
| `assets.rs` | 是（仅 `IconData`/`ColorImage` 类型） | 内置 RGBA 资源与颜色图像构造 |
| `main.rs` | 是 | 主题、字体、Markdown 排版与绘制、所有界面与交互、自动保存与冲突流程、对话框、查找、回收站页面、启动入口 |

## 2. 数据模型与磁盘布局

```
<笔记目录>/                       默认 %USERPROFILE%\Documents\纸签笔记
├── <标题>.md                     每篇便签一个 UTF-8 Markdown 文件
├── 工作日报/
│   └── YYYY-MM-DD 工作日报.md    收工整理生成的普通便签（重复生成自动加序号）
└── .zhiqian/
    ├── settings.json             Settings
    ├── pins.json                 星标收藏：相对路径数组（[]，不改动 .md）
    ├── initialized               初始化为 v2 的标记
    ├── inbox.md                  收件箱（长期积压，不显示在普通便签列表）
    ├── daily/YYYY-MM-DD.md       当天的今日待办（日报只读这里）
    ├── thoughts/YYYY-MM-DD.md    当天的思路整理（不进日报）
    ├── history/<rel>.d/<ts>.md  保存前对旧内容的快照，最多 HISTORY_LIMIT=20 份
    └── trash/<id>/
        ├── meta.json            TrashMeta { original_rel, file_name, deleted_at }
        └── <file_name>          被删便签本体
```

- 笔记路径支持根目录与旧版子目录（兼容迁移），`safe_path` 拒绝任何路径穿越。
- 文件写入使用**同目录临时文件 + 原子替换**（`atomic_write`），保留上一版本到历史。
- `Settings`：

```json
{
  "theme": 0,
  "font_size": 1,
  "line_height": 1,
  "content_width": 1,
  "show_shortcuts": true,
  "minimize_to_tray": false,
  "close_to_tray": false,
  "paper_tear": true,
  "quick_hotkey": true,
  "paper_lines": false,
  "hotkey_combo": "Ctrl+Shift+Space",
  "summon_to_today": true
}
```

`#[serde(default)]` 保证旧文件缺字段时取默认值；`sanitize()` 把所有索引夹在合法范围
（`theme` 0..5，其余三档 0..2）。三档对应常量：`FONT_SIZE_CHOICES = [14.0, 16.0, 18.5]`、
`LINE_HEIGHT_CHOICES = [1.65, 1.95, 2.3]`、`CONTENT_WIDTH_CHOICES = [Some(560), Some(720), None]`。

## 3. 保存、冲突与历史

```
用户输入 → content 变更 → mark_dirty() → dirty_since = Some(now)
                                   │
每次 update()：dirty 且无冲突 ── 450 ms（失败后 2 s）→ flush_current()
                                   │
        storage.check_external(rel, baseline) 与上次读取的磁盘签名比较
          ├─ 无变化 → save_note 原子写入 + 旧内容写入历史 → dirty 清除
          ├─ 磁盘被外部修改（或删除）→ 进入 Conflict 对话框，暂停自动保存
          └─ 写入失败 → 保留 dirty，记录 last_error，2 s 后重试
```

冲突对话框提供三种处理：**保留我的草稿**（先把磁盘版本存为历史再覆盖）、**采用磁盘版本**
（丢弃草稿）、**另存副本**（不覆盖任何一方）。关闭窗口 / 托盘退出 / 删除 / 切换便签前都会先
`flush_current()`；保存失败或存在冲突时取消关闭并提示。

## 4. 编辑视图的排版不变量

`md_galley` 把 Markdown 排成 egui 的 `LayoutJob`，再交给 `TextEdit` 作为 layouter。关键约束：

> **编辑模式下，galley 文本与源文本必须逐字节一致。**

因此所有标记（`# `、`**`、`` ` ``、`[文字](url)` 的括号与 URL、待办前缀 `- [ ] `、`---`）
都仍然写入 job，只是通过颜色（变暗 / 透明）和字号隐藏起来。这样 egui 的光标、选区、撤销、
IME 全部直接工作在原始 `.md` 文本上，不需要维护“显示文本 ↔ 源文本”的映射。

装饰层在 `TextEdit::show` 之后单独绘制：

- 待办方框：用 `galley.pos_from_cursor(CCursor::new(line_start_char + 6))` 找出隐藏前缀
  的宽度，把方框画在前缀区域中央；点击通过 `ui.interact` 叠加，再调用
  `toggle_task_in_content` 改源文本。
- 分隔线 `---`：同法定位该行中心画横线。
- 文内查找：`highlight_job` 在 job 完成后按字节区间拆分 `LayoutSection` 给匹配加背景；
  跳转时用 `galley.pos_from_cursor` 取目标行矩形并 `ui.scroll_to_rect` 居中。
- 输入法组的文本（例如带声调拼音）也会进入 `TextEdit`，展开后的全文在 `content` 中，
  因此同样遵循源文本坐标。

阅读视图使用同一套 `push_inline`，但 `compact_links = true`：丢弃标记只保留可见内容，
然后由 `paint_read_blocks` 对 `markdown::parse_blocks` 的结果逐块排版（表头加粗无底色、
斑马行、代码块圆角底色、引用左侧色条）。

## 5. 编辑小便利的实现

- **列表续写**：`TextEdit` 在按 Enter 后插入一个 `\n`。当帧比较 `now.len() == prev.len() + 1`
  且删去光标前那个换行后与 `prev` 完全一致，说明是纯换行插入；再调用
  `markdown::apply_list_continuation(now, cursor_char)`：任务行续 `- [ ] `、任务完成状态续
  未勾选、无序列表重复标记、有序列表数字 +1；若当前项内容为空则去掉上一行标记退出列表。
  随后用 `TextEdit::load_state / store_state` 把光标设到新标记末尾。
- **网址粘贴**：在 `render_stage` 渲染编辑器之前拦截 `Event::Paste`。若剪贴板是单个
  `http(s)` 网址，用 `editor_sel`（每帧由 `TextEditOutput.cursor_range` 更新，字符索引）
  调用 `markdown::paste_url_into` 改写 `content`，从 `events` 中移除该粘贴事件，并写回
  选区（无选区时选中“链接文字”）。不满足条件则放行给 `TextEdit` 默认粘贴。
- **文内查找**：`render_find` 是非模态 `Area`，不阻塞编辑器输入；`find_index` 在
  `find_step` 中循环取模；`find_pending_scroll` 触发下一帧在编辑/阅读视图里滚动到匹配行。

- **编辑工具栏**：`render_stage` 在编辑视图（非阅读）标题分隔线下渲染 `MD_TOOLBAR` 一排按钮，
  点击后以 `editor_sel`（无选区时默认文末）调用 `markdown::format_selection(content, sel, action)`；
  返回的新文本与新选区写回 `content`、`title_buf`（`display_title`）、`TextEdit::load_state /
  store_state` 的 `CCursorRange`，并 `request_focus("editor_body")`，随后 `mark_dirty()` 走原有
  防抖自动保存。块级动作（待办/标题/引用/列表/编号）按行分析缩进、引用链与块标记：
  全部已是目标标记则取消，否则替换旧标记；行内动作无选区时插入占位文字并选中，方便直接打字替换。
  `paste_url_into` 会跳过位于已有链接网址括号内的选区，交由 `TextEdit` 普通粘贴替换网址。

## 6. 回收站

- 删除：`delete_note` 把文件移动（同盘 rename）到 `.zhiqian/trash/<id>/` 并写 `meta.json`，
  id 为时间戳 + 自增序号；`TrashEntry` 包含 `display_name / original_rel / deleted_at / size`。
- 界面：`render_trash` 列出条目，支持恢复、彻底删除、清空；危险操作需要 4 秒内二次点击确认。
- 自动清理：`Storage::initialize` 每次启动调用 `purge_trash_older_than(30)`；同时保留
  `purge_trash_before(cutoff_ms)` 供后续定时任务使用。
- 仍保留 8 秒撤销条 `undo_delete`；若该条目已在回收站页被恢复或彻底删除，撤销条同步清空。
- 恢复遵循 `safe_path`：原位置被占用或无效时返回错误并在页面上显示，不覆盖现有文件。

## 7. 托盘与窗口生命周期

- `tray::spawn()` 在 `main()` 中、创建主窗口前启动一个名为 `zhiqian-tray` 的线程。
- 线程注册类 `ZhiqianTrayWindowV1`，创建隐藏窗口，用 `Shell_NotifyIconW(NIM_ADD)` 添加图标；
  `TaskbarCreated` 消息到达时重新添加（explorer 重启）。
- 图标通过 `icon_from_rgba(48, ICON_RGBA)` 在运行时由裸 RGBA 构造 `HICON`（`CreateIconIndirect`），
  不依赖资源节；`build.rs` 只负责把 `app.ico` 嵌进 exe 供资源管理器/快捷方式显示。
- 菜单命令与 UI 线程通过原子标志交接：`NEW_NOTE`、`QUIT`。UI 线程每帧轮询
  `take_quit_request()` / `take_new_note_request()`；退出调用 `try_close`（保存后发送
  `ViewportCommand::Close` 并置 `force_close = true`），因此不会被“关闭时最小化到托盘”拦截。
- 关闭行为：
  - 点击自绘 × / Alt+F4：若 `close_to_tray` 为真，保存成功后 `CancelClose + Visible(false)`；
  - 最小化按钮：若 `minimize_to_tray` 为真，`Visible(false)`，否则系统最小化；
  - 托盘“退出纸签”/ 托盘“新建便签”：分别触发保存后退出、保存后新建。
- 窗口 `ViewportBuilder` 设置无边框、`with_icon(assets::icon_data())`（由 256×256 裸 RGBA 构造），
  标题固定为“纸签”，托盘线程用 `FindWindowW("纸签")` 恢复窗口。

- 图层约定（踩过的坑）：主界面 `CentralPanel` 在 Background 层；侧栏底部的查找条、撤销条与模态遮罩在
  Middle 层；自绘标题栏与所有对话框（设置 / 回收站 / 历史 / 重命名 / 冲突）在 Foreground 层。
  egui 在 `Area` 被点击时会把它提到**所在 order 的顶部**（`areas.move_to_top`），所以遮罩必须与对话框分属不同层：
  同层时点到对话框外侧的遮罩，遮罩就会翻到对话框上面，把对话框盖暗并吞掉全部点击，表现为“打开后卡住”。

## 7.5 主题、星标与撕纸动效（v0.3.0）

- **木质手帐主题**（`THEMES[5]`，`Theme.wood = true`）：`paint_wood()` 用 `Shape::line` 画起伏长纹、
  细纹与同心椭圆木节，铺在背景层与侧栏；`paint_handbook_card()` 画米色纸（`HANDBOOK_PAPER`
  三档轮换）、左侧打孔线圈与多层投影；`paint_paper()` 在该主题下跳过胶带/折角，改为纸面顶部
  一排打孔 + 线圈环；搜索框改为胶囊（`CornerRadius::same(16)`）+ painter 画放大镜。
- **星标**：`App.pins`（`Vec<String>`，顺序即置顶顺序）持久化到 `.zhiqian/pins.json`；
  `note_list_order()` 负责排序（星标按 `pins` 下标，其余按 `updated_at` 倒序）；`toggle_pin()`
  新收藏 `insert(0)` 并清理失效路径；`apply_renamed_note()` 同步改名；`request_delete` 只删不存在的路径。
- **撕纸动效**：`request_delete(path)` 在开启 `paper_tear` 且能从 `App.card_rects`（每帧侧栏渲染时
  记录）拿到卡片位置时，只写入 `App.tear = Some(TearAnim { path, started, rect, seed, paper })`，
  **不立即删除**；该卡片在列表中占位留空，其余卡片仍正常绘制；列表画完后调用 `paint_tear()` 叠在
  上层：0–10% 上浮、10–50% 锯齿裂口自上而下（固定折线 + 提拉抖动）、44–100% 上片绕左上角逆时针
  飘走、下片绕右下角顺时针坠落并淡出，字迹示意线随所在纸片一起变换。`update()` 中
  `elapsed >= TEAR_MS (620ms)` 时调用 `finish_tear()` → `delete_now()` 走原来的删除/撤销流程；
  动效期间 `request_repaint_after(16ms)`。关闭开关或拿不到卡片位置（如列表被搜索过滤）时直接删除。
- **头部 `⋯` 菜单**：`App.more_open` + `Area("note_more_menu")`（Foreground，按按钮 rect 右下对齐），
  菜单项“历史版本”“星标收藏/取消星标”；`⋯` 三点由 painter 绘制避免缺字；点击外部或 `Esc` 关闭。

## 7.6 全局快捷键呼出（v0.4.0）

需求是“在任何程序里按一下就回来写字”，所以不做独立小窗，直接复用主界面。

**为什么必须由热键线程自己提窗口。** 窗口隐藏到托盘后 winit 只在 `WM_PAINT` 派发重绘事件，
UI 线程可能完全没有消息在跑。此时若只发一个原子标志让 UI 去提窗口，就得先等它醒过来。
因此 `WM_HOTKEY` 命中后就在热键线程里完成 `FindWindowW`（标题精确匹配 `纸签`，
排除托盘那个无标题隐藏窗口）、`IsIconic` 时先 `SW_RESTORE`、`AttachThreadInput` 到前台线程后
`BringWindowToTop` + `SetForegroundWindow` + `SetActiveWindow`，再解锁线程输入队列。

**焦点回授。** 实测 `SetForegroundWindow` 成功后约 1.6 秒，系统会把前台交还给“本该在前台”的
那个程序。用户这 1.6 秒内若已开始打字，输入就会跑到别的窗口里。对策是呼出后开 3.5 秒的
`FOCUS_HOLD`：热键线程用 `SetTimer(120ms)` 周期性检查，只有“窗口可见但已不是前台”时才再提一次。
用户主动点走（UI 侧检测到失焦且有鼠标按下）会提前 `release_focus_hold()`，不长期霸占前台。
别人新建对话时自己抢焦点属正常行为，不与之对抗。

**UI 侧的收尾。** `App::update` 比对 `hotkey::trigger_seq()`，序号变化说明刚被呼出：
关掉设置 / 回收站 / 历史 / 查找 / `⋯` 菜单。v0.6 起默认（`summon_to_today = true`）进入今日工作台并聚焦
速记框；关闭该设置时保留旧路径：从阅读态切回编辑态、请求 `editor_body` 焦点，目录为空则先建一张
“未命名便签”。版本冲突弹窗是唯一例外——那需要人明确选择，呼出不代劳。
托盘菜单「快速记录」复用同一条路径（托盘线程负责恢复窗口，再置 `QUICK_CAPTURE` 标志）。

## 7.7 三栏工作台与收工整理（v0.7）

- **三个 Markdown 文件，三个语义**：收件箱 `.zhiqian/inbox.md`（长期积压）、今日待办
  `.zhiqian/daily/YYYY-MM-DD.md`（每天一份）、思路整理 `.zhiqian/thoughts/YYYY-MM-DD.md`（每天一份）。
  三者都不被 `list_notes` 收录，不会每天多出一张便签卡；用任意编辑器打开即可阅读。
- **条目格式**：`- [ ] HH:MM 文本`（待办）、`- [x] HH:MM 文本`（完成）、`- HH:MM 文本`（普通一行）。
  `daily.rs` 的 `parse_items / append_item / set_item_done / set_item_text / take_item` 只改命中的那一行，
  标题、空行与其余条目逐字保留。
- **写盘顺序**：所有修改都是「先原子写盘、成功后再改内存」。跨栏移动是两段写：先追加到目标栏，成功后再从
  源栏删除；第二段失败时条目同时存在两栏（可人工删掉一份），而不是丢失。`App.today_deleted` 保留被删行，
  6 秒内可原位撤销。
- **速记路由**：`split_capture_prefix` 识别 `#t/#todo` → 今日待办、`#n/#note` → 思路整理、其余 → 收件箱；
  时间取本地 `HH:MM`。
- **三栏界面**：三栏用**显式矩形**摆放（`child.new_child(UiBuilder::max_rect)`），不用 `horizontal_top`——
  后者遇到右对齐子 UI 会把后续列排到窗口外，并让兄弟列可用宽度变成 0。列高按纸张剩余高度算
  （`content_rect.bottom() - cursor`），而不是读子 UI 的 `available_height`（会被裁切）。
  卡片显式设置宽度，因为关闭 auto_shrink 的 `ScrollArea` 会保留原始宽度。
- **今天的定义**：`sync_today_rollover()` 每帧比对系统日期；`today_following` 为 true 时跨午夜自动载入新一天，
  手动翻到历史日期时为 false，避免打断补记。`enter_today()` 始终回到真实今天。
  未勾选的历史待办不会自动搬进今天，需要手动翻回或退回收件箱。
- **收工整理**：`render_review` 只读今日待办：勾选的进「今日完成」，未勾的进「待跟进 / 明日计划」；
  收件箱与思路整理不进日报。「复制日报」调 `ctx.copy_text`；「保存为便签」调
  `Storage::create_note("工作日报", ...)`，同名自动加序号，不覆盖旧稿。
- **排版跟随**：工作台与收工整理的字号、行距换算自 `Settings::font_px / line_mul`，与编辑器保持一致。
- **呼出**：全局快捷键/托盘快速记录先关掉挡路浮层；`Settings::summon_to_today` 为 true（默认、旧配置缺字段也如此）
  时走 `enter_today(true)` 让焦点落在速记框；false 时保留 v0.4 的“回到当前便签正文”路径。

## 8. 安装包与卸载

```
rust-app/build-release.ps1    → 纸签.exe（release，内嵌 app.ico）
tools/build-installer.ps1     → IExpress SED → 纸签安装包.exe（自解压，内嵌 install.cmd/install.ps1/uninstall.ps1/zhiqian.exe）
         │ 双击 /Q
         ▼
install.cmd → powershell -File install.ps1
   ├─ 检测正在运行的纸签（请用户先从托盘退出）
   ├─ 复制到 %LOCALAPPDATA%\Programs\Zhiqian\{Zhiqian.exe, uninstall.ps1}
   ├─ 桌面 / 开始菜单快捷方式（WScript.Shell）
   ├─ HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Zhiqian（应用和功能）
   └─ 启动纸签
uninstall.ps1：确认 → 尝试优雅关闭 → 删除快捷方式与卸载项 → 删除程序目录（不动笔记）
```

选择 IExpress + 脚本而不是 MSI/NSIS 的原因：Windows 自带、零额外构建依赖、无需管理员权限。
安装脚本支持环境变量覆盖路径（`ZHIQIAN_INSTALL_DIR`、`ZHIQIAN_DESKTOP_DIR`、
`ZHIQIAN_STARTMENU_DIR`、`ZHIQIAN_NO_LAUNCH`、`ZHIQIAN_NO_REGISTRY`）以便自动化测试。

## 9. 已知取舍

- 阅读视图的链接只做样式展示，不调用系统浏览器（保持零外部动作；可后续按需添加）。
- 表格超宽时会按比例压缩列宽并换行，不提供横向滚动。
- 图标资源以裸 RGBA 形式提交（`assets/icon_*.rgba`），便于无依赖运行时加载；`app.ico` 与
  `logo.png` 同目录保存。完整生成脚本是 `tools/make_icons.py`。
- 设置对话框内容较长时使用内部滚动，窗口高度上限随屏幕高度收缩。
