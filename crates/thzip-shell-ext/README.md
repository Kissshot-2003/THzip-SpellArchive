# thzip-shell-ext

THzip 的 Windows 资源管理器外壳扩展：一个 COM 服务器 DLL，
实现 Win11 现代右键菜单所需的 `IExplorerCommand`。

设计文档：`docs/design/win11-context-menu.md`（在 UI 收尾 PR 中）。

## 当前进度（M1–M2）

- `DllGetClassObject` / `DllCanUnloadNow` 导出，类工厂只产出命令对象。
- 根命令 `IExplorerCommand`：标题、启用状态、`EnumSubCommands` 返回 4 个子命令。
- 子命令：打开归档 / 解压到当前文件夹 / 解压到单独文件夹 / 添加到 zip，
  分别对应主程序的 `--extract-here` / `--extract-to` / `--add` 命令行。
- 菜单文案按 `prefs.toml` 的 `locale` 本地化（zh-CN / en-US / ja-JP），
  每进程读一次。
- 单元测试在进程内实例化命令对象、枚举子命令并读取标题，验证 vtable 与引用计数。

## 构建

```powershell
cargo build -p thzip-shell-ext --release
# 产物：target/release/thzip_shell_ext.dll
```

## 注册

见 `packaging/sparse/README.md`：通过稀疏包获得包标识后，
资源管理器才会加载本 DLL。

## 约定

- 本 DLL 会被加载进 explorer.exe：导出函数一律 `catch_unwind`，
  菜单构建路径（GetTitle / GetState）不做任何 IO。
- 主程序位置：优先环境变量 `THZIP_EXE`，否则取本 DLL 同目录的
  `thzip-spellarchive.exe`。
