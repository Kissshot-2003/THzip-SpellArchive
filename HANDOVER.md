# THzip-SpellArchive 交接文档

> 面向接手的开发者。读完这份文档应能：在当前机器跑起来、验证核心功能、看懂分层与数据流、
> 知道哪些已实现、哪些是占位、按路线继续开发。
>
> 最后更新：2026-12-11（本次：UI 每帧性能——归档表行集缓存、自然排序零分配并迁至
> `thzip-core::natural`（10k 排序 78.3→8.8 ms，proptest 钉等价 + `natural_sort` 基准）、
> handoff / 主题签名 / 托盘轮询挪后台唤醒线程后空闲不再自驱重绘、设置页注册表读数节流；
> 交互与无障碍——命令面板 ↑↓ 键盘导航与快捷键提示、空格切换光标行、纯字符按钮
> `accessible_name`、高对比度关粒子；此前 2026-12-10：归档表标准多选与键盘导航、条目右键菜单、
> 归档内文件夹面包屑导航、最近打开列表、归档属性窗口、文件浏览器路径编辑、
> 任务 ETA、用 EntryId 取代表格下标定位条目；此前 2026-11-26：0.2.2 收口——文件名编码打分判定与 `--name-encoding`
> 强制入口、分卷缺卷预检与 `--volume-first-index`、CLI `--password-file` 与同目录
> 密码约定、`checksum` / `verify` 子命令、主题 `homepage` 字段与 README 致谢区、
> 日语界面、7z 默认级别降为 3；随后修掉 `0x7075` 坏 CRC 被当成「UTF-8 / 置信 100」
> 的误判，并把依赖锁文件批量升到最新补丁版；此前：7 个依赖升级 PR 收口
> （zstd 0.14 / lz4_flex 0.14 / toml 1.2 / fontdb 0.24 / encoding_rs 0.8.44 /
> flate2 / crc32fast patch），体积门禁与实测数字对齐 check-size.ps1；
> 更早：Win11 右键菜单按扩展名收敛 + 多选 + 经典菜单开关、
> RAR 后端换 unrar-rs 实现真流式、代码签名通道、文档漂移修正；
> 再此前：私有远端 + CI、fuzz/差分/基准、便携模式与 CLI JSON、归档注释、主题导出、
> 任务模板、文本/图片预览、7z 分卷创建、设置 schema 5、`app.rs` 拆分、
> 10k zip 打开 328→8 ms、安装包实测；更早：项目改名、7z/tar 追加、RAR 读取、
> 多标签页、全量 i18n 等）

---

## 0. 文档地图

| 文档 | 作用 |
|---|---|
| `HANDOVER.md`（本文件） | 现状、架构、测试、坑、下一步 |
| `README.md` | 对外介绍、快速开始、能力表 |
| `ROADMAP.md` | 阶段路线图、验收标准、明确不做清单 |
| `CHANGELOG.md` | 版本变更记录 |
| `../SpellArchive 开发方案（Rust 版）v2.1.md` | 完整产品设计、安全规范、路线图、风险 |
| `docs/theme_spec.md` | `theme.toml` schema、资源 Key、回退规则 |
| `NOTICE.md` | 代码/素材/字体/同人授权边界 |
| `LICENSE` | MIT 全文 |

工程路径：仓库根目录（本文件所在处）
素材目录：原始像素画 `assets/` 不在版本控制内；仓库内已包含同步后的 `themes/` 成品素材

### 0.1 30 秒摘要

- **能做什么**：zip / 7z / tar 家族读写、RAR 读取；多标签页；zip 多方法读写（读写 Deflate64/BZip2/Zstd/PPMd/LZMA 中的大部分，见 4.1）；
  单文件流读取；AES-256；固实 7z；分卷 7z；后台预检；冲突跳过/覆盖/改名/自动编号；
  多选/排序（排序持久化）；删除/重命名/移动/批量改名/正则改名条目；创建/追加；密码；后台主题包导入；主题懒加载；托盘、右键菜单、单实例、设置持久化。
- **怎么跑**：`cargo test --workspace`（263）；`cargo clippy --workspace --all-targets -- -D warnings`；
  `cargo run -p thzip-app`；release 打包用 `scripts/package.ps1`。
- **分层红线**：`thzip-core` 零 UI 依赖；所有写盘走 `safety`；UI 只通过 Reader/Writer 和 `TaskEvent`。
- **当前风险**：RAR 只读（UnRAR 许可限制）；exe 未签名；7z 固实包无压缩字节级进度（上游库未暴露回调）。
- **工作区状态**：工作区干净；远端见 `git remote -v`；最新提交见 `git log -1`。
- **提交方式**：`main` 已开分支保护——改动必须走 PR，且 `check` / `supply-chain` /
  `differential` / `long-path` 四个检查全绿才能合。强推与删分支被禁。
  也就是说 `git push origin main` 不再可行，流程见 `CONTRIBUTING.md` 的「提交流程」。
- **下一步建议**：代码签名（需证书，见 `docs/legal/signing.md`）；handoff IPC 改 WM_COPYDATA 与
  7z 固实进度均为上游或风险阻塞，详见 `ROADMAP.md`。

---

## 1. 项目现状

### 1.1 一句话

THzip-SpellArchive 是一个 Windows 桌面归档管理器，东方 Project 同人主题只是皮肤。
当前 **zip / 7z / tar 家族可读写，RAR 可读，单文件流可读**；GUI 覆盖打开、后台预检、解压、测试、取消、
冲突跳过/覆盖/改名/自动编号、创建/追加、zip 多压缩方法与注释、7z 级别/字典、密码、后台主题包导入/导出、主题懒加载、
多标签页、主题粒子、多选与表头排序（持久化，单击 / Ctrl / Shift 标准语义 + 键盘导航）、归档内文件夹面包屑导航、条目右键菜单、最近打开列表、归档属性窗口、删除选中条目、重命名/移动/批量改名模板/正则改名（目录自动带上子项）、设置持久化（含便携模式）、双击预览、拖拽打开与悬停提示、单实例转交、
关闭到托盘、本地化托盘菜单、中英文全量界面（对话框/状态栏/任务/右键菜单）、内嵌 CJK 字体、右键菜单自检、主题热重载、日志/崩溃落盘。

### 1.2 能力矩阵

| 格式 | 读取 | 创建 | 追加 | 加密 | 备注 |
|---|---|---|---|---|---|
| zip | 是 | 是 | 是 | AES-256 | 写入 Store/Deflate/BZip2/Zstd；读取 Store/Deflate/Deflate64/BZip2/Zstd/PPMd/LZMA/XZ；zip64；同名 `~1` |
| 7z | 是 | 是 | 是 | AES-256 头加密 | 固实包；LZMA2（级别/字典可调）/COPY 写入；追加为解包重建（拒绝加密包） |
| tar | 是 | 是 | 是 | 否 | PAX / GNU longname 由 tar crate 处理；追加为解包重建 |
| tar.gz / tgz | 是 | 是 | 是 | 否 | 无 `.tar` 扩展名时探测内层 ustar |
| tar.bz2 / tbz2 / tbz | 是 | 是 | 是 | 否 | 同上 |
| tar.xz / txz | 是 | 是 | 是 | 否 | 同上 |
| tar.zst / tzst | 是 | 是 | 是 | 否 | 同上 |
| tar.lz4 / tlz4 | 是 | 是 | 是 | 否 | 同上 |
| gz / bz2 / xz / zst / lz4 | 是 | 否 | 否 | 否 | 单文件流，打开时先读一遍求大小 |
| rar | 是 | 否 | 否 | 支持 | 基于 unrar-rs（纯 Rust，Apache-2.0 + UnRAR 许可）；支持多卷（从任意卷打开）；**条目流式解码**，内存与条目大小无关 |
| 分卷 `.7z.001` | 是 | 否 | 否 | 同主包 | 读取时按字节拼接成逻辑流；从任意卷号打开都可 |

### 1.3 代码规模与提交状态

- Rust 约 26700 行（含测试；fuzz 目标另计约 100 行）。
- 最新提交：以 `git log -1` 为准（本文件不再记录哈希，避免文档漂移）。
- 初始提交：`36842a2 feat: 初始化 SpellArchive Rust 工程骨架与主题系统`
- 工作区干净；近期已提交：项目改名并迁移旧配置、结构化错误码、正则改名、结构化日志、预检/失败详情、快捷键、窗口大小持久化、7z/tar 家族追加。
- 接手第一件事：`git status` → 跑测试 → 按路线图选下一项。

---

## 2. 快速开始

### 2.1 环境

- Windows 10/11 x64
- Rust stable（当前验证 1.99.1；`rust-version = 1.93`，edition 2024）
- MSVC Build Tools（`zstd` 需要 C 编译；其余主要是 Rust）
- 可选：系统 `7z`、`tar` 仅用于手工构造测试包

### 2.2 命令

```powershell
cd <仓库根目录>   # 含 Cargo.toml 的那一层

cargo test --workspace                 # 263 个测试
cargo clippy --workspace --all-targets -- -D warnings

# 差分测试：先安装固定版 7-Zip，再指向其 exe
powershell -File scripts/install-7zip-ci.ps1
$env:THZIP_7Z = "$env:ProgramFiles\7-Zip\7z.exe"
cargo test -p thzip-core --test differential

# 基准（criterion）
cargo bench -p thzip-core

# fuzz 目标只做编译检查；真正跑需要 nightly + cargo-fuzz（见 fuzz/README.md）
cargo check --manifest-path fuzz\Cargo.toml

cargo run -p thzip-app                 # GUI
cargo run -p thzip-app -- <归档>        # 启动并直接打开

cargo run -p thzip-cli -- sniff <文件>
cargo run -p thzip-cli -- list <归档>
cargo run -p thzip-cli -- test <归档>
cargo run -p thzip-cli -- extract <归档> <目标目录> [--force|--rename|--number] [--password <pw>]
cargo run -p thzip-cli -- pack <输出> <输入...> [--store] [--method <deflate|bzip2|zstd>] [--7z-level <0-9>] [--7z-dict <MiB>] [--force] [--append] [--password <pw>]
```

`--method` 只影响 zip；`--7z-level` / `--7z-dict` 只影响 7z；`--store` 优先。

`pack` 的输出扩展名决定容器：

- `.zip`
- `.7z`
- `.tar`
- `.tar.gz` / `.tgz`
- `.tar.bz2` / `.tbz2` / `.tbz`
- `.tar.xz` / `.txz`
- `.tar.zst` / `.tzst`
- `.tar.lz4` / `.tlz4`

`--append` 支持 zip / 7z / tar 家族；`--password` 只支持 zip / 7z；`--store` 对 zip 是 Store、对 7z 是 COPY，
tar 家族忽略。

### 2.3 环境验收

