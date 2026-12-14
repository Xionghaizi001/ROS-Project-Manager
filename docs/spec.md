# rospm 规格 — manifest / lock schema v1

> 状态：软件版本为 1.2.0，manifest / lock 继续使用已于 2026-10-25 冻结的 schema v1；字段全集、默认值、校验边界与测试基线见 [schema v1](schema-v1.md)。1.0 发布准备记录见 [Phase 4 启动清单](p4-release-preparation.md)。
> TUI 与 worker 架构决策见本文 [TUI 与任务生命周期](#tui-与任务生命周期)；阶段路线图见 [phases.md](phases.md)。

## 1. 文件与目录约定

```
<project>/
  rospm.toml          # 清单（意图）
  rospm.lock          # 锁文件（结果），由 `rospm lock` 生成，提交到版本库
  *.repos             # vcstool 源码清单，被 rospm.toml 引用
  pixi.toml           # 仅 provider = "pixi" 时存在，被 rospm.toml 引用
  pixi.lock           # 同上，由 pixi 生成
  .rospm/             # 工具缓存与生成物（不提交）
    plan/             # 最近一次 --dry-run / apply 的计划
    env.sh            # `rospm env` 生成的环境脚本
    docker/           # 生成的 Dockerfile 等
```

## 2. 清单 `rospm.toml`

### 2.1 完整示例

```toml
schema_version = 1

[project]
name = "my_robot"
description = "示例项目"
ros_distro = "jazzy"                       # humble | jazzy | rolling
platforms = ["linux-x86_64", "linux-aarch64"]

# ---------- 环境提供者（三选一，只能保留与 provider 对应的子表） ----------
[environment]
provider = "native"                        # native | pixi | docker

[environment.native]
ubuntu = "24.04"
ros_base = "ros-jazzy-ros-base"            # 底包：ros-base（精简）或 desktop（含 RViz / demos）；`rospm init --base` 可选

# provider = "pixi" 时改为：
# [environment.pixi]
# manifest = "pixi.toml"                   # 仅引用；pixi.lock 与之同目录

# provider = "docker" 时改为：
# [environment.docker]
# base_image = "ros:jazzy-ros-base"
# dockerfile = "docker/Dockerfile"         # 省略则由工具生成到 .rospm/docker/
# platforms = ["linux/amd64", "linux/arm64"] # buildx

# ---------- 可选的项目还原和验证设置 ----------
# [build]
# venv = true                            # native apply 时创建或复用项目 .venv，默认 false
# verify = ["ros2 pkg list"]               # apply --build 编译全部 workspace 后依次执行

# ---------- 可选的项目级 Conda 构建环境（native） ----------
# [build.conda]
# name = "robot-dev"                       # 已有环境名称；与 prefix 二选一
# prefix = ".conda/robot-dev"               # 或已有环境路径，相对于清单目录
# 或改用受管环境，不能与上面的 name / prefix 共存：
# [build.conda.managed]
# python = "3.12"
# channels = ["conda-forge"]
# environment_file = "config/environment.yml" # 可选，Conda 环境定义
# lock_file = "locks/conda-{platform}.lock"   # 可选，显式锁路径；默认 conda-{platform}.lock

# ---------- workspace 与叠加顺序 ----------
[workspaces.deps]
path = "deps_ws"
sources = "deps.repos"                     # vcstool 格式
underlays = []                             # 空 = 只叠在 ROS 底包之上

[workspaces.deps.colcon]
defaults = "colcon/deps.defaults.yaml"
mixins = ["release"]
build_args = ["--symlink-install"]

[workspaces.main]
path = "ws"
sources = "main.repos"
underlays = ["deps"]                       # 编译顺序由此推导

[workspaces.main.colcon]
mixins = ["release", "ccache"]
build_args = ["--symlink-install", "--event-handlers", "console_direct+"]

# ---------- 依赖 ----------
[dependencies]
apt = ["libfoo-dev"]                       # 项目开发者指定的额外 apt 包
pip = ["numpy>=1.26"]                      # 只作记录（决策 #6）

[dependencies.rosdep]
enabled = true
skip_keys = ["libopencv-dev"]
extra_sources = []                         # 额外 rosdep yaml 源

# ---------- 平台覆盖（决策：替换规则人工声明） ----------
[target.linux-aarch64.dependencies]
apt = ["libbar-arm-dev"]                   # 追加

[target.linux-aarch64.replace]
"nvidia-cuda-toolkit" = "cuda-toolkit-12-6"

[target.linux-aarch64.exclude]
apt = ["intel-mkl"]

# ---------- 环境变量 ----------
[env]
ROS_DOMAIN_ID = "42"
RMW_IMPLEMENTATION = "rmw_cyclonedds_cpp"
ROS_LOCALHOST_ONLY = "0"

# ---------- 编辑器 ----------
[editor]
vscode = true
clion = false
devcontainer = true                        # 复用 docker provider 的产物

# ---------- 导出 ----------
[export]
compression = "zstd"                       # none | gzip | zstd
sign = false
```

### 2.2 字段规则

| 表 | 必填 | 规则 |
|---|---|---|
| `schema_version` | 是 | 整数，当前为 1 |
| `project.ros_distro` | 是 | 枚举 |
| `project.platforms` | 是 | 至少一项；`lock` 按每个平台分别解析 |
| `environment.provider` | 是 | 只允许存在对应的 `environment.<provider>` 子表，多余子表报错 |
| `build.verify` | 否 | 字符串列表，每项为一条 Bash 命令；空白或含 NUL 报错。只由 `apply --build` 在全部 workspace 编译后按顺序执行，工作目录为清单目录，环境与 `rospm env` 相同（ROS、全部 workspace、`env.*`），声明 Conda 时在同一 `conda run` 中执行；任一命令失败即停止并以非零退出。`build` 不执行 |
| `build.conda` | 否 | 当前仅用于 native；表存在时必须且只能设置 `name`（已有环境名称）、`prefix`（已有环境路径）或 `managed` 子表；空值、未知字段报错；省略此表保持原构建方式 |
| `build.conda.managed` | 否 | 必填 `python`（数字 `major.minor[.patch]`）和非空 `channels` 列表；可选 `environment_file` / `lock_file` 路径，以清单目录为基准；`lock_file` 中的 `{platform}` 展开为 Conda 平台名（`linux-64` / `linux-aarch64`），默认 `conda-{platform}.lock`；`project.platforms` 多于一项时显式的 `lock_file` 必须含 `{platform}`；不允许自定义名称或 prefix |
| `workspaces.<name>` | 至少一个 | `path` 相对于清单所在目录；`sources` 可省略（纯本地源码） |
| `workspaces.<name>.underlays` | 否 | 引用的 workspace 必须存在；整体必须是 DAG |
| `dependencies.apt` | 否 | 字符串列表，`apply` 安装；每项须为合法 apt 包名（小写字母、数字和 `+ . -`，以字母或数字开头），拒绝以 `-` 开头的选项等 |
| `dependencies.pip` | 否 | 只记录，`apply` 不执行；每项须以字母或数字开头，只能含字母、数字、`- _ . [ ] , < > = ! ~ *` 与空格（包名、extras 与版本约束），拒绝路径（`../`、`/`）、URL、`@` 直接引用、`-e` 等选项与 `;` 环境标记 |
| `target.<platform>.*` | 否 | `<platform>` 必须在 `project.platforms` 内；合并顺序：追加 → 替换（用户规则优先于内置映射，同名覆盖可禁用默认项，只替换一次）→ 排除（匹配替换后包名）→ 按顺序去重；内置表与更新方式见 [替换映射表](replacements.md) |
| `env.*` | 否 | 字符串；工具保留 `AMENT_PREFIX_PATH`、`COLCON_PREFIX_PATH` 由叠加顺序自动生成，用户声明时报错 |

`build.conda` 是所有 workspace 共用的默认选择。`name` 不能包含空白、`/`、`\`、`:`、`#` 或 NUL，不能以 `-` 开头，也不能为 `.` 或 `..`；`prefix` 允许空格，但不能是空白字符串或包含 NUL。清单中的相对 `prefix` 从清单所在目录解析；CLI 的相对 `--conda-prefix` 从调用时的当前目录解析；绝对路径直接使用。不展开 `~` 或环境变量，也不要求预览时路径已存在。

`build --conda-env <name>` 与 `build --conda-prefix <path>` 互斥，任一参数均替换清单中的整个 Conda 选择（包括受管环境选择），只影响本次构建，不写回清单；清单仍须先通过结构校验。构建通过 `conda run --no-capture-output -n <name>` / `-p <path>` 启动受控 Bash，再按拓扑顺序加载 ROS 与 underlay 并执行 colcon；不依赖调用终端已激活的环境。编译前先确认环境存在（受管环境要求完成记录匹配），再在环境内检查 `python` 的 `sys.executable` 与 `colcon` 均位于环境 prefix 下（解析符号链接后比较；系统 colcon 会用系统 Python 构建 Python 包），加载 ROS 后在环境中导入 `catkin_pkg`、`em` 与 `rclpy._rclpy_pybind11`（其文件名带 CPython 版本）：导入失败且环境 Python 版本不同于 ROS `PYTHONPATH` 中的 `lib/python3.X` 时报版本 / ABI 不兼容，否则列出无法导入的模块；随后扫描所构建 workspace 的 build base（见命令表 `build`）下的 `*/CMakeCache.txt`，`Python3_EXECUTABLE` / `Python_EXECUTABLE` / `PYTHON_EXECUTABLE` 记录了其它解释器时报错，提示删除该 workspace 的 build / install 目录或用 `--build-base` / `--install-base` 分开构建目录。任一不满足即报错并提示（受管环境或构建工具缺失时提示 `rospm apply`），从不回退到系统环境；通过时输出所用解释器。colcon 命令追加 `--cmake-args "-DPython3_EXECUTABLE=$CONDA_PREFIX/bin/python" "-DPython_EXECUTABLE=…" "-DPYTHON_EXECUTABLE=…"`（`$CONDA_PREFIX` 由 `conda run` 设置并由 Bash 展开）；colcon 只保留最后一个 `--cmake-args`，因此 `build_args`（含命令行透传）已含 `--cmake-args` 时插入最后一组之后，否则并入 colcon 默认文件（清单 `defaults`，或 `COLCON_DEFAULTS_FILE` / `$COLCON_HOME/defaults.yaml` / `~/.colcon/defaults.yaml`）中的 `build.cmake-args`。`--dry-run` 展示环境、解释器（`<prefix>/bin/python`，按名称选择时为该环境的 `python`）、上述检查与完整构建命令，且不执行、不创建文件。未声明 Conda 且未传覆盖参数时继续直接运行原有 colcon 命令。

已有环境模式下，`apply` / `build` 在执行系统安装或编译之前查询 Conda 并检查环境是否存在，缺失时明确报错；不会创建、更新或接管外部环境。名称或路径本身不锁定包版本：`lock` 不为外部环境写锁记录并说明，`apply --locked` 对它仍只检查存在并在计划中说明没有可重放保证。

受管 Conda 环境默认创建在主机用户数据目录 `$XDG_DATA_HOME/rospm/conda/envs/<subdir>-<清单目录路径的 SHA256>/env`（默认数据目录为 `~/.local/share`）。不同目录的项目和不同 Conda 平台各有独立 prefix。已有 `.rospm/conda/ready.sha256` 记录的项目继续使用原来的工作区 prefix。`apply` 在系统安装步骤之前准备环境；`build` 只检查环境和完成记录，缺失或定义变化时提示先执行 `apply`。环境创建命令为 `conda env create --yes --prefix <项目 prefix> --file <生成的定义>`，工作目录为清单目录，不执行 `conda init` 或修改 shell 启动文件。

受管模式所用的 Conda 按以下顺序确定（自动引导）：

1. rospm 此前已安装并标记就绪的 Miniforge（`$XDG_DATA_HOME/rospm/conda/miniforge3-<版本>-<subdir>/bin/conda`，默认 `~/.local/share/rospm/...`）。规划阶段只读文件即可确定；此后 `apply` 与 `build` 都使用它，保证创建与运行环境的是同一个 Conda。
2. 否则使用 `PATH` 中的 `conda`，执行时以 `conda --version` 检查，需不低于内置表的 `minimum_conda`（当前 24.3，`conda env create --yes` 所需）。`conda init` 生成的 shell 函数不可见，只认可执行文件。
3. 都不可用时，`apply` 自动安装固定版本的 Miniforge 后在同一次还原中继续；`build` 不安装，报错并提示先执行 `apply`。

安装器版本、下载地址和 SHA256 只来自随 rospm 编译的 [`crates/rospm-core/data/miniforge.toml`](../crates/rospm-core/data/miniforge.toml)（当前 Miniforge `26.7.2-0`，conda-forge 官方 GitHub Release，x86_64 / aarch64 各一项），运行时不从下载源读取摘要；按本机平台选择安装器，表中没有的平台只能使用 `PATH` 中的 Conda。安装器下载到 `$XDG_CACHE_HOME/rospm/downloads/`（默认 `~/.cache/rospm/downloads/`），先写 `.part`，摘要一致才改名为缓存文件；摘要不符时删除下载文件并拒绝执行。已缓存且摘要一致的安装器直接复用，因此离线时只要缓存存在即可安装；摘要不符的缓存视为损坏，删除后重新下载。下载有连接 / 响应超时并对网络错误及 5xx 重试，失败时报告 URL 和缓存路径。

安装以当前用户执行 `bash --noprofile --norc <安装器> -b -p <安装目录>`：`-b` 为批处理模式，不提示、不修改 `.bashrc` 等 shell 启动文件；rospm 不执行 `conda init`，不需要 sudo。安装后 `<安装目录>/bin/conda --version` 满足最低版本才写入同级的 `miniforge3-<版本>-<subdir>.ready`（内容为安装器摘要）。没有该记录的安装目录视为中断的 rospm 安装，下次 `apply` 删除后重装；该目录专属 rospm，不涉及用户自行安装的 Conda。同一份 Miniforge 由该用户的所有项目共用，`uninstall` 不删除它。Conda 自身仍会写入 `~/.conda/environments.txt` 等运行记录。`--dry-run` 展示上述选择顺序、安装器版本、URL、摘要、缓存与安装位置，不下载、不写文件。已有环境模式（`name` / `prefix`）不自动安装 Conda。

`environment_file` 是可选的 Conda YAML；首期接受 `name`、`prefix`、`channels`、`dependencies` 和 `variables`，未知字段报错。文件中的 `name` / `prefix` 不决定受管环境位置，生成定义时会移除；`channels` 可省略，若声明则必须与清单顺序一致（忽略 `nodefaults`）。依赖中的 `python` 可省略或无版本，若指定版本则须与清单的 `python=<版本>` 完全一致，冲突时在计划执行前报错。生成定义补齐 Python，并添加 `nodefaults`，使用清单声明的 channels；依赖交由 Conda 处理（`dependencies` 中的 `pip:` 子列表由 Conda 调用 pip 安装），不合并清单的 `dependencies.pip`。定义文件引用本身及 YAML 内的相对依赖输入均以清单目录为基准。

规范化定义写入 `.rospm/conda/environment.yml`。只有创建命令成功且 prefix 中存在 `conda-meta/history` 后，才在环境 prefix 的同级目录写入 `ready.sha256`：第一行为规范化定义摘要加 Conda subdir（如 `linux-aarch64`，从其它架构拷来的 prefix 因此不会被当作就绪），按锁重放（或 `lock` 记录过）的环境另有第二行锁文件摘要。普通 `apply` 与 `build` 只要求第一行匹配；`apply --locked` 要求两行都与锁记录一致。创建开始前先写入 `pending` 记录以标明该 prefix 归 rospm 所有；`apply` 遇到有记录但不匹配的 prefix（创建中断、定义变化，或 `--locked` 时非按该锁重放的环境）会删除后重建，`--dry-run` 预先说明；完全没有记录的已有目录视为外部目录，不覆盖并提示用户先移走再执行 `apply`。该记录不是包版本锁；手动修改包造成的漂移由下文的实时核对发现。

#### 受管环境的锁定与重放

锁记录分两层：每个平台一份 Conda 显式锁（`conda list --explicit --sha256` 格式：`# platform: <subdir>`、`@EXPLICIT`，每行为带 MD5 / SHA256 摘要的包 URL），路径由 `lock_file` 决定，与清单一起提交；`rospm.lock` 的 `[[conda]]` 只记录平台、锁文件相对路径、锁文件摘要及规范化定义摘要，不复制包列表。普通 `apply` 始终按定义求解，不读取锁文件。

`rospm lock` 只为本机平台记录受管环境：要求环境存在且完成记录第一行与当前定义一致（否则说明并不记录，提示先 `apply`）；用选定的 Conda 执行 `conda list --explicit --sha256 --prefix <prefix>`，校验平台与摘要后写入锁文件（内容不变则不重写），随后在完成记录中补写锁文件摘要，使本机随后的 `apply --locked` 直接复用该环境。其它平台的 `[[conda]]` 记录与 apt 一样原样保留。

覆盖规则：显式锁只包含 Conda 包。定义中的 PyPI 依赖（`pip:` 子列表）必须全部写成 `name==version`（不接受范围、通配、URL、extras 或环境标记），重放时以 `pip install --no-deps` 安装，因此传递依赖也必须逐个固定；`lock` 用 `conda list --json` 核对环境中 channel 为 `pypi` 的包与这些固定完全一致（PEP 503 规范化名称），有未固定、多余或版本不同的包时不记录并列出。定义中的 `variables` 在重放后以 `conda env config vars set --prefix` 写入环境。

`apply --locked` 在规划阶段（不写文件、不启动子进程）检查：`rospm.lock` 有本机平台的 `[[conda]]` 记录；记录的定义摘要与当前规范化定义一致；锁文件存在且摘要一致；锁文件为本机平台、含 `@EXPLICIT` 且每个包都有摘要；锁覆盖定义中的每个 Conda 依赖名称、`python` 版本与清单一致，有 pip 依赖时含 `pip`；pip 依赖全部为精确固定。任一不满足即失败并提示在该平台 `apply` 后重新 `lock`，从不退回求解。执行时依次运行 `conda create --yes --prefix <prefix> --file <锁文件>`（显式文件不经求解器，Conda 校验包摘要）、写入变量、`conda run --no-capture-output -p <prefix> python -m pip install --no-deps --no-input --disable-pip-version-check <固定>`，全部成功后才写入两行完成记录。已有完成记录但不匹配锁的环境（例如此前按定义求解创建）删除后按锁重建；没有完成记录的目录不覆盖，提示先移走目录。

受管环境的完成记录共三行：规范化定义摘要与 Conda subdir、`conda list --explicit --sha256` 包行（不含 `# created-by` 等注释）的摘要、PyPI 包（无 Conda 包拥有的发行版，规范化名称 `name==version` 排序）的摘要。创建、重放或 `lock` 后写入；按锁重放的环境包行摘要必须等于锁文件的，否则报错不标记就绪。每次 `apply` / `build` / `apply --build` 复用环境前都实时查询并比较（约 1.5 秒：`conda list --explicit` 约 0.5 秒，PyPI 由环境内 Python 读取 `conda-meta` 判定，约 1 秒；`conda list --json` 在 170 个 PyPI 包时需 30 秒，故不用）：不一致时 `build` 报错提示 `apply`，`apply` 删除后重建。`--no-env-check`（`apply` / `build`）跳过这一查询及构建前的解释器 / 构建工具 / 导入 / CMake 缓存检查，不启动任何检查子进程，只在用户确认环境无误时使用；从未准备或完成记录不匹配定义的受管环境仍由 `apply` 准备、`build` 报错。

`env` / `shell`：声明 Conda（名称、路径或受管环境）时，环境脚本先以 `eval "$(<conda> shell.<bash|zsh> hook)"` 与 `conda activate <名称|路径>` 激活所选环境（受管环境使用 rospm 安装的 Conda，否则用 `PATH` 中的 `conda`），再 source ROS 与各 workspace；不执行 `conda init`、不改 shell 启动文件。Conda 构建在全部 workspace 编译后，于环境内运行一个 Python 片段，扫描所构建 workspace 的 `install/` 下可执行的普通文件，把指向其它 Python 的 shebang（`#!/usr/bin/env python3`、`#!/usr/bin/python3` 等，保留参数）改写为环境解释器的绝对路径并逐个列出，使 `ros2 run`（直接执行节点文件）不激活环境也使用目标解释器；符号链接（`--symlink-install` 指向源码）不改，解释器路径含空白时跳过并提示。

`build.venv` 是默认关闭的布尔值，仅 native 支持启用。`init --from-env` 检测到清单同级的有效 `.venv` 时会记录它。`apply` 在系统依赖安装后调用现有的系统 Python venv 创建流程。项目已有有效环境时直接复用。`apply --locked` 也读取该字段，创建需要本机已安装的 `python3-venv` 或对应平台的 apt 锁记录。

`env` / `shell` / `build` / `run` 支持 `--venv`（清单同级 `.venv`）或 `--venv-path PATH`（相对调用目录）。显式 venv 覆盖清单 Conda，并与显式 Conda 构建参数互斥。`rospm venv create [--uv] [--dry-run]` 也可单独创建项目环境，默认用系统 Python 标准库，可选已有 uv。创建时使用项目锁和排他目录，保留已有路径及失败残留。

`rospm venv install --venv|--venv-path PATH --requirements FILE [--uv] [--dry-run]` 将显式依赖文件安装到所选环境，默认使用目标环境 pip，可选 uv，安装前后校验该环境。`[dependencies].pip` 与锁中的 `[[pip]]` 保持记录和对比语义。`pyproject.toml` / `uv.lock` 不自动读取或同步。

`check` / `verify` / `doctor` 也接受上述 venv 参数，读取共享 `venv` / `venv_cache` 诊断；`check --strict`、`verify` 和显式选择环境的 `doctor` 对未就绪返回失败。`verify` 不将现有 pip 锁转换为 venv 包锁，另以 `venv_lock` 信息项提示边界。构建前拒绝引用其他 Python 环境的 CMake 缓存，清理继续由原有确认流程管理；详见 [诊断接入记录](p44-venv.md)。

### 2.3 叠加顺序的推导

1. 对 `workspaces` 按 `underlays` 做拓扑排序；有环则校验失败。
2. 顺序即：`apply` 的源码导入顺序、`rosdep install` 顺序、`build` 顺序。
3. `env` 生成时按该顺序依次 source 各 workspace 的 `install/setup.bash`，最底层为 ROS 底包。

## 3. 锁文件 `rospm.lock`

### 3.1 示例

```toml
schema_version = 1
generated_at = "2026-09-15T08:00:00Z"
manifest_sha256 = "…"                      # rospm.toml 的哈希，verify 时检测清单漂移

# ---------- 提供者层 ----------
[provider]
kind = "native"

[provider.native]
ubuntu = "24.04"
ros_snapshot = "2026-09-10"                # snapshots.ros.org/<distro>/<date>/ubuntu
ubuntu_snapshot = "20260910T000000Z"       # snapshot.ubuntu.com/ubuntu/<ts>

# provider = "pixi" 时改为：
# [provider.pixi]
# manifest = "pixi.toml"
# lock = "pixi.lock"
# lock_sha256 = "…"                        # 决策 #4：只记哈希，不复制内容

# provider = "docker" 时改为：
# [provider.docker]
# base_image = "ros:jazzy-ros-base"
# digest = "sha256:…"

# ---------- 源码层 ----------
[[sources]]
workspace = "main"
name = "navigation2"
type = "git"
url = "https://github.com/ros-navigation/navigation2.git"
rev = "3f2a…"                              # 与 `vcs export --exact` 等价

# ---------- apt 层（按平台分别记录） ----------
[[apt]]
platform = "linux-x86_64"
name = "ros-jazzy-navigation2"
version = "1.3.5-1noble.20260901.120000"
sha256 = "…"

[[apt]]
platform = "linux-aarch64"
name = "ros-jazzy-navigation2"
version = "1.3.5-1noble.20260901.120000"
sha256 = "…"

# ---------- pip 层（只记录，供 verify 对比） ----------
[[pip]]
name = "numpy"
version = "1.26.4"

# ---------- 受管 Conda 环境（按平台，只记引用与哈希） ----------
[[conda]]
platform = "linux-x86_64"
lock = "conda-linux-64.lock"               # conda list --explicit --sha256，与清单一起提交
lock_sha256 = "sha256:…"
definition_sha256 = "sha256:…"             # 规范化环境定义的哈希
```

### 3.2 锁定严格度与降级

| 层 | 严格锁定 | 降级 | 降级时输出 |
|---|---|---|---|
| git | commit SHA | 无 | — |
| apt | 版本 + 双快照 | 快照不可达 → 仅校验版本，不承诺重装 | `WARN: apt snapshot unreachable, falling back to version check` |
| pixi | `pixi.lock` 哈希 | 无 | — |
| docker | digest | 无 | — |
| pip | 无 | 始终仅记录 | — |
| 受管 Conda | 显式锁（每包摘要）+ 锁文件哈希 + 定义哈希 | 无：缺记录、摘要或定义不符直接失败，不重新求解 | — |

**`apply --locked` 的做法**：

- 前置：`rospm.lock` 必须存在且 `manifest_sha256` 与清单原文一致，`provider.kind` 须为 native，锁文件里须有本机平台的 apt 记录且含清单的底包；任一不满足直接报错提示重新 `rospm lock`（陈旧的锁是用户错误，不是降级）。
- ROS 源：复用 P1 的源文件管理——同一个 `/etc/apt/sources.list.d/ros2.list` 改写为 `deb [arch=<arch> signed-by=/usr/share/keyrings/ros2-snapshots-archive-keyring.gpg] http://snapshots.ros.org/<distro>/<date>/ubuntu <codename> main`；keyring 先从 `keyserver.ubuntu.com` 下载、按指纹 `4B63…CBF125EA` 核验，keyserver 返回的是 ASCII armor 格式，须 `gpg --dearmor` 成二进制后才安装（apt 不接受 `.gpg` 路径下的 armor 格式文件）；已存在且为二进制则跳过，armor 格式的旧文件会被重装。文件已指向同一快照则不动；文件不是 rospm 写的（如 `ros2-apt-source`）则不动并说明快照未应用。
- Ubuntu 源：写 rospm 自己的 `/etc/apt/sources.list.d/rospm-ubuntu-snapshot.list`（`<codename>`、`<codename>-updates`、`<codename>-security` × `main restricted universe multiverse`，`signed-by=ubuntu-archive-keyring.gpg`），**不改** Ubuntu 自身的 `sources.list` / `ubuntu.sources`（决策 #17）。这个文件只是让锁定的版本可下载；写入后立即 `apt-get update`，否则锁定安装只看得到实时源索引。
- 安装：`apt-get install -y --allow-downgrades <名>=<版本> …`，逐条列出锁文件里本机平台的记录（每条命令最多 100 个包），替代底包 / 额外 apt 两步。ROS 层（`ros-<distro>-*`、底包）与三个工具包总是精确安装，必要时降级；其余 Ubuntu 包若本机已装且版本更新（`dpkg --compare-versions` 规则），保持不变、计划中列出，不降级——锁文件只记录顶层包，降级 `curl` 需要同版本的 `libcurl4`，apt 会让整条命令失败（2026-09-26 实测），且回退安全更新不可取。`verify` 对这种情况报 `info`。`rosdep init` / `update` 照常，`rosdep install` 跳过并说明（锁文件已是解析结果）。源码 `vcs import` 后逐仓库 `git checkout --detach <rev>`；非 git 源不固定并说明。
- 降级：锁文件中快照为空，或真实运行前 GET 快照 `InRelease` 不通（10 s），该层退回实时源 / 镜像，并打印上表的 `WARN` 行与一条说明；版本仍按锁文件安装。`--dry-run` 不探测网络。禁止 `trusted=yes`、禁止关闭签名检查；密钥过期（`EXPKEYSIG`）提示从 keyserver 刷新。
- 计划起始的 `apt-get update` 之前，先 `rm -f` 本次会重写的 rospm 自有源文件（`ros2.list` 需要改指向或 keyring 需要重装、`rospm-ubuntu-snapshot.list` 时间戳不同）：上次失败的 `apply --locked` 可能留下不可用的源，否则起始 update 就失败、修复步骤轮不到执行。不是 rospm 写的文件与无需重写的文件不动。
- `uninstall` 连同 `ros2.list` 一并删除快照 keyring 与 `rospm-ubuntu-snapshot.list`；`ros2.list` 已不存在（例如中断的 `apply --locked` 之后）或 ROS 源不是 rospm 写的（如 `ros2.sources`）时也删除这两个残留，`--keep-source` 时保留。

### 3.3 `lock` 的解析规则

`rospm lock` 只读地解析**本机**，写出 `rospm.lock`；它描述的是已经 `apply` 过的状态，不是意图。

| 层 | 来源 | 未满足时 |
|---|---|---|
| 源码 | 按叠加顺序对每个带 `sources` 的 workspace 运行 `vcs export --exact src`，与 `.repos` 中声明的仓库逐一对应：`rev` 取导出的提交 SHA，`url` 取 `.repos` 里的写法（检出的 origin 不同只加说明），`version` 记录 `.repos` 请求的分支 / 标签供人阅读。vcs 缺失或导出失败时对 git 仓库退回 `git rev-parse HEAD` 并说明 | 任一声明的仓库未导入 → 报错列出（先 `rospm apply`）；vcs 与 git 都没有 → 报错 |
| apt | 本机 dpkg：全部已安装的 `ros-<distro>-*`、底包、平台覆盖后的额外 apt 包、`python3-rosdep` / `python3-vcstool` / `python3-colcon-common-extensions`，按名字排序；`.deb` 的 sha256 尽力从 `apt-cache show <名>=<版本>` 取；取不到时沿用旧 lock 中同名同版本的值，仍没有则留空（仅作记录，当前不校验） | 底包 / 额外包 / 工具未安装 → 不记录并说明；`dpkg-query` 不可用 → 报错；主机 Ubuntu 与清单不符 → 报错（与 `apply` 同一规则，否则记录的版本对不上快照） |
| 快照 | ROS：GET `snapshots.ros.org/<distro>/` 目录索引，取最新的日期，读其 `dists/<codename>/Release` 核对 `Suite` / `Architectures` 含本机架构，下载 `main/binary-<arch>/Packages.gz` 核对本机全部锁定的 `ros-<distro>-*` 版本都在其中，再用 keyserver 取得并按指纹 `4B63…CBF125EA` 核验的密钥 `gpgv` 验证 `Release.gpg`；最新的三个日期依次尝试，都不含锁定版本（本机在最新快照之后从实时源安装）则不记录 ROS 快照并列出缺失的版本，提示下一个快照发布后重新 `lock`。Ubuntu：取本机 `/var/lib/dpkg/status` 的修改时间（最后一次装 / 卸包，此时本机装的版本都在实时源中；重复 `lock` 不变，保持幂等），取不到才退回 ROS 快照 `Release` 的 `Date:`，换算成 `YYYYMMDDTHHMMSSZ`，GET `snapshot.ubuntu.com/ubuntu/<ts>/dists/<codename>/InRelease` 须 200，并用 `/usr/share/keyrings/ubuntu-archive-keyring.gpg` 验签（无该文件则跳过并说明）。gpg / gpgv 缺失时记录日期但说明"签名未检查"；签名**失败**则不记录该日期。之后其余锁定包（不在 ROS 快照索引中的）逐个在 Ubuntu 快照的 `<codename>-security` / `-updates` / `<codename>` × `main universe restricted multiverse` 索引中查找（找齐即停，`universe` 索引有数十 MB），仍找不到的列出数量与示例；索引下载失败则说明未能核对 | 任一层失败 → 该字段为空 + `DEGRADED` 说明（`apply --locked` 用实时源）；`ROSPM_NO_NETWORK=1` 跳过整层并说明 |
| pip | `python3 -m pip list --format=freeze`，只记录 `[dependencies].pip` 里点名的包（PEP 503 规范化名字） | pip 不可用或包未装 → 不记录并说明 |
| 受管 Conda | 已就绪的受管环境：`conda list --explicit --sha256` 写入 `lock_file`，记录其哈希与定义哈希 | 未就绪、PyPI 包未精确固定或与固定不一致、Conda 查询失败 → 不记录并说明（`apply --locked` 在该平台失败）；外部环境 → 不记录并说明 |

- 只能解析本机平台：`--platform` 与本机不同直接报错（P5 起查仓库索引）。已有锁文件中**其它平台**的 apt 记录原样保留，本平台的记录整体替换，因此一份锁文件可由多台机器各自 `lock` 累积。
- 幂等：解析结果与现有文件除 `generated_at` 外完全一致时不重写文件、`generated_at` 保持，输出 `unchanged`。apt 按（平台，名字）排序，源码按叠加顺序与 `.repos` 顺序。
- `manifest_sha256` 是 `--manifest` 所指文件的原文哈希。

### 3.4 `verify` 的对比规则

只读。输出与 `check` 相同的期望 vs 实际表：

| 区域 | 对比 | 状态 |
|---|---|---|
| manifest | 清单原文哈希 vs `manifest_sha256`；`environment.provider` vs `provider.kind` | 不一致 → `MISMATCH`（提示重新 `rospm lock`） |
| os | `provider.native.ubuntu` vs `/etc/os-release`；两个快照日期只作 `info` 展示（是否已切到快照源由 `apply --locked` 负责） | 不同 → `MISMATCH`，不可读 → `unknown` |
| source | 每条 git 记录：目录不存在 → `MISSING`；不是 git 检出 → `MISMATCH`；`HEAD` ≠ `rev` → `MISMATCH`（同时给出两个短 SHA）；origin 与 `url` 宽松比较不同 → 额外一行 `MISMATCH`；非 git 类型 → `info` 未核对；锁文件里的 workspace 不在清单 → `MISMATCH` | git 缺失 → `unknown` |
| apt / ros | 只核对本机平台的记录：未安装 → `MISSING`，版本不同 → `MISMATCH`（ROS 层以外的 Ubuntu 包已装版本更新 → `info`，与 `apply --locked` 不降级一致）；其它平台的记录合并成一行 `info`；底包一行归 `ros` 区域；锁文件没有本机平台的底包记录 → 底包一行 `MISSING`（`apply --locked` 会拒绝这样的锁） | `dpkg-query` 不可用 → 每包 `unknown` |
| conda | 与 apt 分开核对：受管环境按本机平台的 `[[conda]]` 记录做与 `apply --locked` 规划相同的检查（缺记录 → `MISSING`，定义过期 / 锁文件摘要不符 / 锁无效 → `MISMATCH`），再看完成记录并实时查询环境：包与锁一致且自准备后未变 → `ok`，环境不是该锁或准备后被修改 → `MISMATCH`，未准备 → `MISSING`，Conda 查询失败 → `unknown`；其它平台的记录各一行 `info`；按名称 / 路径选择的已有环境只给一行 `info`——环境名称或路径不等于锁定包版本；清单未声明受管环境而锁中有本平台记录 → `MISMATCH` | — |
| pip | 与 `pip list --format=freeze` 对比：未装 → `MISSING`，版本不同 → `MISMATCH` | pip 不可用 → `unknown` |

退出码：全部一致（无 `MISSING` / `MISMATCH` / `unknown`）为 0，否则 1（供 CI 用）。`--json` 形如 `{ ok, manifest, lock, generated_at, manifest_matches, ros_snapshot, ubuntu_snapshot, environment: { probed, ready, problems, unknown, items } }`。

## 4. CLI 动词表

命令名 `rospm`。

| 命令 | 级别 | 作用 | `--dry-run` |
|---|---|---|---|
| `init [--from-env] [--distro <名>] [--base ros-base\|desktop]` | 写项目文件 / 幂等 | 生成清单模板；`--distro humble\|jazzy\|rolling` 指定模板发行版，不指定时 Ubuntu 22.04 → Humble、24.04 → Jazzy，无法识别时 → Jazzy；`--from-env` 尽力探测（决策 #3），不与 `--distro` 同用；`--base` 选底包元包（默认 `ros-base`，`desktop` 含 RViz / demos），写入 `environment.native.ros_base`；已存在不覆盖，需 `--force` | — |
| `check [--target <platform>] [--strict]` | 允许更新用户缓存 | 校验清单、拓扑排序、探测底包 / rosdep / apt / 源码差异并输出期望 vs 实际表；显式 `--target` 查询 apt / conda 目标仓库索引，跨架构时跳过主机探测；默认只报告（退出码 0），`--strict` 在所执行的检查有缺失或未知项时退出 1 | — |
| `lock [--platform <p>]` | 写项目文件 / 幂等 | 把本机解析成 `rospm.lock`：源码提交、apt 版本、pip 版本、经签名验证的 ROS / Ubuntu 快照日期、受管 Conda 环境的显式锁（写入 `lock_file`）；同一输入产生同一输出（内容不变则不重写、`generated_at` 保持）；只能解析本机平台，其它平台的 apt 与 Conda 记录原样保留；`ROSPM_NO_NETWORK=1` 跳过快照探测（降级并告警） | — |
| `verify` | 只读 | 对比锁文件与当前环境：清单哈希、提供者、Ubuntu 版本、每个源码检出的 HEAD 与 origin、本机平台的 apt 版本、受管 Conda 锁记录（与 apt 分开）、pip 版本；输出与 `check` 同样的期望 vs 实际表，快照日期作 `info` 展示；全部一致退出 0，有 MISSING / MISMATCH / unknown 退出 1；清单哈希不一致提示重新 `lock` | — |
| `apply [--distro <名>] [--locked] [--build] [--no-env-check] [--offline] [--mirror <name>]` | 修改系统 | `--distro humble\|jazzy\|rolling` 与清单不同时，先核对主机 Ubuntu（Humble → 22.04，Jazzy / Rolling → 24.04），不符或无法识别则报错且不改文件；相符则将 `project.ros_distro` 写回清单，`ros_base` 的 `ros-<旧发行版>-` 前缀同步改名，显式的 `environment.native.ubuntu` 同步为目标版本，保留注释；`--locked` 下发行版不同直接报错，提示先 `apply --distro` 再 `lock`。随后测速（`--dry-run` / `--offline` 跳过），再按顺序：ROS apt 源 → 底包 → 源码导入 → rosdep → 额外 apt；主机 Ubuntu 版本与清单不符直接报错；其他已装发行版只在计划中说明并保留（`uninstall` 只卸清单发行版）；`--dry-run` 只预览，包括清单写回；`--locked` 要求 `rospm.lock` 存在且与清单哈希一致（否则报错提示 `rospm lock`），把源切到快照并按锁定版本安装，受管 Conda 环境按本平台显式锁重放、缺记录即失败；`--mirror official\|tuna\|ustc\|aliyun`（或 `ROSPM_MIRROR`）指定源集，`--locked` 下只作用于 rosdistro / rosdep，快照没有镜像；`--build`（可与 `--locked` 组合）在上述步骤成功后，重新探测主机（同一次运行中刚装好的 ROS / Miniforge 生效），按拓扑顺序编译全部 workspace（与 `build` 相同，含 Conda 就绪检查）并执行 `build.verify`；`--dry-run` 依次预览两段计划 | 必须 |
| `uninstall [--keep-source] [--yes]` | 修改系统 | 卸载清单所述 ROS 发行版：显式列出并 `apt-get remove` 全部已装 `ros-<distro>-*`（不跑 `autoremove`，只提示用户自行运行，以免删除计划外的包）；随后删除 rospm 写入的 apt 源与 keyring（`--keep-source`、机器上还有其它发行版、或源文件非 rospm 所写时保留）。不动项目文件、源码与 workspace，不卸 rosdep / vcstool / colcon。非 `--dry-run` 须交互确认或 `--yes`，stdin 非终端且无 `--yes` 时拒绝执行 | 必须 |
| `build [<workspace>] [--conda-env <name> \| --conda-prefix <path>] [--no-env-check] [-- <colcon build 参数…>]` | 产出产物 | 按拓扑顺序调用 colcon，注入清单中的 colcon 配置；可覆盖项目默认的 Conda 环境选择。`--` 之后的参数仅本次追加在所构建 workspace 的 `build_args` 之后（未指定 `<workspace>` 时作用于每个 workspace，`--packages-select` 在不含该包的 workspace 中不构建任何包），同名参数由 colcon 取最后一个，不写回清单；只透传给 `colcon build`，不接受其它子命令，`apply --build` 不接受透传以保证只依赖清单与锁。`--log-base`（来自 `build_args` 或透传）是 colcon 全局参数，移到 `build` 之前。所构建 workspace 的 build / install base 依次取透传参数、清单 `build_args`、colcon 默认文件的 `build.build-base` / `build.install-base`、默认 `build` / `install`（相对 workspace 目录）：underlay 的 setup 文件在执行时按“配置的 base → 默认 base”查找，均无则报错未构建（`rospm env` / `shell` 跳过未构建 workspace），旧缓存扫描与删除重试取第一个存在的目录，shebang 改写在两者都不存在时报错；通过 mixin 设置的 base 不识别。colcon 与 `build.verify`（`apply --build`）命令的 stdout / stderr 实时转发并原样（含 ANSI 颜色）保存到 `<清单目录>/.rospm/log/build.log`，每次执行覆盖；每条命令前记录 `command` / `cwd` / `workspace` 或 `verify` / `python`（`system` 或 `conda -n …` / `-p …`）/ `package logs`（colcon 的按包日志 `<log base>/latest_build/<包>/stdout_stderr.log`，log base 依次取 `--log-base`、`$COLCON_LOG_PATH`、`log`，相对 workspace 目录），后记录退出状态；其它步骤（Conda 检查、shebang 改写）不写入。`--dry-run` 不创建日志。未声明 `build.conda`（也未用 `--conda-env` / `--conda-prefix`）而调用终端激活了 Conda（`$CONDA_PREFIX`）时，计划中说明，每条 colcon 与验证命令在加载 ROS / underlay 后先检查 `python3` 能否导入 `catkin_pkg`、`em`、`rclpy._rclpy_pybind11`：能则保持原环境；不能则对该命令取消激活（从 `PATH` 去掉该环境及其 Conda 根目录下的条目，`unset CONDA_PREFIX` 等变量，CMake 的 FindPython 也读取 `CONDA_PREFIX`）并在 stderr 说明；若 build base 下的 `*/CMakeCache.txt` 仍引用该环境则列出并失败，提示删除对应 build / install 或改用 Conda 构建，不自动删除。`build` / `apply --build` 因 colcon 命令失败或 Conda 旧缓存检查失败时，若 stdin 是终端且所构建 workspace 存在 build / install base，列出这些整个目录（含本次未选择的包）并询问 `[y/N]`，确认后删除（不跟随 `--symlink-install` 的符号链接）并重新执行一次构建计划；否认或非交互时保持原失败与退出状态 | 必须 |
| `env [--shell bash\|zsh\|fish]` | 只读 | 输出可 `source` 的环境脚本；声明 Conda 时先激活所选环境 | — |
| `shell` | 启动子进程 | 在已 source 的子 shell 中工作（同 `env`，含 Conda 激活） | — |
| `deps check` / `deps install` | 允许更新用户缓存 / 修改系统 | `check`：解析全部 workspace 的 `package.xml`，把依赖键分为内部（项目内某个包提供）、外部（交给 rosdep）、跳过（`skip_keys`）；外部键经 `rosdep check` / `rosdep resolve` 映射到 apt 包并查 dpkg，输出期望 vs 实际表（未装 `MISSING`、rosdep 无法解析或未安装 rosdep 为 `unknown`），`package.xml` 解析失败为 `MISMATCH`；始终退出 0；`--json` 为 `{ ok, workspaces[], internal[], external[], skipped[], environment }`。`install`：与 `apply` 的 rosdep 步骤同一命令（未 `rosdep update` 时先 update，按叠加顺序逐 workspace `rosdep install`，`--skip-keys`，`ROSPM_MIRROR` 生效），但不做 `rosdep init`（提示先 `rospm apply`）、不测速 | install 必须 |
| `export [--target <p>] [-o <path>]` | 产出产物 | 生成离线包 | 必须 |
| `import <bundle>` | 修改系统 | 校验并解包，然后等价于 `apply --locked --offline` | 必须 |
| `editor [vscode\|clion]` | 写项目文件 / 幂等 | 显式指定编辑器，或按 `[editor]` 启用项生成；有 colcon 编译数据库时合并实际命令，否则按 C/C++ 源码生成基础索引；补齐缺失的 VS Code 配置文件；`devcontainer` 待 Docker 支持 | — |
| `doctor [--no-network]` | 只读 | 自检工具依赖（vcs、colcon、rosdep、pixi、docker）是否可用；ROS apt 源 / `universe` / locale 状态；官方源与各镜像的测速表 | — |

全局选项：`--manifest <path>`、`--verbose`、`--json`（机器可读输出，供 GUI 与 CI 使用）、`--lang zh|en`。

用户配置读取 `$XDG_CONFIG_HOME/rospm/config.toml`，未设置绝对路径时读取 `~/.config/rospm/config.toml`。仅顶层布尔值 `vcs_detection = true` 会启用 VCS 检测。开启后，`doctor` 和 native 环境检查探测 `vcs`，`check` 和 TUI 自动检查源码检出，`init --from-env` 和 TUI 发现或重建项目时自动识别 `.repos`。关闭时，可在项目清单中手动声明 `workspaces.<name>.sources`，供 `apply` 和 `lock` 使用。显式执行 `verify` 会核对锁文件中的源码修订。

native 项目的 `[dependencies].apt` 由项目开发者按需填写，可列入调试工具、可选功能包和其他需要随项目环境安装的 apt 包。两种 `init` 模式均生成空列表。常规 `rospm apply` 按目标平台处理包名覆盖后安装列表中的包。

诊断首期覆盖常见 GCC / Clang 语法、类型及缺头文件、CMake 包发现、链接库 / 符号缺失，以及 Python 语法、缩进、导入与 traceback 异常；自定义工具格式、交错 traceback、ExceptionGroup 树等不保证识别，依赖建议不自动安装依赖或修改源码。交互 shell 中自行运行的命令不在采集范围内。

`build` / `apply --build` 的失败摘要按 workspace / 包归组，优先使用本次更新的 colcon 包日志，合并重复诊断，保留直接报错及建议；make / colcon 级联结果不作为独立根因。终端摘要最多 8 组、8 条诊断，完整日志仍为 `.rospm/log/build.log`。每份日志最多读取前 4 MiB，超出部分仍保存在日志中；包归属未知时为 `null`，不从并行交错输出猜测包名；已有包诊断时不再从合并流重建 Python traceback。

`build --json` / `apply --json` 将计划、准备步骤和原始子进程输出送到 stderr，stdout 仅一个 JSON 对象：成功（含预览）为 `{ "ok": true }`；失败保留 `{ "ok": false, "error": "…" }`，失败命令启用日志采集时增加 `build_summary: { log, command, status, cwd, python, diagnostic_status, groups: [{ workspace, package, diagnostics, consequences }] }`。`diagnostics` 使用统一诊断结构（`code`、`category`、`severity`、`tool`、`location`、`raw`、`related`、`explanation`、`possible_causes`、`suggestions`），解释及建议随语言变化，字段名和枚举稳定；`consequences` 保留工具原文，不表示因果已证实。`diagnostic_status` 为稳定枚举：`parsed` 表示至少解析到一条诊断（不保证覆盖全部错误），`unrecognized` 表示未识别到支持的错误格式（即使存在 make / colcon 汇总），`unavailable` 表示合并日志无法读取或读取范围内没有失败命令边界，此时仍可保留可读取的本次包诊断。空诊断不表示成功；未知格式的原始输出仍实时转发并保存在日志中，不强行生成错误类别。终端在未识别或日志不可用时明确提示查看原始输出与日志路径；日志缺失 / 不完整时应查看终端输出。诊断收集失败不会替换原命令错误。JSON 模式不交互询问清理重试，失败仍退出 1，底层退出状态保留在 `status` / `error`。

`check --target aarch64`（也接受 `linux-aarch64` / `arm64`）的仓库检查独立输出为 JSON 的 `repositories.items`；未指定 `--target` 时该字段为 `null`，不联网查询索引。native 查询官方 ROS 与 Ubuntu 的目标架构索引（arm64 使用 Ubuntu ports），覆盖 release / updates / security 的四个组件，检查平台覆盖合并后的 apt 包、底包及三个构建工具包。pixi 读取配置的 `pixi.toml`，不存在则在内存中生成默认配置；查询各 channel 的目标子目录及 `noarch` 的完整 `repodata.json.bz2`，包含普通、host、build 与适用 target 依赖，暂不支持 feature 环境。需安装 `gzip`（apt）或 `bzip2`（conda）。

这里仅检查包名存在性，不求解版本约束、虚拟包或传递依赖，也不代表目标主机已安装或可成功构建。成功索引中存在包即报告 `ok`；全部索引查询成功仍找不到才报告 `missing`；下载、解压、解析失败或 `ROSPM_NO_NETWORK=1` 则报告 `unknown`，`--strict` 退出 1。该检查不修改主机 apt 源、不注册额外架构，也不替代包管理器安装时的签名验证。

### TUI 与任务生命周期

「配置」页的「可选组件」中，`dependencies.apt` / `dependencies.pip` 以文本编辑：按半角逗号拆分，去除首尾空白并忽略空项；含逗号的项（如版本范围 `'numpy>=1.26,<2'`）用成对单引号包裹，引号内内容原样作为一项。未配对的单引号保留在项中，由校验拒绝。保存前按上表规则校验整个清单，失败时不写入文件。

「环境变量」末尾固定有「新建」项：输入 `变量名="值"`、`变量名=值` 或只写 `变量名`（值为空字符串），在第一个 `=` 处拆分并去除首尾空白，值外层成对的双引号被去掉、内部原样保留；变量名已存在时拒绝。已有变量的值以文本编辑，编辑时底部菜单提供「Ctrl+D 删除变量」，确认后从清单中移除该变量（连同其行内注释）。保存同样经过 `env.*` 的命名校验。

`rospm tui` 复用 core 的业务计划、校验与诊断，通过结构化任务协议获取状态和结果，不解析 CLI 人类可读输出。`rospm worker` / `rospm task` 的参数、协议 v1、权限、确认绑定及提交去重见 [worker 使用说明](worker-cli.md)。同步 CLI 保持原参数、退出码、中英文与 JSON 契约，变更操作交由独立 worker 执行并跟随结果。

架构决策：采用按需启动的当前用户进程和本机私有 Unix socket。环境任务持有自己的子进程、工作区租约和持久化结果；TUI / CLI 客户端退出不取消任务，重连不重复提交或默认批准。无需常驻 daemon 或网络 RPC。SSH 用户登录目标机后运行本机客户端；存活取决于目标机是否清理登录会话所属 cgroup，不承诺跨主机重启存活或自动续跑。

任务状态包括等待确认、等待授权、取消请求及准确终态。取消可中断构建进程组；apt / dpkg 等受保护步骤先完成当前步骤，再在安全边界取消，已完成的更改不回滚。系统命令由前台 sudo 授权，密码不进入协议；Git、Conda、构建和项目 shell 保持普通用户。授权命令已交付但结果丢失时记为 `unknown`，先核实系统状态后才能显式重新提交。

每个任务的 `.rospm/worker/tasks/<id>/snapshot.json` 与 `logs.jsonl` 独立持久化，worker 退出后可离线查询；CLI 不自动清理，去重账本保留旧 ID，不能删除账本来重放任务。`.rospm/log/build.log` 是每次覆盖的兼容日志。实时队列有界不代表磁盘日志有容量上限。

交互 Shell 复用真实 PTY，由 TUI 所有的 shell worker 管理，不实现终端模拟器。按 `Ctrl+]` 收起会话并返回界面，前台命令运行时也可使用，shell 与任务继续运行；快捷键由 TUI 的输入转发层截获，不传给子进程。提示符下仍可输入 `rospm background` 收起会话，重开 Shell 接回原会话；`exit` / `rospm exit` 结束会话。关闭 TUI 会清理它持有的 shell 及前台进程；环境任务与后台 Run 任务另由独立 worker 持有。

进程管理中 Shell 记录的「实际值」显示最后一条命令，结束会话后在当前 TUI 的历史记录中保留。命令在 Bash 开始执行时采集，保留输入的复合命令，不用 `rospm background`、`rospm exit` 或独立的 `exit` 覆盖；不采集脚本或嵌套 shell 内部的命令。采集遵循 Bash 历史设置：关闭 history 或被 `HISTCONTROL` / `HISTIGNORE` 排除的命令不更新记录。仅在内存中保留前 4096 个字符，多行与控制字符在界面中显示为空格；关闭 TUI 后不保存。

进程管理的「结束」先向 Run 进程组或 Shell 会话发送 `SIGTERM`，并用 `SIGCONT` 恢复暂停的进程，让其处理退出和清理；2 秒后用 `SIGKILL` 清理仍存活的进程。重复点击不会延长等待时间。「杀死」立即清理进程。环境任务的「取消任务」仍遵循上述安全边界。

### 4.1 native 提供者：`apply` 的 ROS 安装（bootstrap）

native 是唯一不自带 ROS 的提供者（pixi 由 RoboStack 安装，docker 由基础镜像提供），因此"安装 ROS"属于 native `apply` 的范围。做法只封装官方安装文档的命令，不做任何新东西：

| 步骤 | 命令 | 跳过条件（由 `check` 同一探测决定） |
|---|---|---|
| 0 | 校验主机 | `/etc/os-release` 的 Ubuntu 版本 ≠ `environment.native.ubuntu` → 报错退出；不可读 → 告警后按清单假定 |
| 1 | `apt-get update`；安装前置包 `locales` / `software-properties-common` / `curl ca-certificates gnupg` | 只安装下面步骤实际需要的 |
| 2 | `locale-gen en_US en_US.UTF-8` + `update-locale LANG=en_US.UTF-8`（只设 `LANG`，不设 `LC_ALL`） | **系统** locale 已是 UTF-8：`/etc/default/locale` 中 `LC_ALL` / `LC_CTYPE` / `LANG` 的首个非空值含 `UTF-8`；无该文件时才看当前进程环境 |
| 3 | `add-apt-repository -y universe` | 任一 apt 源文件（一行式或 deb822）已启用 `universe` |
| 4 | 下载 `ros.key`（`curl -f`，连接 15s / 单次 60s 超时，瞬时错误重试 2 次）到临时文件，用 `gpg --show-keys` 核对完整指纹 `C1CF 6E31 E6BA DE88 68B1 72B4 F42E D6FB AB17 C654`（Open Robotics，有效期至 2030-06-01），一致才 `sudo install` 到 `/usr/share/keyrings/ros-archive-keyring.gpg`；写 `/etc/apt/sources.list.d/ros2.list`（`deb [arch=<dpkg arch> signed-by=…] http://packages.ros.org/ros2/ubuntu <codename> main`）；`apt-get update` | 任一 apt 源文件已引用 `packages.ros.org/ros2`（含 `ros2-apt-source` 包写的 `ros2.sources`） |
| 5 | `apt-get install -y <ros_base> python3-rosdep python3-vcstool python3-colcon-common-extensions` | 无（apt 自身幂等） |

- rospm 自己写 keyring + `sources.list.d`，而不是安装 `ros2-apt-source` 包：P2 `apply --locked` 要把同一文件指向 `snapshots.ros.org` 并以 `signed-by=` 引用快照密钥，两者共用一套源文件管理代码（决策 #14）。
- locale 只看**系统默认值**（`/etc/default/locale`，PAM 登录时读取、`update-locale` 写入），不看调用 rospm 的进程环境：`LANG=C rospm apply`（CI、脚本、临时切英文输出）不得改写用户的系统 locale。文件里非 UTF-8 的值来自 `LC_ALL` / `LC_CTYPE` 时，`update-locale` 以裸变量名把它移除（注释掉）而不是覆盖，让新的 `LANG` 生效。没有 `/etc/default/locale`（裸容器）时退回进程环境判断。`check` / `doctor` 分两行：`system locale`（`apply` 会修的那个，非 UTF-8 为 `MISSING`）与 `shell locale`（仅当前 shell，非 UTF-8 为 `info`，`--strict` 不受影响）；计划注释写明改的是哪个文件、原值是什么。rospm 自身的输出语言选择与此无关，仍只看进程环境。
- `--dry-run` 会完整打印将写入的源文件内容。
- 密钥指纹内置于二进制（`probe::ROS_KEY_FINGERPRINT`）。指纹不符或下载失败（404、超时）时 `apply` 报错退出，不写 keyring；不能因为网络停滞无限等待。
- `[workspaces.<name>.colcon].mixins` 依赖 `python3-colcon-mixin`，该包不在 `python3-colcon-common-extensions` 的依赖里，且 mixin 仓库需要用户自行 `colcon mixin add/update`。清单声明了 mixins 时，`check` 额外探测 `colcon mixin` 是否可用。
- 不做：安装 / 升级 / 更换 Ubuntu 本身，内核、驱动。

#### 4.1.1 源镜像与网络探测

内置源集（`rospm-core::mirror`）：

| 名称 | ROS apt | rosdistro（`ros.key`、`index-v4.yaml`、rosdep yaml） |
|---|---|---|
| `official` | `http://packages.ros.org/ros2/ubuntu` | `https://raw.githubusercontent.com/ros/rosdistro/master` |
| `tuna` | `https://mirrors.tuna.tsinghua.edu.cn/ros2/ubuntu` | `https://mirrors.tuna.tsinghua.edu.cn/rosdistro` |
| `ustc` | `https://mirrors.ustc.edu.cn/ros2/ubuntu` | `https://mirrors.ustc.edu.cn/rosdistro` |
| `aliyun` | `https://mirrors.aliyun.com/ros2/ubuntu` | 无，回退官方 |

**探测**（`rospm-core::net`）：非 `--dry-run` 的 `apply` 在执行任何步骤之前，并行 GET 每个源集的 `dists/<codename>/InRelease` 与 `rosdistro/rosdep/base.yaml`（约 270 KB，用来测吞吐并发现"能建连但中途停滞"的连接），以及 `.repos` 中每个 git 主机的根页面；每个 URL 8 s 超时，结果打成表（`ok 144 ms 4.6 KB [KB/s]` / `FAILED 原因`）。`doctor` 打印同一张表（`--no-network` 跳过）。

**判定**：官方两项都可达 → 用官方。否则在"所需端点全部可达"的镜像里按总延迟排序（`aliyun` 只有 apt，需官方 rosdistro 可达才算候选）：终端交互时询问 `use the <name> mirror …? [Y/n]`，非终端直接报错并列出可用的 `--mirror <name>`；一个都不可达则报错提示检查网络 / 代理。`--mirror <name>` / `ROSPM_MIRROR` 显式指定时只探测该源集，不可达则报错（`--mirror official` 例外：告警后继续）。git 主机不可达只告警（没有镜像）。

**换源的实际效果**：`ros.key` 从镜像的 `rosdistro/ros.key` 下载，仍按内置指纹校验；`ros2.list` 指向镜像 apt；rosdep 不跑 `rosdep init`，而由 rospm 写 `20-default.list`（镜像自己的那份仍指向 GitHub，不能直接用），且不含上游的 `gbpdistro … fuerte` 行（rosdep 处理该行时会从硬编码的 GitHub 地址取 `targets.yaml`，实测在 GitHub 不通时仅此一行就让 `rosdep update` 失败；ROS 2 用不到 fuerte），`rosdep update` 带 `ROSDISTRO_INDEX_URL=<镜像>/index-v4.yaml`。`ros2.list` 若是 rospm 自己写的且指向别的源集则重写；若是别人写的（如 `ros2-apt-source` 的 `ros2.sources`）则保留并注明。`uninstall` 不动 `20-default.list`（rosdep 属于保留的工具）。

**不做**：不改 Ubuntu 自身的 apt 源（用户系统配置）；不为 git 提供镜像；`--dry-run` 不测速（保持离线可用与确定性，可用 `--mirror` 看镜像版计划）。计划中官方源步骤失败时的错误信息会提示 `rospm doctor` 与 `--mirror`。

### 4.2 输出语言（i18n）

**语言选择**：按 GNU gettext 的优先级读环境变量 `LANGUAGE`（冒号分隔列表，取第一个能匹配的）→ `LC_ALL` → `LC_MESSAGES` → `LANG`。值以 `zh` 开头（`zh_CN.UTF-8`、`zh_TW`、`zh_Hans` 等）→ 简体中文；其余（含未设置、`C`、`POSIX`）→ 英文。`ROSPM_LANG=zh|en` 覆盖环境 locale，`--lang` 再覆盖 `ROSPM_LANG`。语言在解析命令行参数之前确定，因此 `--help` 也随之切换。

**翻译范围**（初期只有 `zh-CN` 与 `en`，`en` 为源语言）：

| 翻译 | 不翻译 |
|---|---|
| clap 的命令 / 参数说明与 `--help` | 子命令名、参数名、`rospm.toml` / `rospm.lock` 的键与值 |
| `check` / `doctor` / `init` 的表格文字、提示、`detected` / `TODO` 说明 | `--json` 的键名、`status` 等枚举值（`ok` / `missing` / …） |
| 计划里的 `# 注释行`（降级告警、说明） | 计划里的 shell 命令本身与将写入的文件内容 |
| 错误信息（`Error` 的 Display）与确认提示 | `tracing` 日志（`-v`，面向开发者）、外部工具（apt / rosdep / colcon）的原始输出 |
| `init` 写出的清单模板注释（按语言选模板） | 文档 `docs/`（另行维护） |

**实现约束**：
- 翻译资源随二进制编译（单文件分发不变），运行时不读外部文件。
- `--json` 中的自由文本字段（如 `actual`、`notes`）也随语言变化；需要稳定文本的消费者应看枚举字段，或设 `ROSPM_LANG=en`。CI 用英文（runner 的 locale 是 `C`）。
- 英文单复数（`1 package` / `2 packages`）用独立键或改写句式，不依赖库的复数规则；中文无此问题。
- 每个键必须同时存在于两种语言，由单元测试保证；缺失键回退英文并在 `-v` 下告警，不 panic。
- P1.5 之后新增的面向用户字符串一律走 i18n 层；review 时把裸英文字符串视为缺陷。

**实现说明**：
- 库：`rust-i18n`，资源 `crates/rospm-cli/locales/{en,zh-CN}.yml` 编译进二进制。`rospm-core` 只产出 `Message`（`Text` 原样文本，或 `Key { key, args }`），`plan` 注释 / 标题、`check` 报告的 `subject` / `expected` / `actual`、`Error`、`init --from-env` 的说明与草稿注释全部是 `Message`；CLI 启动时通过 `rospm_core::message::set_renderer` 安装一个渲染函数，`Message` 的 `Display` / `Serialize` 由它完成，未安装时显示开发者形式 `key(arg=value)`（核心库的单测看到的就是这种形式）。
- `LANGUAGE` 列表中只有 `zh*` / `en*` 条目算"匹配"，其它条目跳过；列表无匹配时继续按 `LC_ALL` → `LC_MESSAGES` → `LANG` 判断。`--lang` 只接受 `zh` / `en`。
- `--help` 的章节标题（用法 / 命令 / 参数 / 选项）通过自定义 help 模板翻译，`help` 子命令由 rospm 自己实现；但 clap 自身的解析错误（如 `error: unexpected argument`、`invalid value`）与 `[OPTIONS]` / `<COMMAND>` 这类占位符仍为英文，属已知限制。
- 英文单复数用独立键（如 `probe.workspace.one_package` / `n_packages`），未用库的复数规则。

## 5. 离线导出包格式

`manifest + data`，校验必选，签名可选，压缩可选。

```
<name>-<platform>-<date>.rospm/           # 或 .rospm.tar / .rospm.tar.zst
  rospm.toml
  rospm.lock
  bundle.toml                              # 导出元数据：目标平台、生成时间、工具版本、压缩方式
  sources/
    <workspace>/<repo>.bundle              # git bundle，导入后 `git clone` 到指定 rev
  payload/
    apt/                                   # 本地 apt 仓库：pool/ + dists/…/Packages.gz
    pixi/                                  # pixi-pack 产物（仅 pixi provider）
    docker/image.tar                       # docker save（仅 docker provider）
  SHA256SUMS                               # 必选，覆盖上述全部文件
  SHA256SUMS.sig                           # 可选，minisign 或 ssh-keygen -Y 签名
```

规则：
- `import` 先校验 `SHA256SUMS`，有 `.sig` 且用户提供公钥时校验签名；校验失败直接终止。
- 跨架构导出在 x86 上完成：apt 走 `dpkg --add-architecture` + `apt-get download <pkg>:arm64`；pixi 走 `pixi-pack --platform linux-aarch64`；docker 走 `buildx --platform linux/arm64` 后 `save`。
- 导入端走 `apply --locked --offline`，apt 源指向 `payload/apt`。

## 6. 测试矩阵

| 维度 | 取值 |
|---|---|
| 架构 | x86_64、aarch64（GitHub ARM runner，缺失时 QEMU） |
| Ubuntu / ROS | 22.04 + Humble、24.04 + Jazzy；Rolling 仅冒烟。发行版 EOL 后矩阵不缩减 |
| 提供者 | native、pixi、docker |
| 场景 | `check` → `apply --dry-run` → `apply` → `build` → `env` 后 `ros2 run` 冒烟；P2 起加 `lock` → 新容器 `apply --locked` → `verify` |

单元测试重点：清单解析与校验、拓扑排序、平台覆盖合并、锁文件读写往返、bundle 校验。

## 7. 非目标

- ROS 1、非 Ubuntu 平台、Windows / macOS
- 安装、升级或更换 Ubuntu 本身（native `apply` 只在版本匹配的主机上安装 ROS，否则报错）
- 硬件驱动、内核模块、udev 规则、固件
- CUDA / GPU 驱动版本管理（只能通过 `target.replace` 声明替代包）
- pip 包的安装与锁定（只记录）
- 替代 colcon / rosdep / vcstool / pixi / docker 的任何功能（只封装）
- Nix 路线
- 从已有环境完整还原 colcon 配置与叠加顺序（只 best-effort）

