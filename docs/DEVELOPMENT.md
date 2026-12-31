# 开发与发布指南

本文面向在本机修改、测试、打包与发布纸签的开发者。开始之前请先读
[架构说明](ARCHITECTURE.md)。

## 1. 环境要求

| 项目 | 要求 |
| --- | --- |
| 系统 | Windows 10 / 11（x64） |
| Rust | stable，edition 2021（开发时使用 1.100.1，`x86_64-pc-windows-gnu` 或 MSVC 工具链均可） |
| 依赖 | 仅 `Cargo.lock` 锁定的 crate（eframe/egui 0.32、serde、serde_json）；无系统第三方依赖 |
| 图标生成（可选） | Python 3.9+（`tools/make_icons.py` 只用标准库） |
| 安装包 | Windows 自带 `iexpress.exe`；PowerShell 5.1+ |

> 本机开发时使用 `x86_64-pc-windows-gnu` 工具链：若 `cargo` 报链接失败，通常是缺少
> `dlltool.exe`/`windres.exe` 或项目路径含中文。`build-release.ps1` 会自动把 `CARGO_TARGET_DIR`
> 指到 `%TEMP%\zhiqian-target` 并把常见 binutils 目录加入 `PATH`。

## 2. 常用命令

```powershell
# 运行全部单元测试（95 个）
cd rust-app
cargo test --offline

# 快速编译检查（含测试代码）
cargo check --offline --tests

# release 构建 + 测试 + 覆盖根目录 纸签.exe
powershell -ExecutionPolicy Bypass -File rust-app\build-release.ps1 -Test -Install

# 仅打安装包（复用根目录最新的 纸签.exe）
powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1 -SkipBuild

# 从头构建并打安装包
powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1 -Test
```

如果 PowerShell 执行策略拦截脚本，可以显式绕过：

```powershell
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass
```

## 3. 目录速查

- `rust-app/src/main.rs`：界面、主题、字体、`render_*` 方法、`App::update`、启动入口与 `app_tests` 集成测试。
- `rust-app/src/daily.rs`：工作日志解析、状态改写、日报 Markdown / 纯文本生成（纯函数测试）。
- `rust-app/src/workbench.rs`：今日工作台与收工整理界面；速记、状态持久化、日报生成的 App 级逻辑。
- `rust-app/src/storage.rs`：`Storage` API、`Settings`、所有文件格式与存储测试。
- `rust-app/src/markdown.rs`：纯函数 Markdown 逻辑与测试，修改时不需要启动界面。
- `rust-app/src/tray.rs`：Win32 托盘（FFI 结构体布局有单测保护，见 `notify_icon_data_matches_win64_layout`）。
- `rust-app/src/assets.rs` + `rust-app/assets/`：内置图标。
- `rust-app/packaging/`：`install.cmd` → `install.ps1`，以及 `uninstall.ps1`。
- `tools/make_icons.py`、`tools/build-installer.ps1`。

## 4. 图标生成

```powershell
python tools\make_icons.py --source "<设计稿.png>"
```

要求源图为正方形 PNG、边长 ≥ 512 且能被 256 整除（当前设计稿为 1536×1536）。脚本会生成：

- `rust-app/assets/icon_256.rgba`、`icon_48.rgba`、`icon_32.rgba`（裸 RGBA，编译时 `include_bytes!`）
- `rust-app/assets/app.ico`（16/32/48/64 为 32 位 BMP，256 为 PNG 内嵌）
- `assets/logo.png`（512×512，供 README / 文档使用）

## 5. 冒烟验证（无干扰截图）

程序支持一组只影响启动状态的环境变量，便于自动化/人工检查界面：