1. GUI 能开；左上角是灵梦头像，工具栏有图标。
2. 主题下拉有 5 项：灵梦 / 魔理沙 / 早苗 / 琪露诺 / 素体。
3. 打开 zip、7z、tar.gz、单文件 `.gz`，条目真实显示。
4. 解压：选目录 → 预检弹窗 → 开始 → 进度/速度正确；运行中可取消。
5. 创建：添加文件夹 → 输出 `.zip` / `.7z` / `.tar.gz`，任务完成后用 `thzip list` 读回。
    zip 再分别选 Deflate / BZip2 / Zstd 各建一次。
6. 加密：zip / 7z 勾选 AES-256 创建；无密码打开 7z 包头会提示密码。
7. 设置：切主题/语言后退出重开，设置应保持（`%APPDATA%\THzip-SpellArchive\prefs.toml`）；
   点表头换排序后重启，排序方向保持。
8. 拖拽：把归档拖进窗口应直接打开；拖目录应切换左侧浏览目录；多文件拖入有忽略提示。
9. 归档表点“全选”后解压只处理选中项；点表头可切换排序（名称使用自然序）。
10. 解压到已有文件时，四种冲突策略（跳过/覆盖/改名/自动编号）行为正确。
11. 解压出的文件修改时间应等于归档内记录时间。
12. `cargo test --workspace` 263 通过；clippy 无告警。

---

## 3. 架构

### 3.1 工作区

```text
spell_archive/
├── Cargo.toml                 # workspace，resolver 3，edition 2024
├── rust-toolchain.toml
├── LICENSE / NOTICE.md / README.md
├── HANDOVER.md                # 本文件
├── docs/theme_spec.md
├── scripts/sync-themes.ps1    # assets → themes/<skin>/png
├── themes/{reimu,marisa,sanae,cirno}/
│   ├── theme.toml
│   └── png/
├── crates/
│   ├── thzip-core/            # 零 UI 依赖
│   ├── thzip-app/             # egui + eframe
│   └── thzip-cli/             # 复用 core
└── target/
```

### 3.2 分层规则（不要破坏）

1. `thzip-core` 不得出现 `egui` / `eframe` / UI 概念。
   验证：`cargo tree -p thzip-core | Select-String egui` 必须为空。
2. UI 不直接调用具体压缩库，只通过 `ArchiveReader` / `ArchiveWriter`。
3. 所有写盘必须经过 `safety` 层：解压用 `ExtractDirSink`，归档创建用 `ArchiveWriter`
   （内部 `AtomicFile`），禁止直接 `File::create` 目标。
4. 重活全部在后台 worker；UI 只处理 `TaskEvent`。
5. 后台 worker 必须经过 `task::worker::guarded`，畸形包 panic 不能带崩进程。

### 3.3 后端模块

| 文件 | 职责 |
|---|---|
| `backend/mod.rs` | `sniff_file` / `classify` / `open` / `create_writer(_with)` / `create_writer_append` |
| `backend/common.rs` | zip/7z/tar 共用的冲突与重解析点检测 |
| `backend/decoder.rs` | tar 与单文件流共用的解压读取器 |
| `backend/zip.rs` | zip 读取：中央目录、名字编码、预检、流式解压、AES、CRC；LZMA 自解码；不支持方法预检跳过 |
| `backend/zip_write.rs` | zip 创建/追加：Store/Deflate/BZip2/Zstd、AES-256、zip64、原子替换 |
| `backend/rewrite.rs` | 删除 / 重命名 / 移动条目：保留项解到临时目录→按最终名字写新包→原子替换；含重名与目录自嵌套校验 |
| `backend/rar.rs` | RAR 读取：unrar-rs 列表 / 预检 / 解压 / 测试、密码、固实包、多卷、**流式解码**（`copy_to` 直连 sink） |
| `backend/sevenz.rs` | 7z 读取：固实包、AES、单条提取、空根目录过滤 |
| `backend/sevenz_write.rs` | 7z 创建：LZMA2（级别/字典可调）/COPY、AES-256 头加密 |
| `backend/tar.rs` | tar 家族读取：6 种容器、PAX/GNU longname、跳过链接 |
| `backend/tar_write.rs` | tar 家族创建：6 种容器、流式进度、取消 |
| `backend/stream.rs` | 单文件流读取：gz/bz2/xz/zst/lz4 |
| `backend/name_codec.rs` | zip 名字 UTF-8 → GBK / Shift-JIS 择优 |
| `backend/volume.rs` | `.7z.001` 识别、收集（缺卷列出卷号）与 `MultiVolumeReader` 拼接 |

### 3.4 `thzip-app` 模块

| 文件 | 职责 |
|---|---|
| `main.rs` | 单实例、日志初始化、窗口参数、启动参数/目录 |
| `app.rs` | 状态、事件泵、任务表、标签页、打开/解压/创建、预检、设置保存、拖拽、热重载轮询 |
| `app/state.rs` | UI 状态类型：排序键、标签页、任务视图、打包状态、改名对话框与错误枚举、行缓存键 `RowsKey` |
| `app/filter.rs` | 搜索匹配（子串 / 通配 / `re:` 正则）、行集缓存与筛选全选；自然排序在 `thzip-core::natural` |
| `app/pack.rs` | 打包对话框、模板应用/保存/删除、输出格式识别 |
| `app/relocate.rs` | 重命名/移动/批量模板/正则改名、失败摘要 |
| `app/tests.rs` | 排序、搜索与改名单元测试 |
| `prefs.rs` | schema 10 配置（含排序键、窗口大小与位置、列宽、最近打开、打包模板）、handoff、日志路径 |
| `logging.rs` | 文本日志 + panic hook，5 MiB 轮转 |
| `i18n/mod.rs` | zh-CN / en-US 全量文案 + 主题覆盖 + 标准术语开关 + `{name}` 占位符格式化 + 完整性测试 |
| `i18n/errors.rs` | `FailReason` 的中文/英文翻译；密码相关标记 |
| `i18n/warnings.rs` | `PlanWarning` / `Conflict` 的中文/英文翻译；预检列表上限 |
| `theme/{mod,loader}.rs` | 主题扫描、纹理路径解析、按需解码、九宫格切片、签名轮询、主题目录定位 |
| `wake.rs` | 后台唤醒线程：handoff / 主题签名 / 托盘事件探测，有变化才 `request_repaint` |
| `tray.rs` | 托盘图标与本地化菜单 |
| `shell_menu.rs` | HKCU 右键菜单：**按归档扩展名注册**（12 种）、多选批量传参、文件夹与文件夹空白处、Win11 经典菜单恢复开关、`SHChangeNotify` 刷新 |
| `ui/*` | 工具栏、标签栏、文件浏览、归档表、任务行、预检/密码/打包对话框、设置、进度条、拖拽遮罩 |

### 3.5 启动顺序

```text
main
 ├─ SingleInstance::new("THzip-SpellArchive.v1")
 │   └─ 非首实例：把启动参数写入 handoff.txt → 激活已有窗口 → 退出
 │   └─ 旧版仍在运行：写入旧 AppData handoff → 激活旧窗口 → 退出（改名过渡）
 └─ run_native（首实例）
     └─ ThzipApp::new
         ├─ install_cjk_fonts          # simhei.ttf → Deng.ttf
         ├─ Prefs::load()              # %APPDATA%\THzip-SpellArchive\prefs.toml（schema 10）
         ├─ ThemeStore::load()         # 扫描主题 + 解析纹理路径（不解码）
         ├─ 按 prefs.theme 选中主题
         ├─ themes.ensure_loaded(ctx)  # 只解码当前主题的 PNG
         ├─ 恢复 locale / prefer_standard / show_hint / last_dir / sort
         ├─ themes.apply(ctx)          # Dark + all_styles_mut
         ├─ TaskRunner::new(2)         # 两条后台 worker
         ├─ Tray::new(&tr)             # 托盘图标 + 本地化菜单
         ├─ wake::spawn(&ctx)           # handoff / 主题签名 / 托盘事件探测线程
         ├─ shell_menu::refresh_if_installed()  # 修正旧 exe 路径
         ├─ refresh_dir()              # 左侧本地文件列表
         └─ apply_startup(request)     # 打开 / 解压动词 / 添加到 zip
```

### 3.6 每帧顺序

```text
App::ui(root_ui)
 ├─ close_requested → CancelClose + 隐藏（托盘存在且未退出时）
 ├─ 处理 dropped_files            # 目录 → navigate；文件 → open_path
 ├─ poll_tray()                    # 菜单事件：显示 / 隐藏 / 退出（帧内排空全局通道）
 ├─ drain_wake()                   # 取走唤醒线程转交的 handoff 请求与主题变化通知
 ├─ tick()                        # 排空 TaskEvent + 速度估算
 ├─ hint_banner  → Panel::top
 ├─ top_bar      → Panel::top
 ├─ tab_bar      → Panel::top（多归档标签页）
 ├─ status_bar   → Panel::bottom
 ├─ file_browser → Panel::left
 ├─ task_panel   → Panel::bottom
 ├─ archive_view → CentralPanel
 ├─ dialogs      → Window（预检 / 密码 / 打包；需要 ctx）
 ├─ settings     → Window（需要 ctx）
 ├─ commands     → 命令面板 Window
 ├─ drag_overlay → Foreground 图层（拖拽悬停提示）
 ├─ maybe_save_settings()         # 变更后 400ms 防抖落盘
 └─ request_repaint_after：有任务/设置 33ms；空闲长睡
   （handoff / 主题签名 / 托盘轮询在 wake.rs 线程里，有变化才叫醒；
    粒子等帧内主动申请的短重绘由 egui 取最小值，不受影响）
```

面板必须按“先 top/bottom，再 left/right，最后 CentralPanel”的顺序挂到同一个 root `Ui`。

### 3.7 数据流

打开：

```text
按钮 / 启动参数 / 双击 / 拖拽
 └─ TaskRunner::submit(TaskOp::Open)
     └─ worker: backend::open(path, password?)
         ├─ PasswordRequired → TaskEvent::NeedPassword → 密码框 → 重新提交
         └─ Ok(reader) → TaskEvent::Opened { entries, Arc<Mutex<Box<dyn ArchiveReader>>> }
```

解压 / 测试：

```text
UI 选目标目录
 └─ TaskOp::Plan { reader, ids, target, limits }   # 后台 worker 预检
     └─ TaskEvent::PlanReady { plan, target }
         └─ 预检弹窗：条目数 / 总大小 / 最大文件 / 冲突 / 剩余空间 / 加密
             └─ DecisionTable { 跳过已有 | 覆盖已有 }
             └─ TaskOp::Extract { reader, plan, decisions, limits }
                 ├─ worker: ExtractDirSink + ProgressSink
                 └─ TaskEvent::{Started, Progress, Finished, Failed} → UI

完整性测试：TaskOp::Test { reader, limits } + VerifySink
```

创建 / 追加：

```text
打包弹窗：添加文件 / 文件夹、输出路径、格式由扩展名决定、仅存储、AES、追加
 └─ TaskOp::Pack { output, inputs, kind, method, append, password }
     ├─ worker: scan_inputs
     ├─ create_writer_with / create_writer_append
     ├─ write_entries（累计进度）
     └─ PackFinished { report } / Failed
```

