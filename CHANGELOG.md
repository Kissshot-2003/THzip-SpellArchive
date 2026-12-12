# 更新日志

本文件格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循 [SemVer](https://semver.org/lang/zh-CN/)。

## [Unreleased]

### 工程 / 分发

- **CI 测试提速**：`.config/nextest.toml` + `cargo nextest run --workspace`（保留 doctest 步骤，
  长路径测试单独放宽超时）。
- **每周变异测试**：`mutants.yml` 定时对 `thzip-core` 跑 cargo-mutants，
  存活的变异体说明测试没兜住该处逻辑，报告作为 artifact 上传。
- **发布产物可验证**：release 工作流签发 SLSA 构建来源证明
  （`actions/attest-build-provenance`），并上传 `SHA256SUMS-release.txt`。
- **基准回归对比**：`scripts/bench-compare.ps1` 在基线 ref（默认 main）与当前分支各跑一遍
  criterion，`critcmp` 对比，超过 20% 的变慢让任务失败；`bench.yml` 手动触发。
- **winget / Scoop 清单**：`packaging/` 下提供模板与 `scripts/update-packaging.ps1`，
  按发布产物生成填好版本与哈希的清单（winget 1.10 清单已用 `winget validate` 实测通过）；
  提交步骤见 `packaging/README.md`。
- **ARM64 构建**：登记为待办。本机缺少 ARM64 的 `cl.exe`，C 依赖无法交叉编译验证，
  不做未经验证的发布配置。

### 性能（UI 每帧开销）

- **归档表行集缓存**：`filtered_entries` 此前每个可见帧都全量重算——10k 条目
  一轮就是约 13 万次比较的自然排序。现在按（条目代次 + 搜索词 + 目录 + 排序
  键与方向 + 异常过滤）缓存，输入不变时每帧只剩一次下标数组拷贝；
  打开 / 切标签页 / 重写完成 / 编码覆盖 / 预检与解压结果落地时失效。
- **自然排序零分配**：`natural_cmp` 从 app 迁至 `thzip-core::natural` 并重写为
  流式比较。旧实现每次比较 collect 两个 `Vec<char>`：10k 条目排序实测
  **78.3 ms → 8.8 ms（8.9x）**，单次比较 **449 ns → 30 ns（15x）**。
  新旧等价性由 proptest 钉住；`benches/natural_sort.rs` 保留旧实现作对照。
- **空闲不再自驱重绘**：handoff（250ms）、主题目录签名（1s）、托盘事件
  三件轮询挪进后台唤醒线程（`wake.rs`），有变化才 `request_repaint`；空闲
  重绘从 500ms 一次改为实际不发生（任何输入事件仍立即出帧）。技术债 #28 的
  「空闲低频唤醒」随之化解；WM_COPYDATA 仍保留为将来的推送式改造项。
- **设置页注册表读数节流**：窗口开着时不再每帧两次读 HKCU（500ms 缓存，
  应用开关后立即失效重读，避免复选框在缓存窗口内跳回旧值）。

### 无障碍与键盘

- **命令面板键盘导航**：↑ / ↓ 移动高亮，Enter 执行高亮项（此前固定执行
  第一条匹配）；每条右侧显示快捷键提示（Ctrl+O / Ctrl+E / Ctrl+T / Ctrl+P / F5）；
  鼠标悬停与键盘高亮互相同步，过滤词变化时高亮归零。
- **空格切换光标行的选中状态**（资源管理器习惯；焦点在控件上时让给控件）。
- **纯字符按钮补可访问名称**：标签页 ×、属性 ⓘ、面包屑上级 ↑、最近打开 ▾、
  任务行暂停 / 取消等按钮加 `accessible_name`，屏幕阅读器读出完整动作名
  而不是「×」「ⓘ」。
- **高对比度模式下关闭主题粒子**：「减少动效」原本只管自己；对低视力用户
  来说飘落的花瓣是读取内容的噪音。

### 新增

- **快速解压**：工具栏「解压」旁的 ▾ 菜单提供「解压到当前文件夹 / 解压到同名文件夹」，
  免去每次弹目录选择框；仍尊重当前选中条目。
- **扁平视图**：归档表一键切换为整包平铺（忽略目录层级），适合按名称全局搜索。
- **列显示开关**：工具栏「列」菜单可隐藏/显示大小、压缩后、比率、方法、时间、CRC 六列；
  名称与标记列固定。列宽独立记忆，隐藏期间保留原宽度。
- **十六进制预览**：文本/图片之外的二进制条目显示偏移 + 十六进制 + ASCII 转储
  （上限 16 KiB，可选中复制），不再只有一句「无法预览」。
- **复制等价 CLI 命令**：打包与预检对话框可一键导出当前选择的 `thzip pack` /
  `thzip extract` 命令（含压缩方法、7z 参数、冲突策略；密码只留占位符）。
  图形界面与命令行因此互为文档。
- **启动恢复标签页**：上次退出时打开的归档在下次启动时恢复（活动标签页最后打开，
  回到原来的活动页），可在设置里关闭；配置 schema 升到 8。
- **归档文件外部变更自动重载**：打开的归档在磁盘上被其他程序修改时，
  后台唤醒线程 1 秒内感知，空闲时自动重新打开并提示。
- **浅色模式 / 跟随系统外观**：设置页「外观」可三选一（跟随系统 / 深色 / 浅色）。
  浅色模式沿用主题强调色，语义色换成深色调保证白底对比度；高对比度仍固定深色
  并最后生效。实现为显示层开关，不写进主题本身。
- **任务栏进度与完成提醒**：进行中的任务在 Windows 任务栏按钮上显示进度
  （`ITaskbarList3`，暂停显示黄色、失败显示红色），托盘提示同步显示任务数；
  任务完成或失败时请求任务栏闪烁提醒。
- **文件浏览器书签与历史**：★ 收藏当前目录（书签右键可删除），「历史」下拉列出
  最近 20 个访问过的目录；配置 schema 升到 9。
- **归档格式转换**：工具栏「转换格式」把当前归档转成 zip / 7z / tar.gz 另存，
  原包不动。core 新增 `TaskOp::Convert`：解到临时目录（路径净化与限额照常生效）
  再按目标格式重打包，输出走原子写，失败/取消不留半截文件；完成事件
  `TaskEvent::Converted` 把输出归档放进最近列表。
- **停靠式预览窗格**：归档表右侧常驻预览，单选条目时自动加载（图片 / 文本 /
  十六进制），与双击弹窗共用预览状态；窗格打开时弹窗不再重复显示。
  工具栏可随时开关，配置 schema 升到 10。
- **复制为文件**：`Ctrl+Shift+C`（或条目右键菜单）把选中条目解到临时目录并写进
  剪贴板（CF_HDROP），可直接粘贴到资源管理器。粘贴可能发生在程序退出之后，
  因此该临时目录不随退出删除，交给启动清扫按 24 小时策略回收。

- **归档表的标准多选与键盘导航**：单击单选、Ctrl 切换、Shift 按可见顺序连选；
  ↑ / ↓ / Home / End / PageUp / PageDown 移动光标，Shift 扩展或收缩，Enter 预览，
  Ctrl+C 复制选中名称。此前是「单击即切换」的播放器模型，与文件管理器不一致，
  也无法纯键盘操作（新增交互都走键盘可达，符合无障碍要求）。
- **条目右键菜单**：预览、解压、进入文件夹 / 定位到所在文件夹、重命名、移动、
  批量改名、正则改名、删除、复制名称、属性、全选 / 清空。
- **归档内文件夹导航**：面包屑 + 上级按钮；双击目录条目进入；搜索在当前目录内递归。
  没有目录条目的包也能通过「定位到所在文件夹」进入。
- **最近打开列表**：工具栏「打开」旁的 ▾ 菜单与空状态页最多列 10 / 5 条。
  设置 schema 升到 7，新增 `recent_archives`；旧配置由 serde 默认值补齐。
- **归档属性窗口**：完整路径、格式、条目数、总大小、压缩后大小、压缩率、加密、
  固实包、注释，一键复制信息。
- **文件浏览器**：路径可点击编辑（回车跳转、Esc 取消、无效路径保留编辑态并提示）、
  刷新按钮、在资源管理器中打开。
- **任务剩余时间**：进度行在速度后显示 `~m:ss` 估算。
- **交互细节**：Esc 分层退出（先清搜索、再清选择）；标签页支持中键关闭；
  文件浏览器新增目录名过滤框（复用同一套子串 / 通配 / 正则语法）；
  属性窗口新增「在资源管理器中显示」；命令面板新增刷新、上级目录、属性三条命令。
- **打开归档里的归档 / 交给默认程序**：条目右键新增「打开内层归档」（按扩展名显示）
  与「用默认程序打开」；双击或 Enter 归档类条目也直接钻入内层，文本 / 图片仍走预览。
  core 新增 `TaskOp::ExtractEntry` 与 `TaskEvent::EntryExtracted`，
  单条目在后台提取到临时目录；应用内打开成功后以新标签页展示并保留浏览能力。
  临时目录退出时清理，异常退出由启动清扫兜底（只认本程序前缀、超过 24 小时才删）。
- **键盘与窗口细节**：目录条目上按 Enter 直接进入（此前只对文件有效）；
  弹出菜单打开时方向键 / Esc / Enter 交给菜单；标签页右键可「关闭其他 / 关闭全部」；
  窗口最大化状态也会记忆并还原；归档内路径匹配改为按段比较，兼容 `/` 与 `\` 混用。
- **记住多个密码**：密码环最多保存 8 个（DPAPI 加密、去重、最新在前），密码框可下拉选择；
  设置里关闭「记住密码」仍会清空全部。
- **预览窗口**：显示条目大小 / 压缩方法 / 修改时间，并可在当前可见列表里「上一项 / 下一项」切换。
- **状态收尾**：窗口标题跟随当前归档；切换或关闭标签页会清掉旧页的预览、注释与目录状态；
  最近打开菜单跳过已不存在的路径。

### 修复

- **用 `EntryId` 而不是表格下标定位条目**：解压、删除、改名/移动此前把当前列表
  下标直接当 `EntryId` 传给 core。现有后端恰好按下标编号所以没出过事，但这是
  契约之外的巧合（7z 过滤后还会重编号）；一旦后端改变编号方式就会操作到错误条目。
  现在统一从 `ArchiveEntry.id` 取。
- **密码重试指向正确的归档**：输错密码后的重试此前用当前标签页的归档路径，
  多标签下会去打开另一个包；现在跟随最近一次打开任务的路径。

### 测试

- 选择语义（单击 / Ctrl / Shift、锚点、可见顺序）、键盘导航（扩展 / 收缩 / 翻页 /
  空列表）、文件夹过滤（直接子项 vs 递归、前缀边界、反斜杠）、面包屑拆分、
  ETA 格式化、最近打开配置解析、密码环的去重 / 置顶 / 上限。

### 修复

- **zip 名字解码不再采信坏 CRC 的 Unicode Path 扩展**：`0x7075` 的 `name_crc`
  与原始名字不符时，此前仍按扩展给出的「UTF-8 / 置信 100」采用 `name()` 的
  lossy 结果，导致名字解成乱码却标着最高可信度。改为以 `name_raw()` 是否已是
  合法 UTF-8 作为唯一判据，否则回落到打分判定。补 `utf8-flag.zip` /
  `unicode-path.zip` / `unicode-path-bad-crc.zip` 三个夹具。

- **zip 时间戳时区错位**：读取 zip 时把 DOS 墙钟当 UTC 存进条目 `mtime`，解压落盘后
  在 UTC+8 机器上文件时间会晚 8 小时（03:04 → 11:04）；界面里 7z / tar 的时间又按
  UTC 显示，同样偏 8 小时。现在统一口径：条目 `mtime` 一律是真实时刻，zip 读取按
  本机时区还原，界面显示按本地时区格式化。新增 `thzip-core::time` 统一 Windows /
  Unix 的本地时间换算，写 zip / 读 zip / 显示三处共用。实测 +08:00 下
  `2020-01-02 03:04:05` 写进 zip 再解出为 `03:04:04`（DOS 2 秒粒度），与 7-Zip 一致。

### 测试

- 密码文件的 UTF-16 LE / BE BOM 用例（此前只覆盖 UTF-8 BOM）。
- `thzip-core::time`：本地墙钟往返、零时区下数值固定两例；`zip_write` 增加端到端用例
  （写 zip → 读回条目时间 → 解压后的文件时间都等于原本地墙钟）。

## [0.2.2] - 2026-11-25

### 新增

- **文件名编码判定升级**：`NameGuess { encoding, confidence, alternates }` 取代
  原先「UTF-8 优先、GBK 与 Shift-JIS 二选一」的二元比较。打分维度含替换字符数、
  假名占比、CJK 与伪汉字特征、控制字符与私用区、全半角混排；`confidence < 60`
  时推 `PlanWarning::NameEncodingAmbiguous` 并在界面提示可手动切换。
  CLI 新增 `--name-encoding auto|utf8|gbk|cp932|raw`，`raw` 输出 `%XX` 转义
  （`%` 自身转义为 `%25`，保证可逆）。`ExtractReport` 新增 `NameReport`，
  `--json` 输出 `name_encoding` / `name_confidence` / `name_renamed`。
- **CLI 密码来源扩展**：`--password-file <path>` 取首个非空行，支持 UTF-8 /
  UTF-16 LE / BE BOM；未给密码时按约定尝试同目录 `password.txt` /
  `解压密码.txt`，仅尝试一次，失败静默跳过。自动尝试的密码不写日志、
  不进 `--json`、不进崩溃报告。
- **`checksum` / `verify` 子命令**：`checksum` 按相对路径排序输出 `SHA256SUMS`
  兼容格式，与 `scripts/package.ps1` 产物一致；`verify` 逐条比对并输出
  `missing` / `extra` / `mismatch`，不一致时退出码非零。`test` 管包内 CRC，
  `verify` 管对外发布的指纹一致性。
- **日语界面**：新增第三种界面语言 `日本語`（语言循环：简体中文 → English → 日本語），
  覆盖全部 251 条界面文案、结构化错误原因与预检警告；占位符一致性由测试守护。
- **主题 `homepage` 字段**：`theme.toml` 的 `[meta]` 支持 `homepage`，设置窗口的
  主题信息行渲染为可点击链接；不填时静默省略。README 新增「主题作者」致谢区，
  为开放投稿做准备。
- **分卷预检**：预检面板显示「共 N 卷 / 已找到 M 卷 / 总大小」，缺卷时主按钮
  置灰并提示补齐；RAR 多卷单独标记，避免误判为损坏。

### 变更

- **7z 默认级别 6 → 3**（`Fast` + `Hc4` match finder）。文本数据打包提速约 4 倍，
  随机数据持平，压缩率仅降约 9%；同压缩级别口径下创建 7z 从「慢 4 倍」变为
  快于 7-Zip 26.04（1.34s ↔ 3.14s，2.35x）。追求极致压缩率可用 `--7z-level 6–9`。
  此前「创建 7z 慢」的结论来自不对等口径（L6 ↔ `-mx5`），基准已统一为 L3 ↔ `-mx3`。
- `FailReason::VolumeIncomplete` 的 `missing` 由 `String` 改为 `Vec<u32>`，
  缺卷时一次性列出全部缺失编号；中 / 英 / 日文案同步。
- `pack` 新增 `--volume-first-index`（默认 1），兼容从 `.000` 起编号的分卷。

## [0.2.1] - 2026-11-16

### 新增

- `main` 分支保护：改动必须走 pull request，`check` / `supply-chain` /
  `differential` / `long-path` 四个 CI 检查全绿才能合并；强推与删分支被禁；
  提交历史保持线性。详见 `CONTRIBUTING.md` 的「提交流程」。
- zip 加密条目现在支持**任意压缩方法组合**（含 AES+LZMA / AES+XZ）。
  WinZip AES 规范把加密条目的 compression method 记作 99、真实方法放在
  0x9901 extra field 里；zip crate 9.x 解析时已用真实方法覆盖 99 并按
  「先解密、再按真实方法解压」走完，因此加密条目一律交给它处理即可。
  原先的判断基于旧版 crate 的私有 API，前提已不成立。
  未加密的 LZMA / XZ 仍走本项目自己的解码器——字典上限与进度策略由本项目掌握。
  夹具 `aes-lzma.zip` / `aes-xz.zip` 按 AE-2 规范构造（7-Zip 与 pyzipper
  都写不出这个组合），生成脚本在 `tests/fixtures/generate/`。
- 流程冒烟测试：打开 → 预检 → 解压 → 取消。完整 egui_kittest 窗口测试需要
  真实 wgpu 后端，无头环境跑不了；改为在 `app/tests.rs` 里走 core 的同一条
  业务路径。
- 迁移回归测试：旧菜单 → 新菜单的替换顺序、旧 `*` 菜单清理、迁移幂等性。
  动注册表的测试用进程内互斥锁串行，避免并行测试互相删键。
- 开源社区文件：`CONTRIBUTING.md`、`SECURITY.md`、`CODE_OF_CONDUCT.md`、
  issue / PR 模板。README 补上徽章、安装方式、许可边界与致谢。
- Win11 右键菜单优化：
  - 菜单改为**按归档扩展名注册**（`.zip` / `.7z` / `.rar` / `.tar` 等 12 种），
    不再挂在 `*\shell` 下——之前右键任何一个 `.txt` 都会看到「解压到当前文件夹」。
  - 支持**多选批量传参**（`%1` → `%*` + `MultiSelectModel=Player`），一次选中多个文件
    能一次加进压缩包。
  - 新增**文件夹空白处**右键菜单（`Directory\Background\shell`，传 `%V`），
    在文件夹里点空白处即可把该文件夹打包。
  - 新增**「恢复 Win10 经典右键菜单」开关**：Win11 的紧凑菜单只显示通过
    `IExplorerCommand` + 应用标识注册的命令，注册表动词一律被塞进「显示更多选项」。
    该开关用 CLSID 掩码让资源管理器退回 Win10 风格菜单，菜单项直接出现在右键第一层。
  - 注册表变更后调用 `SHChangeNotify` 通知资源管理器重读，不必重启 explorer.exe。
  - 升级时自动清理旧版挂在 `*\shell` 下的菜单键。
- 代码签名通道：`scripts/sign.ps1`（PFX 文件或证书存储指纹两种方式，RFC 3161 时间戳，
  签完自动 verify）+ release.yml 的 Sign 步骤 + `docs/legal/signing.md`。
  无证书时 CI 明确跳过并打印指引——签名只剩「买证书」这一步。
- RAR 后端换成 `unrar-rs`（纯 Rust）：`copy_to` 把解码产物直接写进 sink，
  **条目流式解码**，内存占用与条目大小无关。旧的 16 MiB 内存上限与临时文件中转全部移除。
- CI：stable 测试 / clippy / fmt，tag 触发可复现打包并上传 Release。
- 差分测试：与固定 SHA-256 的 7-Zip 26.04 双向比对列出/解压、AES zip、AES 7z 与 7z 分卷。
- fuzz：4 个 cargo-fuzz 目标 + stable 确定性变异 smoke 测试。
- criterion 基准：格式嗅探、10k 条目 zip 列表、16 MiB 解压、4 MiB 7z 打包。
- 便携模式：exe 同目录存在 `portable.flag` 或 `themes/` 时，配置、日志、handoff 写入 `<exe>\config\`，首次启动从 `%APPDATA%` 迁移。
- CLI `--json`：`sniff` / `list` / `test` / `extract` / `pack` 输出单行 JSON。
- zip 归档注释：创建时可填写，打开后在标题旁显示提示。
- 主题包导出：设置页把当前主题目录打包为 zip。
- 条目预览：双击或工具栏按钮读取前 512 KiB，文本与 PNG / JPEG / GIF / BMP 弹窗显示，超限截断提示。
- CLI `--comment`：新建 zip 时写入归档注释；`list --json` 输出 comment 字段。
- 打包任务模板：保存/应用常用格式与压缩参数（不含密码），settings schema 升到 5。
- 7z 分卷创建：core 按字节切分，CLI `--volume-size`，GUI 打包对话框可选分卷大小。
- 限额扩到 9 项（总量 / 单条 / 条目数 / 压缩比 / 路径深度 / 路径长度 / 字典 / 套娃深度 / 保留空间），
  三档预设（严格 / 默认 / 宽松），设置页逐项可编辑并落盘；字段定义收敛到 `core::limits`，UI 只做适配。
- 解压前空间预检与磁盘格式检查：可用空间不足、FAT32 上超 4 GiB 的条目、包内含套娃归档都会进预检列表；
  「全部覆盖」、目标是 FAT32、含套娃归档、删除条目四类操作加二次确认。
- 任务暂停 / 继续：任务行新增 `❚❚` / `▶`，暂停在批量边界生效，取消时自动解除暂停。
- 命令面板、窗口位置记忆（离屏自动回落到主屏）、DPAPI 记住密码、CRC 列与列宽记忆、
  可疑条目过滤与图标、动效 / 高对比度开关。
- 无头 UI 冒烟测试（egui_kittest 3 项）、属性测试（proptest：core 10 项 + 主题清单/资源路径 2 项）、
  长路径回归 3 项、多句柄共享读回归 3 项。
- 与 7-Zip 26.04 的对比基准 `benches/vs_7zip.rs`；`THZIP_ENFORCE_REDLINE=1` 时未达红线直接非零退出。
- 供应链门禁 `deny.toml` + CI `cargo-deny`（本地 `cargo deny check` 四类检查全绿）：
  许可白名单补 OFL-1.1 / Ubuntu-font-1.0 / bzip2-1.0.6；字体栈 rustybuzz、ttf-parser 两条
  unmaintained 公告附理由忽略（resvg 0.45 卡住升级路径，且只处理本机主题图标）；
  顺带修掉 `thzip-app` / `thzip-cli` 对 `thzip-core` 的 `*` 版本要求（改成 `0.2.0`）；
  每周一 03:00 定时 fuzz 工作流（5 个目标）；
  CI 增加长路径 job、特性矩阵编译（`--no-default-features` / `svg-text` / `dhat`）与体积门禁。
- 伪本地化 `THZIP_PSEUDO_LOCALE=1`，配「漏翻」检测测试；`dhat` feature 出堆分析报告。
- 启动时清扫自身遗留的临时文件（前缀 + 后缀 + 最小年龄三重条件，不误删别人正在写的文件）。

### 变更

- 最低 Rust 版本提升到 1.93。
- MSVC 运行库改为静态链接（`.cargo/config.toml` 的 `+crt-static`）：exe 不再依赖
  `VCRUNTIME140.dll` / `MSVCP140.dll`，代价是各自增大 1 MiB 左右。
- 任务队列由无界改为有界（1024）+ 提交超时 5 s；同一路径的写操作按 `canonicalize` 键自动串行，
  避免两个任务同时改一个包；事件通道保持无界（worker 唯一上报途径，阻塞会死锁）。
- 解压改用 `Durability::Flush`、归档产出用 `Durability::Sync`：解压只保证原子替换，不再逐文件 fsync。
- 目标文件不存在时直写最终路径（`create_new`），省掉临时文件与改名；覆盖已有文件仍走完整原子替换。
- 写盘侧名字净化与读盘侧统一（L-4）：补设备名、非法字符、段尾点与空格、段长 255。
- RAR 单条内存上限 512 MiB → 16 MiB，超过走临时文件中转。
- 7z 重写不再对包内既有重名条目去重——之前会悄悄丢掉条目。
- `zip` 4.6.1 → 9.6.0：修掉 RUSTSEC-2026-0367 / 0368 / 0369 / 0429（四条都落在
  `ZipArchive::extract` / `ZipStreamReader::extract` 这组解压快捷 API 上，本项目一直自己走
  sink 解压、不解符号链接，但依赖带洞就不该留着）。顺带适配两处签名变化：
  `ZipFile::name()` 返回 `Result`（非 UTF-8 名字），`ZipWriter::set_comment()` 返回 `Result`（注释上限 32 KiB）。
- `app.rs` 拆分：状态 → `state.rs`、搜索 → `filter.rs`、打包 → `pack.rs`、改名 → `relocate.rs`、测试 → `tests.rs`，主文件约 1380 行。
- `sevenz-rust2` 升级到 0.24.2。
- 依赖例行升级（Dependabot 7 个 PR 一次性收口）：`zstd` 0.13 → 0.14、`lz4_flex` 0.12 → 0.14、
  `toml` 1.1.8 → 1.2.0、`fontdb` 0.23 → 0.24、`encoding_rs` 0.8.35 → 0.8.44、
  `flate2` 1.1.10 → 1.1.11、`crc32fast` 1.5.4 → 1.5.5；四个 CI 检查（含与 7-Zip 的差分测试）全绿。
  `dependabot.yml` 补上 `zstd` / `lz4_flex` 的 0.x 小版本 ignore，与其余解压后端同策略：
  这类升级走手动迁移 + 差分测试，不再自动开 PR。

### 性能

- 主程序体积 23.17 MiB → 21.13 MiB（−8.8%）后，因 RAR 后端换成纯 Rust 的 `unrar-rs`
  （纠错 / 并行 / CRC 加速代码随项目静态链入，约 +3.8 MiB）最终为 **24.92 MiB**，
  精简构建 23.65 MiB，7z 压缩分发后 10.74 MiB；CLI 7.18 MiB（7z 后 3.32 MiB）。
  中途的两笔支出：crt-static 静态链接 MSVC 运行库（各约 +1 MiB）、
  以及 zip 升到 9.6 修安全公告（+0.13 MiB）。
  - release profile 改为 `strip = "symbols"` + `lto = "fat"`。
  - `eframe` 关掉 `wayland` / `x11` / `web_screen_reader` / `system_fonts`（项目已自建完整 CJK 字体方案：内嵌 Noto Sans SC 子集 + Windows 字体 + fontdb 兜底）。
  - `wgpu` 只保留 D3D12 后端，去掉 Vulkan / Metal / GLES / WebGPU（Vulkan 的 `ash` 绑定单独就占 68 MB rlib）。
  - `resvg` 关掉 `text` / `system-fonts` / `raster-images`；`egui_extras` 关掉 default features。
  - `accesskit`（屏幕阅读器）与 `svg-text`（SVG 主题文字）做成 Cargo feature，`--no-default-features` 可出精简版。
- 8 MiB 以内的 zip 整包读入内存：10k 条目列表 328 ms → 8 ms；大包仍走文件流。
- 单文件流尺寸优先读元数据：gz 尾部 ISIZE、zstd/lz4 帧头 Content Size，避免打开即整包解压；bz2/xz 保留回退。
- **与 7-Zip 26.04 的对比**（24.2 MiB / 204 条目，三次取最小）：创建 zip 0.58 s 对 0.58 s（1.01x）、
  解压 zip 0.40 s 对 0.42 s（1.05x）、创建 7z 3.46 s 对 0.88 s（0.25x）。
  - 解压从 0.41x 提到 1.05x：逐文件 fsync 改 `Durability::Flush`、目录链校验加缓存、新建文件直写不建临时文件。
  - 创建 7z 从 6.6 s 降到 3.46 s：固态块批量提交（`push_archive_entries`，64 MiB / 512 条目一块，
    编码器不再按条目重建）+ LZMA2 并行分块（`from_level_mt`，块=字典，线程 ≤ 8）。
    剩余差距是纯 Rust `lzma-rust2` 与 7-Zip 手写汇编的差距，换 C 编码器与「零 C 依赖」冲突，明确不做。
- 打包脚本自动在 PATH 与常见安装目录查找 Inno Setup 的 `iscc`，并打印安装包 SHA-256。
- CLI 集成测试：`--json` 全流程与 7z 分卷创建/回读。

### 修复

- **构建**：`build.rs` 不再强依赖注册表定位 Windows SDK。之前 `winresource` 内部调用 `reg.exe` 查询 SDK 路径，在沙箱、域策略禁用 `reg.exe`、精简 CI 镜像下直接失败，错误信息只剩「系统找不到指定的路径」。现在先按标准路径探测 `rc.exe` 并设好 `RC_PATH` 绕开注册表，探测失败才退回注册表；panic 信息附带可操作提示。
- **安全**：解压根目录之下的祖先链含 junction / symlink 时不再越界写盘。之前只检查直接父目录，直接父目录不存在时检查必然通过，随后的建目录操作却会穿过祖先链接把内容写到解压根目录之外。改为从根目录逐级校验并逐级创建。
- **安全**：CRC 校验失败的条目不再落盘。之前只记录一条「CRC 不符」提示，随后照常提交，损坏内容已落到最终路径（zip 的 XZ / LZMA 条目走 `by_index_raw`，库层不校验 CRC，必然落盘）。现在临时文件被删除、目标位置保持原样。
- **数据**：重写归档时按实际落盘路径读回内容。之前用 `plan.items[].rel_path` 读取，而 sink 会对包内同名条目改名（`a.txt` → `a~1.txt`），导致第二个条目被写成第一个条目的内容。tar / 7z 的追加路径同样受影响，一并修正。
- 给归档自带重名条目的归档做改名操作不再误报重名：只检查**改名引入**的重名，归档原有的重名条目原样保留。
- 重写归档遇到无法写回的条目（符号链接、不支持的方法）时明确报错，不再报出难以定位的「读取条目失败」。
- 安装版带有 `themes/` 曾被误判为便携模式；现在检测 `unins000.exe`，安装版继续使用 `%APPDATA%`。
- CLI `--version` 曾输出旧的 `spell` 名称；现在输出 `thzip <版本> (THzip-SpellArchive)`。
- 7z 目录曾被写成 K_ANTI 反条目；升级后目录正确，并写入 Windows 属性（目录 0x10 / 文件 0x20，只读追加 0x01）。
- **安全（M-4）**：路径校验与落盘之间的 TOCTOU 窗口。校验用的是路径字符串，落盘前路径可能被换成链接。
  现在文件句柄打开后取 `GetFinalPathNameByHandleW` 拿真实路径，必须落在解压根目录之下，否则按 `ReparsePointWrite` 拒绝。
- **限额（L-1）**：压缩比检测对 tar / rar / 固实 7z 完全不触发（这些格式没有逐条 `packed`）。
  补整包口径（解压总量 / 归档体积），四个后端统一接入 `plan_safety_warnings`。
- **预览（L-3）**：`MemorySink` 不接预算、不校验 CRC，恶意包可让预览吃掉任意内存。
  改用 `Budget` + `crc32fast`，`into_parts` 返回完整性标志。
- **zip 追加（L-5）**：`reopen_rw` 按路径重开文件而不是复用句柄，改为 `rewind()`。
- **改名（L-6）**：`PlanAction::Rename` 的目标名在落到计划时被丢弃（只保留原始相对路径），
  大小写冲突检测成死代码。现在重新净化目标名并拼到根目录下，`case_collisions()` 供 UI 提示。
- **非 Windows（L-7）**：`set_mtime` 与可用空间探测原本在 Unix 上缺失，改用 `utimensat`（`UTIME_OMIT`）与 `statvfs`。
- **空间（L-8）**：可用空间不足只显示不拦截，改为 `ensure_space()` 返回 `FailReason::InsufficientSpace`，CLI 与 GUI 都据此拦。
- **RAR（L-9）**：单条 512 MiB 整条读进内存，降到 16 MiB。
- **注释（L-10）**：`raw_name` 的注释与实际用途不符（写着「用于落盘」），改为「原始字节，仅供诊断；落盘用 `display`」。

## [0.2.0] - 2026-11-15

### 新增

- zip 读写：Store / Deflate / Deflate64 / BZip2 / Zstd / PPMd / LZMA / XZ 读取，Store / Deflate / BZip2 / Zstd 写入，AES-256，zip64。
- 7z 读写：固实包、AES-256 头加密、LZMA2 级别与字典可调、`.7z.001` 分卷读取。
- tar 家族与单文件流：tar / gz / bz2 / xz / zst / lz4 读写（单文件流只读）。
- RAR 只读：列表、预检、解压、CRC 测试、密码、固实包、多卷、大条目临时文件中转。
- 安全解压：路径净化、显示名防护、限额熔断、原子覆盖、junction 防护、目录 mtime 还原。
- GUI：多标签页、后台预检、冲突跳过/覆盖/改名/自动编号、创建与追加、删除/重命名/移动/批量改名/正则改名。
- 桌面集成：托盘、单实例转交、资源管理器右键菜单、主题热重载、拖拽打开、快捷键、窗口大小持久化。
- 主题与文案：四套东方主题 + 素体回退、SVG 光栅化、九宫格进度条、主题粒子、内嵌 Noto Sans SC 子集、中英文全量 i18n。
- CLI：`sniff` / `list` / `test` / `extract` / `pack`。

### 变更

- 产品名由 SpellArchive 改为 THzip-SpellArchive；首次启动自动迁移 `%APPDATA%` 配置、单实例键、日志文件名与右键菜单。
- 设置 schema 升级到 4，新增排序键与窗口大小，缺失字段带默认值。
- 错误改为结构化 `FailReason`，由 UI 按当前语言翻译。

### 修复

- AES 条目 CRC 为 0 时不参与比较。
- 追加到加密 zip / 7z 时拒绝，避免新条目以明文写入。
- 固实/流式包跳过条目时正确 drain，避免后续条目错位。
- 缺卷时错误信息列出缺失卷号。
- 解压收尾按深度倒序恢复目录 mtime。