| 环境变量 | 作用 |
| --- | --- |
| `ZHIQIAN_TEST_INSTANCE=<后缀>` | 使用独立的单实例互斥锁，避免和正在使用的纸签冲突 |
| `ZHIQIAN_TEST_THEME=0..4` | 强制启动主题，且不主动抢焦点 |
| `ZHIQIAN_TEST_VIEW=read\|settings\|trash\|find\|rename` | 启动时直接打开阅读视图 / 设置 / 回收站 / 查找条 / 重命名 |
| `ZHIQIAN_TEST_QUERY=<文本>` | 配合 `find` 指定初始查找词 |
| `ZHIQIAN_TRAY_LOG=<文件>` | 把托盘线程日志（spawn / icon added）写入文件，用于确认托盘图标创建成功 |
| `ZHIQIAN_INSTALL_DIR` / `ZHIQIAN_DESKTOP_DIR` / `ZHIQIAN_STARTMENU_DIR` | 安装/卸载脚本的路径覆盖（沙箱测试） |
| `ZHIQIAN_NO_LAUNCH=1` / `ZHIQIAN_NO_REGISTRY=1` | 安装脚本不启动程序 / 不写卸载登记（沙箱测试） |

示例（隔离用户目录，避免读写真实笔记）：

```powershell
$prof = "$env:TEMP\zhiqian-smoke"
$env:USERPROFILE = $prof
$env:ZHIQIAN_TEST_INSTANCE = "smoke"
$env:ZHIQIAN_TEST_THEME = "0"
$env:ZHIQIAN_TEST_VIEW = "read"
$env:ZHIQIAN_TRAY_LOG = "$env:TEMP\zhiqian-tray.log"
.\纸签.exe
```

检查项建议：

- 主界面：编辑视图待办框、引用、代码块与底栏状态；底栏干净时只显示快捷键提示（可在设置关闭）。
- 阅读视图：表格列对齐且表头无底色、代码块语言标签、引用色条、首个 H1 不与标题栏重复。
- 设置：切换字号/行距/宽度后立即生效，重启仍保持；三个开关状态正确。
- 回收站：准备 `.zhiqian/trash/<id>/{meta.json, xxx.md}` 后可看到恢复 / 彻底删除 / 清空 / 二段确认。
- 托盘：`ZHIQIAN_TRAY_LOG` 中出现 `icon added`；右键菜单可打开/新建/退出。
- 安装包：见下一节。

## 6. 安装包构建与验证

### 6.1 构建流程

`tools/build-installer.ps1`：

1. 调用 `rust-app/build-release.ps1 -Install`（除非 `-SkipBuild`），确保根目录 `纸签.exe` 是最新 release。
2. 在纯英文暂存目录（`%PUBLIC%\zhiqian-installer-stage`）放入 `zhiqian.exe`、`install.cmd`、
   `install.ps1`、`uninstall.ps1`，生成 IExpress 的 SED 配置并调用 `iexpress.exe /N /Q`。
3. 把生成的 `ZhiqianSetup.exe` 复制为项目根目录 `纸签安装包.exe`。

注意：

- IExpress 的 SED 只接受 ANSI 路径，所以暂存目录必须是纯英文；产物名（中文）是在生成后再复制的。
- PowerShell 5.1 会把中文弯引号 `“ ”` 当作字符串定界符，脚本字符串里请使用「」或转义，不要用弯引号。
- `.ps1` 文件保存为 **UTF-8 with BOM**，否则 Windows PowerShell 5.1 会把中文读成乱码。
- `install.ps1` 与 `uninstall.ps1` 含中文，IExpress 解压与调用均不受影响。

### 6.2 沙箱验证（不污染真实桌面与注册表）

```powershell
$base = "$env:TEMP\zhiqian-inst-test"
$env:ZHIQIAN_INSTALL_DIR = "$base\app"
$env:ZHIQIAN_DESKTOP_DIR = "$base\desk"
$env:ZHIQIAN_STARTMENU_DIR = "$base\start"
$env:ZHIQIAN_NO_LAUNCH = "1"
$env:ZHIQIAN_NO_REGISTRY = "1"

Start-Process .\纸签安装包.exe -ArgumentList "/Q" -Wait
Get-ChildItem "$base\app"          # Zhiqian.exe、uninstall.ps1
Get-ChildItem "$base\desk"         # 纸签.lnk
Get-ChildItem "$base\start"        # 纸签.lnk、卸载纸签.lnk

# 卸载（-Force 跳过确认框，供自动化使用）
powershell -ExecutionPolicy Bypass -File "$base\app\uninstall.ps1" -Force
```

仅提取、不运行安装脚本：`.\纸签安装包.exe /Q /T:<纯英文目录> /C`。

### 6.3 正式安装行为