主题包导入：

```text
设置页选择 zip
 └─ TaskOp::InstallTheme { archive, target, limits }
     ├─ worker: backend::open → 检查 <主题目录>/theme.toml
     ├─ reader.plan（冲突默认 Skip）→ ExtractDirSink
     └─ ThemeInstalled { report } / Failed → UI 提前下一次热重载
```

---

## 4. 格式支持细节

### 4.1 zip

读取：

- `zip = 4.6`，启用 `deflate`、`deflate-flate2-zlib-rs`、`deflate64`、`bzip2`、`zstd`、`ppmd`、`aes-crypto`。
- ≤ 8 MiB 的包整包读入 `Cursor<Vec<u8>>` 再解析：避免逐条目 `seek`，10k 列表约 8 ms；
  更大的包回退 `BufReader<File>`。`ZipArchive` 的源类型统一为 `Box<dyn Read + Seek + Send>`。
- 名字用 `name_raw()` + `name_codec` 还原，不直接吃 CP437。
- 支持 AES 解压；AES 条目 CRC 字段为 0，读取时置 `crc32=None`，避免误报。
- `plan()` 负责路径净化、冲突、重解析点、超长、链接、可疑显示名。
- 解压走 64 KiB 流式读取 → `ExtractDirSink`（预算 + CRC + 原子写）。
- 同名/大小写冲突自动 `~1` 改名。
- LZMA（方法 14）由 `lzma-rust2` 自行解码：zip crate 的解压器不识别 ZIP 内部 LZMA 头。
  解析 2 字节版本 + 2 字节属性长度 + 5 字节属性后再喂给 `LzmaReader::new_with_props`；
  字典上限 512 MiB，超过直接拒绝。
- XZ（方法 95）由 `liblzma` 解码，内存上限 512 MiB。
- **加密条目一律交给 zip crate 处理**：WinZip AES 条目的 compression method 记作 99，
  真实压缩方法在 0x9901 extra field 里；zip crate 解析时用真实方法覆盖 99，
  再按「先 AES 解密、再按真实方法解压」走完。因此 AES + LZMA / AES + XZ
  这类组合现在能正常解开（依赖其 `lzma` / `xz` feature）。
  未加密的 LZMA/XZ 仍走本项目自己的解码器——字典上限与进度策略由本项目掌握。

写入：

- Store / Deflate / BZip2 / Zstd；zip64 大文件；本地 DOS 时间（Windows 用 `FileTimeToLocalFileTime`）。
- GUI 打包弹窗对 zip 提供压缩方法下拉框，对 7z 提供压缩级别与字典大小；CLI 用
  `pack --method deflate|bzip2|zstd` 与 `--7z-level` / `--7z-dict`。
- 追加：复制原包到临时文件 → `ZipWriter::new_append` → 原子替换；拒绝大小写重名与加密包（避免明文混入）。
- AES-256：`with_aes_encryption(AesMode::Aes256, …)`；密码走 `SecretString`。
- 追加模式不允许设置新密码。

### 4.2 7z

读取：

- `sevenz-rust2 = 0.24.2`（MSRV 1.93；已启用 `deflate` / `zstd` / `lz4` features）。
  0.20.2 会把无流目录写成 K_ANTI 反条目，升级后已修复；写入时显式带 Windows 属性（目录 0x10 / 文件 0x20）。
- LZMA/LZMA2/PPMd/BZip2/Deflate/Zstd/LZ4 由 crate 支持。
- 固实包：跳过未选条目时必须把子流 drain 掉，否则后续条目错位。
- AES-256 头加密：无密码 `open` 返回 `PasswordRequired`。
- 空名字根目录条目会过滤，`EntryId` 重新连续编号。
- 单条提取已有测试。

写入：

- `ArchiveWriter` + `push_archive_entry`；默认 LZMA2，`Method::Store` 时 COPY。
- `SevenZOptions { level, dict_size }` 控制 LZMA2 压缩级别（0–9，默认 6）与字典
  （0 = 自动）；GUI 打包对话框和 CLI `--7z-level` / `--7z-dict` 均可用。
- 有密码时 `AesEncoderOptions` + `set_encrypt_header(true)`。
- 追加：`create_writer_append` 解出全部条目到临时目录后重建 7z 并原子替换；加密包直接拒绝（`EncryptedRewrite`），新条目保持未加密。使用调用方的 cancel 与 Limits，并沿用 GUI/CLI 的 7z 级别/字典参数。
- 固实块仍未暴露（sevenz-rust2 0.20 的逐条写入 API 只能非固实）。

### 4.3 tar 家族与单文件流

读取：

- `tar` + flate2 / bzip2 / lzma-rust2（XzReader）/ zstd / lz4_flex。
- PAX、GNU longname、hardlink 由 tar crate 处理；符号链接/硬链接/特殊文件计划为 Skip。
- 文件名没有 `.tar` 时，解压前 1 KiB 判断内层是否 `ustar`，是则升级为对应 Tar 容器。
- 单文件流条目名去掉压缩扩展名：`note.txt.gz` → `note.txt`。
- 单文件流打开时先解压一遍求大小，解压时再次读取（见技术债）。

写入：

- tar / tar.gz / tar.bz2 / tar.xz / tar.zst / tar.lz4。
- 文件权限按只读属性映射 444/644，目录 555/755；文件与目录 mtime 取源 metadata。
- 追加：`create_writer_append` 先把现有条目解到临时目录，再重建容器并写回，使用调用方的 cancel 与 Limits；最后由
  `AtomicFile` 原子替换；包含符号链接等无法保留的条目时拒绝追加（`AppendUnsupportedEntries`）。
- 不支持加密。

### 4.4 RAR

读取：

- `unrar-rs = 0.15`（纯 Rust RAR 解码器，Apache-2.0 + UnRAR 条件，见 `third_party/unrar-rs-license.txt`）。
  固定 `default-features = false, features = ["crypto-rust"]`：默认 feature 走 `aws-lc-rs`，
  需要 NASM 才能编译；`crypto-rust` 走纯 Rust 的 aes/cbc/hmac，构建链更简单。
- 列表使用 `open_for_listing()`；解压/测试使用 `open_for_processing()` 顺序处理。
- 只读：不支持创建、追加；多卷 RAR 会自动定位第一卷。
- 密码：`Archive::with_password`；缺密码/错密码映射为 `PasswordRequired` / `BadPassword`。
- 固实包：顺序读取，未选条目用 `skip()` 推进，不会错位。
- 小于 512 MiB 的条目用 `read()`；更大的条目用 `extract_to` 落到临时文件再分块喂给 sink，避免内存峰值。
- 条目 CRC 来自 RAR 头，写入 `crc32`；`ExtractDirSink` 仍会二次校验。

写入：不支持。

---

## 5. 核心接口

### 5.1 条目

```rust
pub type EntryId = u32;                 // 同一 open 内稳定

pub struct ArchiveEntry {
    pub raw_name: Arc<[u8]>,            // 落盘以它为准
    pub display: Arc<str>,              // 仅 UI；应经 name_codec + display_guard
    pub kind: EntryKind,                // File / Dir / Symlink / Hardlink / Other
    pub size: u64,
    pub packed: Option<u64>,            // 固实 7z/stream 为 None
    pub crc32: Option<u32>,
    pub mtime: Option<SystemTime>,       // zip/RAR=本地墙钟，7z=UTC，tar=UTC
    pub encrypted: bool,
    pub method: Method,
}
```

禁止用文件名定位条目（zip 允许重名），一律使用 `EntryId`。

### 5.2 解压契约

```rust
pub trait ArchiveReader: Send {
    fn kind(&self) -> ArchiveKind;
    fn entries(&self) -> &[ArchiveEntry];
    fn is_solid(&self) -> bool;
    fn plan(&self, ids: &[EntryId], target: &Path, limits: &Limits) -> Result<ExtractPlan, ArchiveError>;
    fn extract(&mut self, plan: &ExtractPlan, decisions: &DecisionTable,
               cancel: &CancelToken, sink: &mut dyn ExtractSink) -> Result<ExtractReport, ArchiveError>;
    fn test(&mut self, limits: &Limits, cancel: &CancelToken, sink: &mut dyn ExtractSink) -> Result<ExtractReport, ArchiveError>;
}
```

`ExtractSink::on_data` 是唯一写盘/计数点；预算、进度、CRC 都挂这里。
所有条目结束后后端调用 `ExtractSink::finish()`，用于恢复目录 mtime。

### 5.3 创建契约

```rust
pub trait ArchiveWriter: Send {
    fn add(&mut self, src: &Path, name_in_archive: &str, method: Option<Method>,
           cancel: &CancelToken, progress: &dyn Fn(u64)) -> Result<(), ArchiveError>;
    fn add_dir(&mut self, name_in_archive: &str) -> Result<(), ArchiveError>;
    fn set_comment(&mut self, text: &str) -> Result<(), ArchiveError>;
    fn finish(self: Box<Self>) -> Result<FinishReport, ArchiveError>;
}
```

- `writer::scan_inputs`：目录递归、空目录条目、跳过符号链接、大小写重名拒绝。
- `writer::write_entries`：统一进度（全部输入累计字节）。
- 所有写入器都使用 `AtomicFile`，取消/出错时临时文件自动删除，原目标不变。

### 5.4 任务

```rust
pub enum TaskOp {
    Open { path, password },
    Plan { reader, ids, target, limits },
    Extract { reader, plan, decisions, limits },
    Test { reader, limits },
    Pack { output, inputs, kind, method, append, password },
    Rewrite { path, kind, remove, rename, limits },
    InstallTheme { archive, target, limits },
}
```

事件：`Opened` / `NeedPassword` / `PhaseChanged` / `Started` / `Progress` /
`Warning` / `NeedDecision` / `PlanReady` / `EntryFailed` / `Finished` /
`PackFinished` / `Rewritten` / `ThemeInstalled` / `Failed`。

### 5.5 错误

`ArchiveError` 负责流程级错误（打开、密码、限额、取消、IO、Unsupported）；
`SinkError` 负责写盘/预算错误。逐条失败进入 `ExtractReport.failed`，不中断整包。

两者的载荷都是 `FailReason`（错误码 + 路径/条目 ID 等参数），不再带预翻译文案。
`ArchiveError::reason()` 返回可跨线程、可克隆的 `FailReason`；GUI 用
`i18n::errors::reason(locale, &reason)` 翻译，CLI/日志继续用 `Display` 的中文兜底。

---

## 6. 安全设计

### 6.1 路径与显示名

- `safety::path_sanitize`：拒绝 `..`、绝对路径、盘符、ADS、Windows 保留名、
  尾随点/空格、超深/超长路径；`resolve_under` 保证最终路径在目标目录内。
