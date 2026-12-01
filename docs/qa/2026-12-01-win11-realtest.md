# 本机实机测试报告 — 2026-12-01

> 目的：在真实 Windows 桌面上把 0.2.2 之后的主线跑一遍，覆盖 GUI 打开、CLI 全格式
> 往返、第三方 7-Zip 交叉校验、加密 / 分卷 / 冲突策略 / 安全边界，并记录发现的缺陷。
>
> 测试对象：`main` @ `a0a6225`（#44 依赖补丁升级 + 文档基线）
> + 本次维护改动（见第 4 节）。

## 0. 结论

- `cargo test --workspace` **235 项全过**；`cargo fmt --check` / `cargo clippy -D warnings` 干净。
- CLI 实机矩阵 **102 项全过**：14 种容器/压缩组合 × pack → list → CRC 测试 → 解压 →
  逐文件 SHA-256 比对 → 7-Zip 26.03 交叉解压比对，另外覆盖 AES、分卷、追加、注释、
  四种冲突策略、单文件流、RAR、路径穿越、长路径、checksum。
- GUI 实机打开 zip 正常：9 条目、中文名、大小/压缩后/比率/方法/时间/CRC 列齐全，
  主题、语言、工具栏（符卡皮肤）均按预期渲染。
- 体积门禁通过：GUI 24.57 MiB / 27、CLI 6.90 MiB / 8；`scripts/package.ps1` 打出
  `dist/THzip-SpellArchive-0.2.2-setup.exe`（SHA-256 `eb6733b6…96ca4`）。
- 发现并修复 **1 个真实缺陷**：zip 解压出的文件时间在 UTC+8 机器上晚 8 小时
  （界面显示 7z / tar 的时间又偏 8 小时），已归一为「条目存真实时刻、界面按本地显示」。

## 1. 环境

| 项 | 值 |
|---|---|
| 系统 | Windows 11 专业工作站版 10.0.26300 |
| CPU / 内存 | AMD Ryzen 5 5600 / 31.9 GiB |
| 时区 | China Standard Time（UTC+08:00） |
| 长路径 | `LongPathsEnabled = 1` |
| Rust | 1.99.1 stable-x86_64-pc-windows-msvc |
| MSVC | VS 2026 BuildTools 18.10.3，MSVC 14.51.36231 |
| 第三方对照 | 7-Zip 26.03 x64（`C:\Program Files\7-Zip\7z.exe`） |
| 辅助校验 | Python 3.14.8 + pyzipper 0.4.0（WinZip AES） |