- 安装目录：`%LOCALAPPDATA%\Programs\Zhiqian`，无需管理员权限。
- 快捷方式：桌面 `纸签.lnk`、开始菜单 `纸签.lnk` 与 `卸载纸签.lnk`，图标取 `Zhiqian.exe,0`。
- 卸载登记：`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Zhiqian`。
- 安装/卸载都会先尝试关闭正在运行的纸签；卸载只删程序目录、快捷方式与卸载登记，**不触碰 `文档\纸签笔记`**。

### 6.4 代码签名建议（正式分发前）

安装包与 exe 目前未签名，SmartScreen 可能提示。正式发布前可购买/申请代码签名证书后用
`signtool sign /fd SHA256 /tr <时间戳服务器> /td SHA256 /f <证书> <文件>` 依次签名
`纸签.exe`、`纸签安装包.exe`（顺序：先签 exe，再打安装包，再签安装包）。签名步骤不纳入仓库脚本，
避免把证书/密码带入代码库。

## 7. 发布流程清单

1. 更新版本号：`rust-app/Cargo.toml` 的 `version`；同步 `rust-app/packaging/install.ps1` 中
   `DisplayVersion`、`tools/build-installer.ps1` 无需改版本但请确认产物名。
2. 更新 `CHANGELOG.md`（新版本小节）与 `README.md` 中受影响的说明与截图。
3. `cargo test --offline` 全部通过且无警告（`cargo check --offline --tests`）。
4. `powershell -ExecutionPolicy Bypass -File rust-app\build-release.ps1 -Test -Install`
5. `powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1 -SkipBuild`
6. 按第 5、6 节做冒烟验证；确认根目录 `纸签.exe` 与 `纸签安装包.exe` 时间戳为本次构建。
7. 提交并打标签：`git tag v0.2.0`、`git push origin main --tags`。推送标签后 GitHub Actions 的
   Release 工作流会自动测试、构建并上传 `纸签.exe` 与 `纸签安装包.exe` 到 Releases。
8. 如需手工上传到 Gitee / 其他平台：直接把两个产物作为 Release 附件，源码仓库保持不含二进制。

## 8. 持续集成（GitHub Actions）

- `.github/workflows/ci.yml`：每次 push / PR 在 `windows-latest` 上安装 MinGW（提供
  `windres`/`gcc` 以嵌入 exe 图标）、运行 `cargo test --locked`、`cargo build --release --locked`。
- `.github/workflows/release.yml`：推送 `v*` 标签时运行测试与打包脚本，创建 GitHub Release
  并附上 `纸签.exe` 与 `纸签安装包.exe`。

若托管平台不支持 Actions（例如 Gitee），按第 7 节在本地构建并手动上传产物即可，流程完全一致。

## 9. 排查常见问题

| 现象 | 处理 |
| --- | --- |
| `cargo` 链接失败（路径含中文 / 找不到 dlltool） | 用 `build-release.ps1`，或手动设置纯英文 `CARGO_TARGET_DIR` 并把 `dlltool.exe` 所在 bin 目录加入 `PATH` |
| 构建日志出现 `windres failed ... not embedded` | exe 资源图标未嵌入（功能不受影响，运行时窗口/托盘图标仍正常）。确认 `windres.exe` 与 `gcc.exe` 可用；只有 `windres` 没有 `gcc` 时 `build.rs` 会自动生成批处理预处理垫片 |
| 托盘日志无 `icon added` | 确认运行的是 Windows 且非测试进程；查看 `ZHIQIAN_TRAY_LOG` 内容；`notify_icon_data_matches_win64_layout` 测试可验证结构体布局 |
| 安装包双击无反应 | 安装脚本静默运行；确认端口安全软件未拦截，或手动运行 `.\纸签安装包.exe /Q /T:C:\temp\zi /C` 后执行 `install.cmd` 看报错 |
| 安装脚本报“正在运行” | 从托盘菜单退出纸签后再安装；调试时可设置 `ZHIQIAN_NO_LAUNCH=1` |
| 界面文字变成方块 | 系统中缺少雅黑/楷体等字体；应用会回退到内置字体，但中文显示依赖系统字体（Windows 默认自带雅黑、楷体、黑体） |