- `safety::display_guard`：把 U+202E 等 bidi/零宽字符替换为可见标记，UI 标记“伪装”。
- 解压落盘前检测 junction/symlink（重解析点），拒绝顺着链接写出去。
  检测覆盖**整条祖先链**：从解压根目录逐级向下校验，每一级都查重解析点，
  并逐级创建（不用 `create_dir_all`）。只查直接父目录是不够的——直接父目录
  不存在时检查必然通过，随后的建目录却会穿过祖先链接越出解压根目录。
- 重写 / 追加 / RAR 大条目暂存目录走 `safety::TempDir`：`create_dir` 独占创建，重名则换随机后缀重试，
  `Drop` 自动递归清理；避免复用可预测路径的本地竞态。

### 6.2 限额

`Limits` 三档预设（严格/默认/宽松），默认值：

- 总量 20 GiB、单条 8 GiB、条目 200,000
- 压缩比上限 200：预检阶段用 `packed` 计算，压缩后 ≥ 1 MiB 且超过阈值时标记
  `PlanWarning::BombSuspected` 并拒绝该条目（固实包无 packed，跳过）。
- 路径深度 64、长度 32767
- 字典 512 MiB：写入 `ExtractPlan.limits`，zip 的 LZMA/XZ 解码器按此上限校验

`Budget` 在 `ExtractDirSink` 内执行总量/单条/条目数限制，触发即 `SinkError::Limit`。

### 6.3 原子写

`AtomicFile`：同目录临时文件 + `ReplaceFileW` / `MoveFileExW`。
覆盖已有文件必须走它；失败/取消时原文件保持不变。
`AtomicFile` 同时实现 `Write + Seek`，供 zip / 7z / tar 写入器复用。
`ExtractDirSink` 在 commit 成功后用 `set_mtime` 把归档时间写回文件；失败不阻断解压。

### 6.4 密码

- `SecretString` 内部 `Zeroizing<String>`，Debug 打码。
- 密码只通过 `TaskOp` / `ArchiveWriter` 传递，不写日志、不落盘。
- 7z 头加密 / RAR 加密无密码时 `PasswordRequired` → GUI 密码框重试。

### 6.5 取消与崩溃

- `CancelToken` 每 64 KiB / 每条目检查；压缩解码内部也会检查。
- worker 使用 `catch_unwind`；release profile 保持 `panic = "unwind"`。
- GUI 取消按钮只写 token，不阻塞 UI；worker 返回 `Cancelled`。

---

## 7. GUI 实现要点

### 7.1 egui 0.37 是 Ui-first

| 旧写法 | 0.37 写法 |
|---|---|
| `fn update(&mut self, ctx, frame)` | `fn ui(&mut self, ui: &mut egui::Ui, frame)` |
| `TopBottomPanel::top("x").show(ctx, …)` | `egui::Panel::top("x").show(ui, …)` |
| `SidePanel::left("x")` | `egui::Panel::left("x")` |
| `CentralPanel::show(ctx, …)` | `CentralPanel::show(ui, …)` |
| `.default_height / .min_height` | `.default_size / .min_size / .exact_size` |
| `ctx.set_style(...)` | `ctx.all_styles_mut(...)` |
| `ctx.set_visuals(v)` | `ctx.set_visuals_of(Theme::Dark, v)` 或 `all_styles_mut` |
| `Window::show(ctx, …)` | 仍是 `ctx` |

### 7.2 表格

`egui_extras::TableBuilder`，不要手工 `add_sized` 拼表头。
列宽：名称 280（可裁切）、大小 84、压缩后 84、比率 60、方法 72、修改时间 110、标记 remainder。

- 表头按钮可排序（名称/大小/压缩后/比率/方法/时间），再点一次反向；名称使用自然序。
- 选中集合是 `BTreeSet<usize>`：单击单选、Ctrl 切换、Shift 从锚点按**可见顺序**连选；
  ↑ / ↓ / Home / End / PageUp / PageDown 移动光标，按住 Shift 扩展或收缩，
  Enter 预览，Ctrl+C 复制名称；“全选/清空”作用于当前搜索结果（含当前文件夹过滤）。
- 行级交互挂在 `TableRow::response()` 上（表开启 `Sense::click`），右键菜单在闭包里只记录动作，
  表格循环结束后统一执行，避免在借用 `entries` 时改 `app`。
- 解压时若选中集合非空，只解压这些条目；否则解压全部。
- “删除选中”会重写归档（zip/7z/tar 家族，未加密），完成后自动重新打开。
- “重命名…”只处理单个条目，输入完整归档内路径；“移动…”把全部选中条目移到输入的文件夹（空 = 根目录）。
- “批量改名…”使用模板：`{name}` 原名、`{n}` 序号、`{ext}` 扩展名；不写 `{ext}` 时自动保留原扩展名，
  父目录不变；选中目录时子条目跟着目录换前缀。
- “正则改名…”只对文件名部分做正则替换（`regex` crate），支持 `$1` / `${name}` 分组引用与忽略大小写；
  非法正则在对话框内提示，选中目录时子条目同样跟随。
- 选中目录时，重命名/移动会自动把该目录下所有子条目的路径一起改掉；
  前后端都会校验重名、`..`/绝对路径与“把目录移入自身”。
- 四项操作共用后台 `TaskOp::Rewrite`，先关 reader 释放句柄，再由 `AtomicFile` 原子替换。

### 7.3 任务行

固定列宽：名称 240 / 速度 96 / 状态 120 / 取消 24，间距共用；
`bar_width` 每帧算一次供所有行使用。名称和状态都 `.truncate()`。
解压 / 主题导入完成后，任务详情悬停会列出前 5 条失败原因（条目 ID + 结构化错误翻译）。

### 7.4 符阵进度条

```rust
let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(lit, 1.0));
let fill_rect = Rect::from_min_max(rect.min, pos2(rect.left() + rect.width() * lit, rect.max.y));
painter.add(Shape::image(fill.id(), fill_rect, uv, WHITE));
```

UV 与目标矩形必须同时按比例裁剪；只裁 UV 会把左侧比例拉伸到整条。
逐格模式：`lit = round(ratio * 10) / 10`。
底图若配置 `[resource_nine_patch]` 则走九宫格；绘制矩形边缘吸附物理像素。

### 7.5 对话框

- 预检在后台 `TaskOp::Plan` 执行，完成后 `TaskEvent::PlanReady` 弹窗；不会卡住 UI。
- 预检内容：条目数、总大小、最大单文件、冲突、警告、剩余空间、加密提示；
  冲突与警告可展开查看前 12 条详情（条目 ID、路径、原因），文案随语言切换；
  冲突策略：跳过已有 / 覆盖已有 / 保留已有并改名（`a~1.txt`）/ 自动编号（`a (1).txt`）。
  目录条目冲突时不改名，避免子条目仍写旧路径。
- 密码：打开任务返回 `NeedPassword`，或失败原因 `is_password_related()` 为真时弹出。
- 打包：添加文件/文件夹、输出路径、扩展名决定格式、仅存储、AES、追加；
  zip 显示压缩方法，7z 显示压缩级别与字典大小，其他格式不显示这两组参数；
  非 zip 禁用追加；非 zip/7z 禁用加密；输出已存在需二次确认。

### 7.6 托盘与关闭行为

- `tray.rs`：`tray-icon` + `muda` 菜单（显示主窗口 / 隐藏主窗口 / 退出）。
- 图标优先读 `themes/reimu/png/avatar.png`，找不到用红色 32×32 占位。
- 有托盘时点窗口关闭按钮会 `CancelClose` 并 `Visible(false)`；托盘"退出"才真正关闭。
- 双击托盘图标恢复窗口；托盘菜单事件排空仍在 UI 帧里（`Tray::poll`），
  但"有没有事件"由 `wake.rs` 线程探测全局通道（只查 `len()` 不消费），
  空闲时窗口长睡也能被托盘点击唤醒。
- 第二实例 handoff 也会自动显示窗口（隐藏状态下可用）。

### 7.7 设置持久化

- 路径：默认 `%APPDATA%\THzip-SpellArchive\prefs.toml`（没有 APPDATA 时退回当前目录）。
- 便携模式：exe 同目录有 `portable.flag` 或 `themes/` 时写 `<exe 目录>\config\prefs.toml`；
  日志与 handoff 同目录；首次便携启动从 `%APPDATA%\THzip-SpellArchive` 迁移一次。
  带 `unins000.exe` / `unins000.dat` 的 Inno 安装版不算便携，继续用 `%APPDATA%`。
- 改名迁移：新路径不存在时读取旧 `%APPDATA%\SpellArchive\prefs.toml`，解析后立即写入新路径；
  旧文件保留不删除，便于回退。
- 当前 schema 10；字段：`theme`、`locale`、`prefer_standard`、`show_hint`、`close_to_tray`、
  `last_dir`、`sort_key`、`sort_asc`、`window_size`、`window_pos`、`column_widths`、
  `pack_templates`、`limits`、`reduce_motion`、`high_contrast`、`only_anomalies`、
  `remember_password`、`recent_archives`、`flat_view`、`column_visibility`、
  `restore_session`、`session_tabs`、`bookmarks`、`history`、`preview_pane`。
- `session_tabs` 只在启动恢复时打开实际存在的文件；内层归档的临时路径不入列。
  活动标签页排在首位，恢复时倒序打开，最后回到原来的活动页。
- 归档文件被外部改动时：`wake.rs` 线程每秒 stat 一次当前包，变更标志由 UI 在空闲时消费
  并自动重载；`set_archive_watch` 在打开/切页/关页时同步观察目标并清旧标志，
  避免本程序自己的重写触发多余重载。
- schema 1–4 读取时自动升级到 5（缺失字段由 serde default 补齐）；schema 10 起新增字段同样由 default 补齐。
- `pack_templates` 只保存格式 / 压缩参数，**绝不保存密码**。
- `window_size` 在启动时作为 `NativeOptions.inner_size` 恢复；只存尺寸不存位置，避免换显示器后
  窗口跑出屏幕。拖动窗口后 400ms 防抖写盘。
- 变更后 400ms 防抖，用 `AtomicFile` 写入；表头排序切换也会触发保存。
- 最近打开列表最多 10 条（最新在前），只在打开成功后写入；菜单里可一键清空。
  空状态页额外展示前 5 条。它只是导航入口，不会自动打开任何文件。
- 语言切换必须同时改 `app.locale` 和 `app.tr.locale`（曾因只改前者导致界面语言不变），
  并调用 `rebuild_tray` 重建托盘菜单、重置状态栏文案；若右键菜单已安装，按新语言重新注册。

### 7.8 资源管理器右键菜单

- `shell_menu.rs` + `winreg`，只写 HKCU，不需要管理员。
- 文件动词：打开、解压到当前文件夹（`--extract-here`）、解压到单独文件夹（`--extract-to`）、
  添加到 zip（`--add`）；目录动词：添加到 zip。
