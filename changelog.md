# v1.2.0

TUI 新增可编辑的项目配置表单，Shell 和任务接入使用独立的全屏页面，native 项目也可以在还原时准备 `.venv`。[查看本次 17 个功能与修复提交](https://github.com/Xionghaizi001/ROS-Project-Manager/compare/v1.1.1...0330eafe17e04b1214d099f88c8c65c8d6986f22)

## 新功能与改进

- TUI 的「设置」页更名为「配置」，按表单展示 `rospm.toml`，可编辑项目名称、ROS 发行版和底包、可选 apt / pip 组件等字段。可选组件用逗号分隔，含逗号的版本约束可用单引号包裹，例如 `'numpy>=1.26,<2'`。保存前校验整个清单。
- 在「配置 → 环境变量」中输入 `NAME=value` 新建变量，只输入 `NAME` 时值为空。编辑已有变量时按 `Ctrl+D` 并确认即可删除。
- 项目清单缺失或损坏时，可在 TUI 确认重建，损坏的原文件会备份。打开项目时会显示加载提示。项目列表也会检查 `PATH` 上的 Conda，可将匹配项目名称的已有环境写入清单。
- TUI 通过系统的图形 askpass 请求 sudo 授权，授权和系统步骤在后台处理，期间可继续浏览和查看日志。无图形会话时可执行已获免密码授权的步骤。
- 构建、环境准备和依赖安装等请求提交后直接进入进程管理。接入任务或打开 Shell 时使用独立全屏页面。Shell 可用 `Ctrl+]` 或 `rospm background` 收起，也可从进程管理接回。进程管理会显示 Bash 会话最近执行的命令，记录保留到 TUI 退出。
- native 项目可通过 `build.venv = true` 在 `rospm apply` 时复用或创建清单同级的 `.venv`。`init --from-env` 会记录检测到的有效项目 venv。`apply --locked` 创建环境时需要平台锁中记录 `python3-venv`，或主机已安装该包。
- `rospm completions <shell>` 可为 Bash、Zsh、Fish、PowerShell 和 Elvish 生成补全脚本。帮助中的命令列表按字母顺序排列。

## 问题修复

- 修复退出 TUI 时正在执行的系统步骤被中断，以及未打开项目时全局 Conda 任务状态停止更新的问题。
- 修复进程管理的「结束」操作。Run 或 Shell 会话先收到 `SIGTERM`，两秒后仍未退出的进程会被清理。
- 修复重新接入 Shell 时终端线框字符丢失的问题。

## 升级

按架构选择 `rospm_1.2.0.x86`（x86_64）或 `rospm_1.2.0.arm64`（aarch64），替换原有可执行文件。清单与锁文件继续使用 schema v1。升级前可检查现有 `dependencies.apt` 和 `dependencies.pip`，新版会校验包名和依赖格式。[使用文档](https://github.com/Xionghaizi001/ROS-Project-Manager/blob/v1.2.0/README.md)

---

## English

The TUI adds an editable project configuration form and dedicated full-screen views for shell sessions and attached tasks. Native projects can also prepare a `.venv` during restore. [View the 17 feature and fix commits](https://github.com/Xionghaizi001/ROS-Project-Manager/compare/v1.1.1...0330eafe17e04b1214d099f88c8c65c8d6986f22)

### New features and improvements

- The TUI Settings page is now Config. It shows `rospm.toml` as a form and lets you edit the project name, ROS distribution and base package, optional apt and pip components, and other supported fields. Use commas to separate optional components and single quotes around constraints that contain commas, such as `'numpy>=1.26,<2'`. The TUI validates the full manifest before saving.
- Under Config → Environment Variables, enter `NAME=value` to add a variable. Enter `NAME` by itself to set an empty value. While editing an existing variable, press `Ctrl+D` and confirm to delete it.
- Recreate a missing or damaged project manifest from the TUI after confirming. Damaged originals are backed up. The TUI shows a loading message when opening a project. The project list also checks Conda on `PATH` and lets you use an existing environment whose name matches the project.
- The TUI uses the system's graphical askpass helper for sudo prompts. Authorization and system steps run in the background so you can browse and view logs. Passwordless sudo steps are available without a graphical session.
- Build, environment setup, and dependency installation requests open Process Manager after submission. Attached tasks and shell sessions use dedicated full-screen views. Press `Ctrl+]` or run `rospm background` to hide the shell, then resume it from Process Manager. Process Manager shows the last command run in the Bash session and keeps it until the TUI exits.
- Native projects can set `build.venv = true` to reuse or create a `.venv` next to the manifest during `rospm apply`. `init --from-env` records a valid project venv when it detects one. To create the environment with `apply --locked`, `python3-venv` must be included in the platform lock or already installed on the host.
- `rospm completions <shell>` generates completion scripts for Bash, Zsh, Fish, PowerShell, and Elvish. Help lists commands in alphabetical order.

### Bug fixes

- Fixed interruptions to active system steps on TUI exit and stale global Conda task status when no project is open.
- Fixed Terminate in Process Manager. Run and shell sessions receive `SIGTERM` first, and processes still running two seconds later are cleaned up.
- Fixed missing box-drawing characters when reattaching to a shell.

### Upgrading

Replace your executable with `rospm_1.2.0.x86` for x86_64 or `rospm_1.2.0.arm64` for aarch64. Manifests and lockfiles continue to use schema v1. Review existing `dependencies.apt` and `dependencies.pip` entries before upgrading, as this version validates package names and dependency formats. [Usage documentation](https://github.com/Xionghaizi001/ROS-Project-Manager/blob/v1.2.0/README.md)
