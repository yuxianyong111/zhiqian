# 贡献指南

感谢你愿意改进纸签！这是一个本地优先的小工具，**数据安全**与**界面克制**是两条底线。

## 开始之前

- 阅读 [架构说明](docs/ARCHITECTURE.md) 与 [开发指南](docs/DEVELOPMENT.md)。
- 使用 Windows 10/11 + Rust 工具链（edition 2021）。依赖已锁定在 `rust-app/Cargo.lock`。
- 提交信息、分支命名尽量清晰；一个 Pull Request 只做一件事。

## 本地开发

```powershell
# 运行全部单元测试
cd rust-app
cargo test

# 构建并替换根目录的 纸签.exe
powershell -ExecutionPolicy Bypass -File ..\rust-app\build-release.ps1 -Test -Install

# 重新打安装包
powershell -ExecutionPolicy Bypass -File ..\tools\build-installer.ps1 -SkipBuild
```

如果项目路径包含中文且 `cargo` 链接报错，请使用 `build-release.ps1`（它会自动设置纯英文
`CARGO_TARGET_DIR`）。也可以手动：

```powershell
$env:CARGO_TARGET_DIR = "$env:TEMP\zhiqian-target"
cargo build --release --offline
```

## 编码约定

- 不轻易新增第三方依赖：存储、图标生成、安装器都尽量用标准库与 Windows 自带组件完成。
- **保存路径永不丢字**：任何改动都不得绕过原子写入、外部修改检测或冲突对话框。
- 回收站与卸载流程不得触碰回收站目录与笔记目录以外的文件；卸载不得删除笔记。
- Markdown 编辑视图的 `md_galley` 必须保持 **galley 文本与源文本逐字节一致**（标记字符只能变暗或透明，不能丢弃），否则光标与选区会错位；阅读视图才可以丢掉标记。改 `push_inline` / `md_galley` 时请务必保持这一不变量。
- 阅读视图的解析保持保守：无法识别的行退化为普通段落，不静默丢内容。
- 界面追求简洁、专业报告感：**表头不加底色**；默认不整篇加粗；对话框按钮层级统一（主操作用 `primary_button`，次操作用 `ghost_button`）。
- 新增设置项时：在 `Settings` 加 `#[serde(default)]` 字段、在 `sanitize()` 夹紧、补一个持久化测试，并在 `render_settings` 提供开关/选项。
- 新增界面文案使用中文；代码注释可中英文，但请解释“为什么”而不是复述代码。

## 测试要求

- `cargo test --offline` 必须全部通过（当前 95 个测试）。
- 修复 bug 请附带能复现问题的单元测试。
- 涉及界面/托盘/安装包的改动，请按 `docs/DEVELOPMENT.md` 的“冒烟验证”一节启动隔离实例并截图检查（`ZHIQIAN_TEST_VIEW` 可直接打开设置 / 回收站 / 阅读视图 / 查找条）。

## 提交 Pull Request

1. 从 `main` 切出分支，例如 `feat/trash-search`、`fix/table-layout`。
2. 确保 `cargo test --offline` 通过，`cargo check` 无新增错误（警告尽量清零）。
3. 更新 `CHANGELOG.md` 的“未发布”或对应版本小节；用户可见的变化更新 `README.md`。
4. 如果改动涉及二进制产物或文档截图，重新生成并提交 `assets/screenshots/` 下的截图。
5. 在 PR 描述中说明：改了什么、为什么、如何验证、是否影响数据安全。

## 报告问题

使用仓库的 Issue 模板，请附上：

- Windows 版本与缩放比例（如 125% / 150%）；
- 纸签版本（见 `rust-app/Cargo.toml` 或 Release 页面）；
- 复现步骤与期望结果；
- 相关便签内容（可脱敏）或错误提示；如涉及数据损坏，请先备份 `文档\纸签笔记` 目录。

## 许可证

贡献的代码默认以 [MIT](LICENSE) 许可证发布。