- 第二实例通过 `handoff.txt` 转交“意图 + 路径”，第一实例执行同样动作。
- 注册在 `Software\Classes\*\shell\THzip-SpellArchive*` 与
  `Software\Classes\Directory\shell\THzip-SpellArchive.AddToZip`；命令形如 `"<exe>" --extract-here "%1"`。
- 设置页复选框实时读取注册表状态；勾选安装、取消卸载。
- 启动时 `refresh_if_installed` 会把已安装菜单的 exe 路径改成当前进程路径，并按当前语言刷新菜单文案；
  exe 移动/升级后不会指向旧位置。
- 改名迁移：若新键不存在但检测到旧 `SpellArchive*` 键，先按新名安装，再删除旧键；
  旧键列表在 `shell_menu.rs` 的 `LEGACY_*` 常量里。
- 菜单文案来自 `i18n::builtin(locale, TextKey::Shell*)`，切换语言时自动重装。
- Win11 默认收进“显示更多选项”。

### 7.9 主题热重载

- `theme::loader::signature()` 返回主题文件 `(数量, 最新 mtime)`。
- 探测在 `wake.rs` 后台线程每秒跑一次（stat 约 120 个文件不再占 UI 帧）；
  签名变化时置脏标志并 `request_repaint`，UI 帧的 `drain_wake` 看到 flag 才
  重新 `ThemeStore::load`，按主题 id 恢复选中，对当前主题调用 `ensure_loaded`
  再 `tr.set_theme` + `themes.apply(ctx)`，状态栏提示“主题文件已重新加载”。
- 纹理按主题懒加载：启动和热重载只解码当前主题，切换主题时才解码目标主题。
- 没有引入文件监听依赖；代价是后台线程每秒 stat 一次主题目录。
- 新增主题目录、修改 `theme.toml` 或替换 PNG 都会触发。

### 7.10 Windows 资源

- `crates/thzip-app/build.rs` 使用 `winresource`：嵌入 `icon.ico`、`app.manifest` 和版本字符串。
- `icon.ico` 由 `themes/reimu/png/avatar.png` 经 ImageMagick 生成（16~256 多尺寸）。
- `app.manifest` 声明 PerMonitorV2 DPI、longPathAware、Win10/11 supportedOS。
- `main.rs` 用 `cfg_attr(not(debug_assertions), windows_subsystem = "windows")`：
  debug 保留控制台，release 不弹黑框。
- `build.rs` 修改后需重新编译；`cargo:rerun-if-changed` 已覆盖图标与 manifest。

### 7.11 拖拽悬停提示

- `ui::drag_overlay` 读取 `raw.hovered_files`，在 `Order::Foreground` 图层画半透明遮罩、
  accent 边框和“松开以打开归档 / 浏览文件夹”提示。
- 不拦截鼠标事件；drop 仍由 `App::ui` 开头统一处理。
- 多文件拖入时每个归档各开一个标签页。

### 7.12 字体

`install_cjk_fonts` 先挂内嵌的 Noto Sans SC 子集：
`crates/thzip-app/assets/NotoSansSC-subset.ttf`（Regular 400，GB2312 + 拉丁 + 常用标点，约 2.3 MiB），
`include_bytes!` 编进 exe，系统没有中文字体也不会出现豆腐块。
子集未覆盖的生僻字再回退系统字体：`C:/Windows/Fonts/simhei.ttf` → `Deng.ttf` → fontdb 常见 CJK 字体。
字体为 SIL OFL 1.1，版权与全文见 `NOTICE.md` / `third_party/noto-sans-sc-OFL.txt`；
子集由 `fonttools varLib.instancer`（wght=400）与 `pyftsubset` 生成。

### 7.13 主题包导入

- 设置页“导入主题包…”选择 zip；要求包内是 `<主题目录>/theme.toml`。
- 后台 `TaskOp::InstallTheme` 执行：打开、校验 manifest、安全限制（500 文件 / 8 MiB 单文件 /
  64 MiB 总量、禁止可执行扩展名）、预检、解压到 `themes/`；冲突策略默认 Skip，UI 不阻塞。
- 完成事件 `ThemeInstalled` 会把 `next_theme_check` 提前，下一次热重载轮询立即生效。

### 7.14 日志与自然排序

- `logging.rs` 写 `%APPDATA%\THzip-SpellArchive\thzip-spellarchive.log`（级别/模块前缀）；启动、任务失败、设置保存失败、
  主题导入、panic 都会落盘；超过 5 MiB 时启动阶段与运行期都会截断重写。
- 结构化事件用 `log_fields` / `*_fields`：消息后追加 `key=value`，值含空白/引号/等号时自动加引号转义；
  任务失败记录 `task` / `error`，归档重写记录 `path` / `entries` / `bytes_out`，主题导入记录计数。
  仍保持零额外依赖，不引入 `tracing`（见 ADR）。
- 文件浏览器使用 `natural_cmp`：`file2` 排在 `file10` 前，数字段按数值比较。
- 归档表支持表头排序与多选；排序键和方向写入 `prefs.toml`，重启后保持。
- 搜索框支持子串、`*`/`?` 通配；`re:` 前缀按正则匹配（不区分大小写，非法正则退回子串）。

### 7.15 打包

- `scripts/package.ps1`：release 构建 → `dist/THzip-SpellArchive/`（exe + themes + 文档 + `third_party/` 许可证）。
- `packaging/THzip-SpellArchive.iss`：Inno Setup，安装到 `%LOCALAPPDATA%\Programs\THzip-SpellArchive`，
  无需管理员；有 `iscc` 时生成 `dist/THzip-SpellArchive-<version>-setup.exe`。
- 未做代码签名（技术债 #15）。

### 7.16 全量 i18n

- 所有用户可见文案（工具栏、标签栏、归档表、任务行、状态栏、拖拽提示、设置页、
  打包/预检/密码对话框、文件选择器标题/过滤器、右键菜单、托盘）都走 `TextKey`。
- 动态文案使用 `Translator::tf(key, &[("name", value)])`，占位符写成 `{name}`；
  zh-CN 与 en-US 必须使用同一组占位符，由单元测试强制校验。
- `TextKey::ALL` 覆盖全部 Key；测试校验 Key 唯一、两种语言均非空、占位符一致。
- 主题 `[text_map]` 仍可覆盖任意 Key；未覆盖时回退内置语言包。
- 任务失败详情不再夹中文：`thzip-core` 用 `FailReason` 输出结构化原因，
  `thzip-app/src/i18n/errors.rs` 负责中文/英文翻译；`ArchiveError` 的 `Display`
  仍保留中文，供 CLI 与日志使用。

### 7.17 快捷键

`App::ui` 每帧开头调用 `handle_shortcuts`；有任何模态框（设置 / 打包 / 预检 / 密码 / 改名）
打开时不响应。文本输入框聚焦时只处理带 Ctrl 的组合键，避免抢输入。

| 快捷键 | 动作 |
|---|---|
| Ctrl+O | 打开归档 |
| Ctrl+E | 解压（弹目录选择） |
| Ctrl+P | 打包 / 创建归档 |
| Ctrl+T | 完整性测试 |
| Ctrl+F | 聚焦搜索框 |
| Ctrl+K | 命令面板 |
| Ctrl+C | 复制选中条目名到剪贴板 |
| Ctrl+Shift+C | 复制选中条目为文件（CF_HDROP，可粘贴到资源管理器） |
| Ctrl+W | 关闭当前标签页 |
| Ctrl+Tab / Ctrl+Shift+Tab | 下一个 / 上一个标签页 |
| ↑ / ↓ / Home / End / PageUp / PageDown | 列表光标移动；按住 Shift 连选 |
| Enter | 预览光标或选中条目 |
| Space | 切换光标行的选中状态（焦点在控件上时让给控件） |
| Esc | 先清搜索，再清选择 |
| Ctrl+A | 全选当前搜索结果 |
| Delete | 删除选中条目（确认后重写） |
| F2 | 重命名单个选中条目 |
| F5 | 刷新左侧目录 |

---

## 8. 主题与素材

### 8.1 数据流

```text
assets/  (原始素材，不在仓库内)
   └─ scripts/sync-themes.ps1
        └─ themes/<skin>/png/       (运行时读取)
             └─ theme.toml [resource] key → 路径
                  └─ ResKey → HashMap<ResKey, TextureHandle>
                       └─ UI
```

素材源与主题目录是两份：改素材后跑一次 `.\scripts\sync-themes.ps1`，`theme.toml` 不会被覆盖。
仓库只包含同步后的 `themes/`，原始素材 `assets/` 不在版本控制内。

注意：`assets/tokens/tokens.json` 里的文件名多数不存在；实际可用的是
`icons/icon-*.png`、`avatars/*-256.png`、`progress/*.png`。
PanelBg / 失败态进度图尚未提供；粒子贴图已从 assets/particles 同步并在 4 个主题启用。

### 8.2 新增主题

1. 复制 `themes/reimu/` 为 `themes/<新 id>/`。
2. 改 `theme.toml` 的 `[meta]`、`[color]`、`[resource]`。
3. 不需要改 Rust；启动自动扫描；`loader::rank()` 只影响排序。
4. 缺资源会回退，不会崩；`[resource]` 写错 Key 只 warn。

### 8.3 新增资源 Key

四处必须同时改：

1. `docs/theme_spec.md`（唯一真源）
2. `thzip-app/src/theme/mod.rs`：`ResKey` + `ALL` + `name()`
3. 各主题 `theme.toml` 的 `[resource]`
4. 使用处

`theme/loader.rs` 的 `repository_themes_reference_known_and_existing_resources` 测试会自动比对
仓库内全部 `themes/*/theme.toml`：未知 Key、缺失文件、`ResKey` 重名/往返都会失败。

### 8.4 Loader

- 主题根目录：`./themes` → `<exe>/themes` → `<exe>/../../themes`。
- 路径必须相对、无 `..`，canonicalize 后仍在主题目录内。
- `sampling_pixel = true` → NEAREST，否则 LINEAR。
- 资源路径可以是 PNG（image crate）或 SVG（resvg 光栅化，禁止外部资源）。
- `[effects] particles = true` 且存在 `ParticleSakura` / `ParticleSparkle` 时显示飘落粒子。
- `schema > 1` 只警告，不 panic。
- `ThemeStore::load` 只解析 manifest 与路径；`ensure_loaded(ctx)` 才解码当前主题。
- 主题包导入已执行 500 文件 / 8 MiB 单文件 / 64 MiB 总量限制，并拒绝 exe/dll/bat 等可执行扩展名。

---

## 9. 测试

### 9.1 命令

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

当前共 **263** 个测试（core 169 + app 86 + cli 6 + shell-ext 2）。

### 9.2 测试分布