## 2. 自动化验收

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo build --release -p thzip-app -p thzip-cli
```

结果：fmt / clippy 退出码 0；测试 235 通过（core 161 / app 68 / cli 6），
无 failed / ignored。

另外把 `THZIP_7Z` 指向本机 7-Zip 26.03 单独跑了差分套件：
`cargo test -p thzip-core --test differential` **8/8 通过**——列表一致、双向解压、
AES zip / AES 7z、分卷拼接、密码互操作。

以下为按测试二进制拆分：

| 目标 | 数量 |
|---|---:|
| `thzip-core` lib | 71 |
| `tests/zip_backend.rs` | 13 |
| `tests/zip_write.rs` | 11 |
| `tests/task_runner.rs` | 10 |
| `tests/property.rs` | 10 |
| `tests/differential.rs`（含 7-Zip 对照） | 8 |
| `tests/name_fixtures.rs` | 8 |
| `tests/sevenz_write.rs` | 7 |
| `tests/tar_write.rs` | 6 |
| `tests/rar_backend.rs` | 5 |
| `tests/extract_safety.rs` | 3 |
| `tests/long_path.rs` | 3 |
| `tests/file_sharing.rs` | 3 |
| `tests/stream_backend.rs` / `tar_backend.rs` / `fuzz_smoke.rs` | 3 |
| `thzip-app` 单元测试 | 68 |
| `thzip-cli`（单元 1 + `cli.rs` 5） | 6 |
| **合计** | **235** |

## 3. CLI 实机矩阵

测试脚本：`%TEMP%\opencode\thzip-realtest.ps1`（本次临时脚本，未入库）。
样本树含中文文件名、空格、三层嵌套、空文件、1 MiB 随机二进制，
其中一个文件时间固定为 `2020-01-02 03:04:05`。

| 容器 / 参数 | 大小 | pack | list | CRC | 解压字节比对 | 7-Zip 交叉 |
|---|---:|---|---|---|---|---|
| zip · Deflate | 1 049 936 B | 284 ms | ✅ | ✅ | ✅ | ✅ |
| zip · Store | 1 049 598 B | 40 ms | ✅ | ✅ | ✅ | ✅ |
| zip · BZip2 | 1 055 256 B | 1 530 ms | ✅ | ✅ | ✅ | ✅ |
| zip · Zstd | 1 049 676 B | 47 ms | ✅ | ✅ | ✅ | ✅ |
| zip · AES-256 | 1 050 236 B | 676 ms | ✅ | ✅ | ✅ | ✅（ASCII 密码） |
| 7z · LZMA2 L3 | 1 049 061 B | 862 ms | ✅ | ✅ | ✅ | ✅ |
| 7z · COPY | 1 048 987 B | 52 ms | ✅ | ✅ | ✅ | ✅ |
| 7z · AES-256 头加密 | 1 049 192 B | 1 135 ms | ✅ | ✅ | ✅ | ✅ |
| tar | 1 056 256 B | 35 ms | ✅ | ✅ | ✅ | ✅ |
| tar.gz | 1 049 385 B | 293 ms | ✅ | ✅ | ✅ | ✅ |
| tar.bz2 | 1 054 771 B | 1 047 ms | ✅ | ✅ | ✅ | ✅ |
| tar.xz | 1 050 116 B | 740 ms | ✅ | ✅ | ✅ | ✅ |
| tar.zst | 1 050 888 B | 39 ms | ✅ | ✅ | ✅ | ✅ |
| tar.lz4 | 1 049 429 B | 30 ms | ✅ | ✅ | ✅ | 跳过（7-Zip 不支持 lz4） |

> 7-Zip 对 `.tar.*` 只吐内层 `.tar`，交叉校验时解了两次；这是 7-Zip 的既定行为。

附加用例：

- 加密：zip 无密码 `test` 失败、7z 头加密无密码 `list` 失败（符合预期）。
- 分卷：`--volume-size 1` 生成 2 卷，按 `.7z.001` 直接解压与源树一致。
- 追加：zip 追加后条目 9 → 10；注释 `--comment` 回读一致。
- 冲突策略：跳过（不动已有）、覆盖、改名（`a~1.txt`）、自动编号（`a (1).txt`）全部正确。
- 单文件流：`.txt.gz` 识别为 gz，解压内容一致。
- RAR：`version.rar` 解出 `VERSION = unrar-0.4.0`；`crypted.rar` 无密码 `test` 失败；
  `solid.rar` 可列出。
- 安全：自造 `../escaped.txt`、`C:/abs-escaped.txt` 条目的 zip，解压后三处越界路径均不存在。
- 长路径：337 字符的条目在 `LongPathsEnabled=1` 下往返成功。
- `checksum --json`：6 条 SHA-256 与源树一致。

## 4. 发现的问题

### 4.1 zip 解压后文件时间晚 8 小时（已修复）

复现：

```powershell
# 源文件 mtime = 2020-01-02 03:04:05 (+08:00)
thzip pack out.zip src
thzip extract out.zip dst
(Get-Item dst\src\a.txt).LastWriteTime      # 旧版本：2020-01-02 11:04:04
```

- 旧行为：zip 解出的文件比源文件晚 8 小时；同一台机器上界面里 7z / tar 的时间反而
  被按 UTC 显示，也偏 8 小时。
- 原因：zip 的 DOS 时间是无时区**本地墙钟**，读取时被当成 UTC 存进 `entry.mtime`；
  解压落盘按真实时刻写，于是在 UTC+8 偏移；界面又按 UTC 格式化，掩盖了 zip 的偏移，
  却暴露了 7z / tar 的偏移。
- 修复：新增 `thzip-core::time`（Windows 用 `SystemTimeToFileTime` +
  `LocalFileTimeToFileTime`，Unix 用 `mktime` / `localtime_r`），统一三处口径：
  - 读 zip：本地墙钟 → 真实时刻；
  - 写 zip：真实时刻 → 本地墙钟（原来是 Windows 手写、非 Windows 直接用 UTC）；
  - 界面：真实时刻 → 本地时间格式化。
- 验证：`2020-01-02 03:04:05` 写入 zip 再解出为 `03:04:04`（DOS 2 秒粒度），
  与 7-Zip 26.03 解同一包的结果一致；7z / tar / rar 不受影响。
- 回归：新增 `thzip-core::time` 两个单元测试（本地墙钟往返、UTC 时区下数值固定）。

### 4.2 非缺陷，但值得记录

- **7-Zip CLI 的非 ASCII 密码**：7-Zip 26.03 命令行对 `p@ss-中文123` 这类密码读 thzip
  造的 AES zip 会报 `Wrong password`，用 7-Zip 自己创建时也直接失败；改用 pyzipper
  （WinZip AES 参考实现）双向验证通过——thzip 读 pyzipper 的包、pyzipper 读 thzip 的包
  都正常。判断为 7-Zip 命令行的密码编码限制，不是 thzip 的 AES 实现问题。
- **7-Zip 不支持 lz4**，交叉校验只能跳过。
- **GUI 自动化受限**：egui 的 accesskit 树能读到按钮、表格、条目，但主题下拉弹层
  点不开（UIA 里没有弹层节点），主题切换仍需人工点；不影响功能本身。

## 5. 环境备注（不是仓库问题）

本机 VS 2026 BuildTools 的 `vcvars64.bat` 没有把 Windows SDK 的 UCRT 目录写进
`LIB` / `INCLUDE`，直接 `cargo build` 会报：

```
LINK : fatal error LNK1104: 无法打开文件“libucrt.lib”
```

手动补上后即可正常编译（本次测试即用这种方式）：

```bat
call "...\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
set "LIB=C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0\ucrt\x64;%LIB%"
set "INCLUDE=C:\Program Files (x86)\Windows Kits\10\Include\10.0.26100.0\ucrt;%INCLUDE%"
```

## 6. 仍待人工确认

- GUI 解压/创建走真实系统对话框（`rfd`）的完整链路：本次只验证到「打开归档 + 列表
  渲染」，解压/创建由 CLI 同一套 core 路径覆盖。
- 主题下拉 5 项、语言三态循环、右键菜单注册与托盘行为，需要人工点一遍。