| 位置 | 数量 | 覆盖 |
|---|---|---:|---|
| `thzip-core` 单元测试 | 77 | natural（零分配实现、旧实现 proptest 等价性 + 全序属性）、path_sanitize、display_guard、bomb、atomic_fs（含直写模式 3 项）、TempDir（含陈旧临时文件清扫）、mtime、本地墙钟 ↔ UTC 互转、worker、plan（含改名/自动编号/空间预检/套娃/FAT32）、limits（9 字段往返与预设）、name_codec、volume（缺卷/顺序）、sevenz、stream、RAR 时间/符号链接/临时文件中转、重写删除/改名/移动/重名拒绝 |
| `thzip-app` 单元测试 | 86 | theme loader 5（含 SVG、ResKey 唯一性/往返、仓库主题资源 key 与文件自检）、prefs 解析/排序/窗口大小/最大化/最近打开/迁移 7、通配/正则搜索 2、行选择语义 4（单击/Ctrl/Shift、锚点、可见顺序、空视图）、文件夹过滤与面包屑 2、归档扩展名识别 1、内层临时路径识别 1、ETA 格式化 1、密码环去重/置顶/上限 1、日志格式/结构化字段/引号转义 3、启动参数解析 3、i18n 完整性/占位符/伪本地化/漏翻检测 5、重命名/移动/批量模板映射 4、正则改名 3、错误翻译/密码标记 3、警告/冲突翻译 2、**egui_kittest 无头冒烟 3**（数值越界、连续多帧、窄容器长文本）、**主题清单 proptest 2**（解析不 panic、资源路径不越界） |
| `thzip-cli` 单元测试 | 1 | JSON 转义 |
| `thzip-cli/tests/cli.rs` | 5 | CLI `--json` 打包/列出/测试/解压往返、注释、7z 分卷创建与回读、版本号 |
| `thzip-shell-ext` 单元测试 | 2 | COM 命令对象标题、子命令枚举与引用计数 |
| `tests/zip_backend.rs` | 13 | zip 往返、穿越、绝对路径、大小写冲突、Skip/Overwrite、条目上限、CRC、BZip2/Zstd/PPMd 往返、LZMA/Deflate64/XZ fixtures、mtime、压缩比预检 |
| `tests/rar_backend.rs` | 5 | RAR 列表/解压/测试、密码、固实包 |
| `tests/zip_write.rs` | 11 | zip 创建、取消、原子性、名字净化、追加、重名拒绝、AES、BZip2/Zstd 创建、注释往返 |
| `tests/task_runner.rs` | 12 | Open→Plan→Extract、取消、Pack、主题导入/拒绝/可执行文件/条目上限、失败事件、预览截断、单条目提取（ExtractEntry→EntryExtracted） |
| `tests/tar_backend.rs` | 1 | 6 种 tar 容器读取/解压/测试 |
| `tests/tar_write.rs` | 6 | 6 种 tar 容器创建往返、密码拒绝、追加成功/重名失败、追加取消、目录 mtime 保留、解压恢复目录 mtime |
| `tests/stream_backend.rs` | 1 | 5 种单文件流读取/解压/测试 |
| `tests/sevenz_write.rs` | 7 | 7z 普通往返、加密往返、分卷拼接、级别/字典参数往返、追加/加密拒绝、重名条目、追加取消 |
| `tests/fuzz_smoke.rs` | 1 | 6 个 fixture × 48 次确定性变异 + 512 个随机头，保证不 panic |
| `tests/differential.rs` | 8 | 与固定版 7-Zip 双向列出/解压、AES zip、AES 7z、7z 分卷；未设置 `THZIP_7Z` 时跳过 |
| `tests/name_fixtures.rs` | 8 | 名字编码夹具（GBK / Shift-JIS / UTF-8 择优、0x7075 坏 CRC、密码文件 BOM）与回读 |
| `tests/extract_safety.rs` | 3 | junction 祖先链、bidi 显示名、压缩比熔断 |
| `tests/property.rs` | 10 | proptest：路径净化幂等/不含分隔符、写侧不弱于读侧、限额单调、改名不引入新冲突等 |
| `tests/long_path.rs` | 3 | 超过 260 字符的路径写入/替换、CRC 失配时不留残骸 |
| `tests/file_sharing.rs` | 3 | 其他句柄以写方式占用时仍可打开与解压；缺包错误信息明确 |

### 9.3 手工验收（每次改格式/任务层都跑）

1. `cargo run -p thzip-app -- <zip>`：条目、时间、图标正确。
2. 解压 3 个条目到空目录，完成后核对内容。
3. 解压到已有文件：分别试“跳过”和“覆盖”。
4. 大包解压中点取消，UI 不卡，任务显示“已取消”。
5. 创建 zip / 7z / tar.gz，用 `thzip list` 与 `thzip test` 验证。
6. 创建加密 zip / 7z，无密码打开应提示，输入密码后可解压。
7. 追加到 zip，确认原条目保留；追加同名应失败且原包不变。
8. 切主题/语言，退出重开，设置保持。
9. 拖入归档/目录，行为正确。

---

## 10. 已知问题 / 技术债

| # | 问题 | 影响 | 建议 |
|---:|---|---|---|
| 1 | 已修复 | `task_panel` 借用 `&Theme`；设置页只取需要的字段，均不再整包 clone |
| 2 | 已修复 | Rename 生成 `a~1.txt`，AutoNumber 生成 `a (1).txt`，并避开磁盘已有文件 |
| 3 | 已修复 | 主题包导入改为后台 `TaskOp::InstallTheme` |
| 4 | 已修复 | 多选可删除；单条重命名、批量移动、模板批量改名、正则替换改名均已完成（目录自动带子项） |
| 5 | 已修复 | 进度条底图支持九宫格，绘制矩形吸附物理像素 |
| 6 | 已修复 | `ThemeStore` 只解码当前主题，切换时 `ensure_loaded` |
| 7 | 已修复 | 排序写入 prefs schema 3/4；搜索支持子串、`*`/`?` 通配和 `re:` 正则 |
| 8 | 已修复 | 资源加载支持 SVG 光栅化（8 MiB / 最长边 2048，不加载外部资源） |
| 9 | 已修复 | `ui/nine_patch.rs` 支持九宫格；`PanelBg` 已用于归档主面板背景 |
| 10 | 已修复 | 文本日志带级别/模块与 `key=value` 结构化字段；未引入 `tracing`，保持零额外依赖 |
| 11 | 已修复 | schema 4；缺失字段由 serde default 补齐，读入后升级版本号；窗口大小持久化 |
| 12 | 已修复 | 多文件拖入/多标签页；每个归档独立 reader、搜索与选中集 |
| 13 | `themes/*/png` 是复制品 | 素材更新要跑同步脚本 | 已有 sync 脚本 |
| 14 | 已修复 | 本轮批次已提交（`c2e5a6e`） | 已有回滚点 |
| 15 | exe 未做代码签名 | SmartScreen 可能拦截 | 发布前购买/配置签名证书 |
| 16 | 已修复 | 写入支持 Store/Deflate/BZip2/Zstd；读取支持 Deflate64/BZip2/Zstd/PPMd/LZMA/XZ；加密条目（含 AES+LZMA/AES+XZ）交由 zip crate 处理 |
| 17 | zip 追加会完整复制原包 | 大包耗时、临时空间翻倍 | 增量原地追加风险高，暂不做 |
| 18 | 打包扫描跳过符号链接 | 链接内容不会进包 | 需要时提供“跟随链接”+ 环检测 |
| 19 | 已修复 | zip / 7z 检测到加密包时直接拒绝追加，避免新条目以明文写入；追加仍不能设置新密码 | 加密追加需密码重加密，暂不做 |
| 20 | 7z 固实包单条提取进度按写出字节算 | 跳过前序数据时进度停滞/跳变 | 通过解码字节回调上报压缩进度 |
| 21 | 已修复（部分） | 未加密 7z 支持追加（解包重建）；加密包拒绝追加 | 加密追加需要密码重加密，暂不做 |
| 22 | 已修复 | 7z 可调 LZMA2 级别/字典；写盘改为**固态块批量提交**（`push_archive_entries`，64 MiB / 512 条目一块），编码器不再按条目重建；LZMA2 并行分块（`from_level_mt`，块=字典，线程≤8）已启用，创建 7z 从 6.6s 降到 3.5s（24 MiB 数据集） | 仍慢于 7-Zip 的 C 实现，见 §16 性能红线 |
| 23 | 已修复 | 缺卷时错误信息列出缺失卷号 |
| 24 | 部分修复 | gz 读尾部 ISIZE、zstd/lz4 读帧头 Content Size，常见文件不再预先解压；bz2/xz 仍完整读一遍；多成员/多帧时显示首/末成员大小 | 需要精确总长时再完整解码 |
| 25 | 已修复 | 解压收尾阶段按深度倒序恢复目录 mtime；tar 写入按只读属性生成 444/644、目录 555/755 |
| 26 | 部分修复 | tar 家族支持追加（解包重建 + 原子替换），仍不支持加密 | 加密不在 tar 规范内，保持不支持 |
| 27 | 已修复 | 多卷自动定位第一卷；条目流式解码（unrar-rs `copy_to` 直连 sink），无内存上限、无临时文件中转 |
| 28 | 单实例 handoff 已支持多路径；轮询已挪进 `wake.rs` 后台线程，空闲不再自驱重绘 | 事件到达延迟 ≤250ms（与旧轮询一致），但 UI 帧不再为它醒来 | 想要推送式低延迟再换 named pipe / WM_COPYDATA |
| 29 | 已修复 | 托盘菜单走 i18n，语言切换后 `rebuild_tray` |
| 30 | 已修复 | 启动时 `refresh_if_installed` 自动改写为当前 exe 路径 |
| 31 | 已修复 | `ArchiveError` / `SinkError` 改用 `FailReason` 结构化原因；UI 按当前语言翻译 | `thzip-app/src/i18n/errors.rs` |

---

## 11. 下一步路线

### P1-3 桌面集成（已完成）

1. 单实例：mutex + `handoff.txt` + `SetForegroundWindow`。
2. 托盘：显示/隐藏/退出菜单、关闭到托盘、双击恢复。
3. 右键菜单：`winreg` 写 HKCU，**按归档扩展名注册**（不在 `*` 下），文件与目录，设置页开关；
   Win11 默认收进“显示更多选项”，设置页可一键恢复 Win10 经典菜单（CLSID 掩码）。
4. 主题热重载：每秒轮询 `theme.toml` / `png` 签名，保留当前主题 id。
5. 拖拽：文件/目录打开 + 全屏悬停覆盖提示。

### P2 功能

- 代码签名；Inno 脚本已就绪。

### 格式增强

- zip：写端可选更多压缩方法（LZMA/XZ 写入需 zip crate 支持，目前只有读取侧有）。
- 7z：固实包压缩字节进度；固实写入；加密包追加（需密码重加密）。
- tar：可选加密（不在 tar 规范内，暂不做）；追加已完成。
- RAR：超大条目的性能优化；注意 UnRAR 许可证。

---

## 12. 开发约定与坑

1. **文件编码**：统一 UTF-8。不要在 PowerShell 5.1 里用
   `Get-Content -Raw` + `Set-Content` 往返改源码；本项目已因此出现过中文乱码和换行变化。
   用编辑器或专用工具。
2. **不要开 `panic = "abort"`**：release profile 固定 unwind，否则 worker 兜底失效。
3. **不要用文件名定位条目**：zip 允许重名，一律 `EntryId`。
4. **不要绕过 `path_sanitize` / `write_atomic`**；创建归档只能走 `ArchiveWriter`。
5. **不要给 `thzip-core` 加 UI 依赖**。
6. **压缩/解压不要进 rayon 全局池**；嵌套并行 + 内存峰值失控。
7. **时间语义**：zip 是本地墙钟（无时区），7z/tar 是 UTC；混用会漂移。
8. **空目录**：zip/tar 需要显式目录条目，否则解压丢结构。
9. **FAT32**：单文件 4 GiB 上限，写失败要给换文件系统建议。
10. **符号链接**：Windows 创建需特权；默认跳过是正确的。
11. **固实/流式包**：跳过条目必须把子流读完（drain），否则后续条目错位。
12. **主题文案**：可改措辞，但 tooltip 必须给标准术语，且不能隐藏错误。
13. **素材许可证**：代码 MIT，内置素材 CC BY-NC-SA 4.0；商用需替换素材。
14. **归档名净化**：用户输入统一经 `writer::normalize_entry_name`，不能直接进 zip。
15. **AES CRC**：AES 条目 CRC 字段为 0，不能参与 CRC 比较；依赖 AE-2 认证码。
16. **语言切换**：同时更新 `app.locale` 与 `app.tr.locale`，否则只有按钮文字变。
17. **设置保存**：变更后 400ms 防抖写 `prefs.toml`；不要在每帧直接写盘。
18. **`zip` 9.x 的两处签名**：`ZipFile::name()` 返回 `Result<Cow<str>, ZipError>`（非 UTF-8 名字），
    `ZipWriter::set_comment()` 返回 `Result`（注释上限 32 KiB）。升级时不要按老签名写。
19. **`cargo deny check` 要能本地跑通**：改依赖后先跑一遍，别等 CI 红。
    `deny.toml` 里每条 `ignore` 都写了理由，加新的必须同样写清「为什么不能升、影响面多大」。

---

## 13. 关键决策记录（ADR）

| 决策 | 结论 | 原因 |
|---|---|---|
| GUI | egui + eframe 0.37 | 自绘像素 UI、单二进制、跨平台 |
| 7z | sevenz-rust2 0.20 | 纯 Rust；7z.dll 无 C ABI，需 COM vtable + 分架构 DLL |
| RAR | unrar-rs 0.15（纯 Rust） | Apache-2.0 + UnRAR 条件；`copy_to` 支持真流式，无需 C++ 工具链 |
| tar 解压 | tar + flate2/bzip2/lzma-rust2/zstd/lz4_flex | 纯 Rust 为主，保持单 exe |
| 解压接口 | plan → decisions → extract 两阶段 | worker 不能同步询问 UI |
| 覆盖 | 临时文件 + ReplaceFileW | 直接写会截断原文件 |
| 任务 | 2 worker + crossbeam-channel | UI 不卡；取消/进度事件统一 |
| 日志 | 文本文件 + panic hook + `key=value` 字段 | 零额外依赖；结构化字段足够定位用户报错 |
| 文案 | i18n 与主题解耦 | 换素体主题不能丢中文 |
| 表格 | egui_extras TableBuilder | 手工拼列必然错位 |
| 工程结构 | workspace，core 零 UI 依赖 | 用 Cargo 强制分层 |
| 设置 | `%APPDATA%\THzip-SpellArchive\prefs.toml` | 不污染安装目录，符合 Windows 习惯 |
| 单实例 | mutex + handoff 文件 + SetForegroundWindow | 不引入 IPC 依赖；跨进程转交简单 |
| 托盘 | tray-icon + muda，关闭隐藏 | 桌面工具习惯；托盘菜单可恢复/退出 |
| 右键菜单 | winreg 写 HKCU，按扩展名注册，多动词 | 免管理员；不污染非归档文件；Win11 可切经典菜单 |
| 平台 | Windows 10+ / x64 | Win7 需要旧工具链，不值得 |
| 项目名 | THzip-SpellArchive（v0.2.0 起） | 旧名 SpellArchive 保留为迁移常量；AppData、注册表、单实例键同步更新 |

---

## 14. 交接检查清单

接手当天逐条勾：

- [ ] 读 README、本文件、`docs/theme_spec.md`、设计文档 v2.1
- [ ] `cargo test --workspace`（263 通过）
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo run -p thzip-app` 能开，5 个主题可切换
- [ ] 打开 zip / 7z / rar / tar.gz / 单文件 gz，条目真实显示
- [ ] 解压 / 取消 / 覆盖策略 / 密码重试各试一次；RAR 加密包输入密码可解压
- [ ] 解压到已有文件：分别试“跳过 / 覆盖 / 改名 / 自动编号”
- [ ] 创建 zip / 7z / tar.gz，并 `thzip list` 读回
- [ ] zip 打包分别选 Deflate / BZip2 / Zstd，`thzip list` 显示对应方法
- [ ] 输出 `.7z` 时出现“7z 参数”；选级别 9 + 字典 16 MiB 创建，`thzip list` 可读回
- [ ] 追加 zip / 7z / tar.gz：原条目保留，重名失败，原包在失败时不变；加密 7z 拒绝追加
- [ ] 确认 `%APPDATA%\THzip-SpellArchive\prefs.toml` 保存主题/语言/目录/排序键
- [ ] 调整窗口大小 / 位置 / 最大化后重启，主窗口保持上次几何状态
- [ ] 快捷键：Ctrl+O 打开、Ctrl+E 解压、Ctrl+F 搜索、Ctrl+A 全选、Delete 删除、F2 重命名、F5 刷新
- [ ] 点表头改排序后重启，排序方向保持
- [ ] 拖拽归档与目录行为正确；多文件拖入时每个归档各开一个标签页
- [ ] 已开窗口时再次双击归档：第二实例退出，第一实例打开该文件（支持多文件转交）
- [ ] 点窗口关闭按钮：进程留在托盘；再次启动或双击托盘能恢复
- [ ] 切换语言后托盘菜单文案同步变化，状态栏重置为本地化“就绪”
- [ ] 切换到 English 后：打包/预检/密码对话框、设置页、任务状态、文件选择器标题均为英文；再切回中文无残留
- [ ] 已安装右键菜单时切换语言，`reg query` 中菜单显示名同步更新
- [ ] 设置页勾选/取消右键菜单，`reg query HKCU\Software\Classes\.zip\shell\THzip-SpellArchive.Open` 有/无
- [ ] 右键 zip 分别试“打开 / 解压到当前文件夹 / 解压到单独文件夹 / 添加到 zip”
- [ ] 命令行 `thzip-spellarchive.exe --extract-here <zip>` 能直接弹预检
- [ ] 复制一份 exe 改名后启动，右键菜单命令路径自动更新为当前 exe
- [ ] 运行中 touch `themes/*/theme.toml`，2 秒内出现“主题文件已重新加载”
- [ ] 从资源管理器拖文件到窗口，出现“松开以打开归档”覆盖层
- [ ] 设置页切换“关闭窗口时最小化到托盘”，重开程序后保持
- [ ] 导入一个 `<主题>/theme.toml` 的 zip，UI 不卡，主题出现在下拉框
- [ ] 解压时预检在后台（快速点其他 UI 不卡），随后弹预检框
- [ ] 归档表点“全选”后解压只处理选中项；点表头可切换排序
- [ ] 选中条目点“删除选中”，确认后归档重写，其余条目仍可解压
- [ ] 选中目录点“移动…”，输入 `archive`：目录及全部子项都改到 `archive/` 下，内容可解压
- [ ] 选中单个文件点“重命名…”，输入新路径后条目改名；输入已存在的名字应提示重名且原包不变
- [ ] 选中多个条目点“批量改名…”，用 `{name}_{n}` 生成新名；文件扩展名保留，重名时提示错误
- [ ] 选中多个条目点“正则改名…”，`ep(\d+)` → `第$1话` 生效；非法正则在对话框内提示
- [ ] 解压后文件修改时间等于归档内记录时间
- [ ] `%APPDATA%\THzip-SpellArchive\thzip-spellarchive.log` 有启动记录；panic 会落盘
- [ ] `scripts/package.ps1` 能产出 `dist/THzip-SpellArchive/`
- [ ] `(Get-Item target/debug/thzip-spellarchive.exe).VersionInfo` 有 FileDescription/FileVersion
- [ ] 确认 `thzip-core` 依赖树无 egui
- [ ] 检查 `git status`，决定是否提交当前批次
- [ ] 确认素材许可证边界（代码 MIT / 素材 CC BY-NC-SA 4.0）

---

## 15. 文档索引

| 文件 | 内容 |
|---|---|
| `README.md` | 对外介绍、命令、能力表 |
| `HANDOVER.md` | 现状、架构、测试、债、路线 |
| `../SpellArchive 开发方案（Rust 版）v2.1.md` | 产品设计、安全规范、完整路线图 |
| `docs/theme_spec.md` | 主题 schema、ResKey、回退、可发现性 |
| `NOTICE.md` | 许可证边界、同人声明 |
| `LICENSE` | MIT 全文 |

---

## 16. v2.1 方案 → 实施状态对照

本轮把「代码审查报告」与「优化清单」里的全部条目一次性收口。下表逐条给出落点，
便于后续接手时区分「已做且有测试守着」与「明确不做，原因在此」。

### 16.1 安全章

| 项 | 状态 | 落点 / 说明 |
|---|---|---|
| 路径净化 11 步 | 已实现 | `safety/path_sanitize.rs`；读盘侧 `sanitize_rel`、写盘侧 `normalize_entry_name` 现在**同规则**（见 L-4） |
| 祖先链 reparse 校验（H-1） | 已修复 | `ExtractDirSink::ensure_dirs`：逐级 `is_reparse_point` + 逐级 `create_dir`，不用 `create_dir_all` |
| TOCTOU 窗口（M-4） | 已修复 | 文件句柄打开后取 `GetFinalPathNameByHandleW` 真实路径，必须落在 `root_resolved` 之下，否则按 `ReparsePointWrite` 拒绝 |
| 压缩炸弹 | 已加固 | 逐条比例 + **整包比例兜底**（L-1），`/limits.rs` 9 个字段 |
| 原子写 | 已实现 | `create_new` 临时文件 → `Durability` → `ReplaceFileW`；`Durability::Flush` 用于解压、`Sync` 用于归档产出 |
| CRC 不符不落盘（M-1） | 已修复 | `on_entry_end` 校验失败直接丢弃 `AtomicFile`，目标位置保持原样 |
| 符号链接 / bidi 显示名 | 已实现 | 链接条目跳过并告警；`display_guard` 拦截 RTL 覆盖 |

### 16.2 资源章

| 项 | 状态 | 落点 |
|---|---|---|
| 限额逐项可调 + 三档预设 | 已实现 | `limits.rs`：`LimitField::ALL` 9 项、`Limits::get/set/normalize`、`LimitProfile::{Strict,Default,Relaxed}` |
| 空间预检 | 已实现 | `plan.rs::space_ok/ensure_space` + `PlanWarning::InsufficientSpace`；`min_free_space` 保留水位；FAT32 4 GiB 上限（`LargeFileOnFat32`） |
| 套娃深度 | 已实现 | `max_nesting` + `PlanWarning::NestedArchive` + `LimitHit::Nesting` |
| 取消 / 暂停 | 已实现 | `CancelToken` 内含 `cancelled` / `paused` 两个原子位；`checkpoint()` 批量边界轮询 20 ms，1 小时自愈 |
| 任务模型 | 已实现 | 操作队列 `bounded(1024)` + `send_timeout(5s)`；同路径写操作按 `canonicalize` 键串行化（`TaskRunner::prune_locks` 回收） |
| 预览路径记忆上限 | 已实现 | `MemorySink::with_limits` 接入 `Budget` 与 CRC（L-3） |
| RAR 内存峰值 | 已修复 | 后端换 `unrar-rs`，`copy_to` 流式解码；`MAX_IN_MEMORY` 常量整体移除（L-9） |

### 16.3 L-1 ~ L-10

| 编号 | 原问题 | 处置 |
|---|---|---|
| L-1 | 压缩比检测对 tar/rar/固实 7z 完全不触发 | `backend/common.rs::ratio_suspicious_totals` 补整包口径（解压总量 / 归档体积），四个后端统一接入 `plan_safety_warnings` |
| L-2 | `max_dict_size` 只对 zip 生效 | 保持现状并在 `limits.rs` 注明：7z/tar/rar 的字典由后端库自行决定，无法在解码前拦截；改用整包总量 + 压缩比兜底 |
| L-3 | `MemorySink` 无 `Budget`、不报 CRC | 已接入 `Budget` 与 `crc32fast`，`into_parts` 返回 `ok` 标志 |
| L-4 | 写盘侧校验弱于读盘侧 | `normalize_entry_name` 补齐设备名 / 非法字符 / 段尾点空格 / 段长 255；`tests/property.rs` 用属性测试钉住「写侧不弱于读侧」 |
| L-5 | `reopen_rw` 不用 `create_new` | 改为 `rewind()` 复用同一句柄，不再按路径重开 |
| L-6 | `PlanAction::Rename` 目标名被丢弃；`CaseCollision` 死代码 | `resolve_all` 用 `sanitize_rel` 重新净化目标名并拼到 root 下；`ExtractPlan::case_collisions()` 供 UI 提示 |
| L-7 | Unix 降级 | `set_mtime` 用 `utimensat` + `UTIME_OMIT`；`available_space` 用 `statvfs` |
| L-8 | `free_space` 只显示不拒绝 | `ensure_space()` 返回 `FailReason::InsufficientSpace`，CLI 与 GUI 都据此拦 |
| L-9 | RAR 512 MiB 整条入内存 | 换 `unrar-rs` 流式解码，内存与条目大小无关 |
| L-10 | `raw_name` 注释与实际用途不符 | 注释改为「原始字节，仅供诊断；落盘用 `display`」 |

### 16.4 UI / 平台章

| 项 | 状态 | 落点 |
|---|---|---|
| CRC 列 / 列宽记忆 / 异常过滤 / 可疑图标 / Player 多选 | 已实现 | `ui/archive_view.rs`、`prefs.rs::column_widths`、`app/filter.rs` |
| 设置页可编辑限额（9 项） | 已实现 | `ui/settings.rs` + `limit_fields.rs`（字段定义权交回 core，避免两处漂移） |
| 动效 / 高对比度开关 | 已实现 | `app.rs::set_reduce_motion / set_high_contrast` |
| 命令面板 | 已实现 | `ui/commands.rs` |
| 窗口位置记忆 + 离屏兜底 | 已实现 | `window_place.rs`（`MonitorFromRect` 判定，离屏回落到主屏） |
| 高风险二次确认 | 已实现 | `ui/dialogs.rs`：策略为「全部覆盖」、目标是 FAT32、含套娃归档、删除条目 |
| DPAPI 记住密码 | 已实现 | `secret_store.rs`（`CryptProtectData`，本机本用户） |
| 规格 7-6 共享读标志 | 已实现 | 归档用 `File::open`（`FILE_SHARE_READ|WRITE|DELETE`）；`tests/file_sharing.rs` 用真实句柄钉住行为 |
| OpenWithProgids 注册 | 已实现 | `shell_menu.rs`：只写 `OpenWithProgids`，不改扩展名默认关联 |
| 启动清理临时文件 | 已实现 | `safety/temp.rs::sweep_stale_temp`（前缀 + 后缀 + 最小年龄三重条件），`main.rs` 启动调用 |

### 16.5 测试与基建

| 项 | 状态 | 落点 |
|---|---|---|
| 属性测试 | 已实现 | `crates/thzip-core/tests/property.rs`（10 项，proptest） |
| fuzz 目标 | 已实现 | `fuzz/fuzz_targets/` 5 个（4 个格式 + `fuzz_path_sanitize`）；`.github/workflows/fuzz.yml` 每周一 03:00 + 手动触发；主题清单改用 app 侧 proptest（解析代码耦合 eframe，链进 fuzz 不划算） |
| 供应链门禁 | 已实现并本地跑通 | `deny.toml` + CI `cargo-deny-action`；`cargo deny check` 四类检查全绿。`zip` 4.6.1 → 9.6.0 修掉 RUSTSEC-2026-0367/0368/0369/0429；字体栈两条 unmaintained 公告（RUSTSEC-2026-0206 / 0192）附理由忽略——resvg 0.45 卡住升级路径，且只用于把本机主题里的少量 SVG 图标转位图 |
| 体积门禁 | 已实现 | `scripts/check-size.ps1`（GUI ≤ 27 MiB、CLI ≤ 8 MiB） |
| 无头 UI 冒烟 | 已实现 | `crates/thzip-app/src/ui/smoke.rs`（egui_kittest，3 项：数值越界、连续多帧、窄容器长文本） |
| 长路径回归 | 已实现 | `crates/thzip-core/tests/long_path.rs`（3 项）+ CI `long-path` job（`windows-latest` 默认关着长路径开关） |
| 伪本地化 | 已实现 | `i18n::pseudo_text`，`THZIP_PSEUDO_LOCALE=1` 开启；另有「漏翻」检测测试 |
| 堆分析 | 已实现（可选） | `cargo run -p thzip-app --features dhat`，产出 `dhat-heap.json` |
| 特性矩阵编译 | 已实现 | CI 分别编译 `--no-default-features` / `svg-text` / `dhat` |

### 16.6 性能红线（与 7-Zip 26.04 对比）

`cargo bench -p thzip-core --bench vs_7zip`，数据集 24.2 MiB / 204 条目，同一台机、空闲状态、取三次最小值。
7z 对比已改为**同压缩级别口径**：本项目 L3 ↔ 7-Zip `-mx3`（此前 L6 ↔ `-mx5` 的对等非同级别）。

| 场景 | 本项目 | 7-Zip | 比值 | 红线 | 结论 |
|---|---|---|---|---|---|
| 创建 zip | 0.31 s | 0.39 s | 1.24x | ≥ 0.90x | 达标 |
| 解压 zip | 0.26 s | 0.24 s | 0.94x | ≥ 0.80x | 达标 |
| 创建 7z（L3 ↔ -mx3） | 1.34 s | 3.14 s | 2.35x | ≥ 0.50x | 达标 |

解压从最初的 0.41x 提到 1.05x，靠三处改动：

1. 逐文件 `fsync` 改为 `Durability::Flush`——原子性不变，只放弃「断电也不丢」这层额外保证。
2. 目录链校验加缓存：200 个文件通常只落在几十个目录里，同一目录不再反复 `symlink_metadata`。
3. **直写新建文件**：目标不存在时不建临时文件、不改名，直接 `create_new` 到最终路径。
   覆盖已有文件时仍走完整的原子替换，因此「绝不破坏用户原有文件」这条不变；
   CRC 失败或中途出错时直写文件会被主动删除，所以「落盘的必然完整」也仍然成立。

创建 7z 的演进（务必按同级别口径看）：

- 早期（L6 vs `-mx5` 的不对等口径）：本项目 3.46 s ↔ 7-Zip 0.88 s，误判为「慢 4 倍」。
  这个差距一半来自口径不对等，一半来自 level 6 的 Bt4 树搜索过于昂贵。
- 已修的结构性浪费：编码器按条目重建（改固态块批量提交 `push_archive_entries`）、
  单线程编码（改并行分块 `from_level_mt`），6.6 s → 3.46 s。
- 本轮把 7z 默认级别从 6 改为 3（`Fast` + `Hc4` match finder，绕开 Bt4 树搜索）。
  4 MiB 文本数据 343 ms → 83 ms（约 4x），随机数据持平，压缩率约 872 B → 950 B（降约 9%）。
  同级别口径下创建 7z 1.34 s ↔ 3.14 s（2.35x），远超 0.50x 红线。
- 极致压缩率仍可选：`--7z-level 6–9`，用时间换约 9% 的压缩率。
- 换 C 编码器（`liblzma`）仍不做：sevenz-rust2 无自定义编码器钩子，工程量大，
  且推翻 §13 ADR 的明确取舍。当前在纯 Rust 前提下已达标，没有理由引入。

红线开关：`THZIP_ENFORCE_REDLINE=1` 时未达标会让基准进程以非零码退出，可用于定期巡检而不阻塞 CI。

### 16.7 发布体积（crt-static 后实测）

| 版本 | exe | 7z `-mx=9` 单文件压缩 |
|---|---|---|
| GUI 默认（含屏幕阅读器 + SVG 文字） | 24.92 MiB | 10.74 MiB |
| GUI `--no-default-features` | 23.65 MiB | 10.24 MiB |
| CLI | 7.18 MiB | 3.32 MiB |

- 2026-11 换 RAR 后端（unrar-ng → 纯 Rust 的 `unrar-rs`）使体积上调：纠错（reedsolomon）、
  并行解码（rayon）与 CRC 加速（crc-turbo）随项目静态链入，约 +3.8 MiB（GUI）/ +2.4 MiB（CLI），
  换来的是条目流式解码；这些代码的内存占用与项目大小无关，详见 `docs/legal/unrar-note.md`。
- 门禁：`scripts/check-size.ps1`（GUI ≤ 27 MiB、CLI ≤ 8 MiB），CI 在打包前跑。
- 口径：单个 exe；「7z」列是 `7z a -t7z -mx=9` 压这单个 exe 的结果，不含主题与文档。
