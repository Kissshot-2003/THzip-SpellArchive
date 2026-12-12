# Win11 现代右键菜单（IExplorerCommand）设计

状态：设计稿，未实现。当前行为见 HANDOVER §7.8。

## 目标

THzip 的菜单出现在 Windows 11 右键菜单的**第一层**，而不是「显示更多选项」里。
保留现有旧式动词作为 Win10 与降级路径。

## 现状与问题

- 现在用 `winreg` 往 HKCU 写 `*\shell\THzip-SpellArchive*` 旧式动词。
- Win11 把这些动词收进「显示更多选项」。
- 现在的「恢复经典菜单」开关改的是**整个系统**的菜单风格，代价太大，不能作为默认方案。

## 机制（依据 Microsoft Learn：Add a File Explorer context menu command to a packaged desktop app）

1. 原生 DLL 实现 `IExplorerCommand`（COM 类）。
2. 应用必须**有包标识（package identity）**：打包应用用 MSIX；未打包的 Win32 应用用
   **稀疏包（sparse package）**。
3. 包清单里注册 `comServer` 扩展与 `windows.fileExplorerContextMenus` 扩展
   （`desktop4:FileExplorerContextMenus`），把命令 CLSID 绑定到文件类型。
4. Explorer 加载 DLL，调用 `GetTitle` / `GetIcon` / `GetState` 构建菜单，
   `Invoke` 时执行动作。

## 关键约束

- **稀疏包 MSIX 必须签名。** 这直接耦合现有技术债 #15（无代码签名证书）：
  没有证书，现代菜单无法落地。这是本项目的第一个真正依赖签名的功能。
- `GetTitle` / `GetState` 在 Explorer 的 UI 路径上同步执行，必须快：
  只读进程内静态信息，不做 IO；真正的动作在 `Invoke` 里启动主 exe。
- DLL 加载进 explorer.exe：任何 panic 都不能跨 FFI 边界，入口一律 `catch_unwind`。
- 菜单文案要跟随界面语言（现在旧式菜单靠重装注册表项实现；现代菜单改为
  `GetTitle` 运行时按 prefs 语言返回，不需要重装）。

## 架构

```
crates/thzip-shell-ext/          # 新增 cdylib（只链 windows 相关依赖）
  src/lib.rs                     # DllGetClassObject / DllCanUnloadNow
  src/command.rs                 # IExplorerCommand + IEnumExplorerCommand
  src/strings.rs                 # 菜单文案（读 prefs 语言，读不到用 zh-CN）
packaging/sparse/                # 稀疏包清单与注册脚本
  AppxManifest.xml
  THzip.ShellMenu.msix (构建产物)
```

- COM 实现建议用 `windows` crate 的 `#[implement]`（类型安全、代码短）。
  该 crate 只进 cdylib，不进主程序，不影响主 exe 体积门禁。
- `Invoke` 拿到选中路径后，用与旧式动词相同的命令行：
  `"<exe>" --extract-here "<path>"`、`--extract-to`、`--add`、直接打开。
  主 exe 的单实例与 handoff 机制已经把这些动词接好了，无需改主程序。
- 子命令（EnumSubCommands）：打开 / 解压到当前文件夹 / 解压到单独文件夹 / 添加到 zip，
  与旧式菜单一一对应。

## 注册与安装

- 安装时（Inno）把稀疏包 `Add-AppxPackage -Register AppxManifest.xml` 或安装签名后的 msix。
- 卸载时 `Remove-AppxPackage`。
- 开发期可以用 `-Register` 方式免安装调试，但仍需包身签名才能被 Explorer 接受。

## 里程碑

1. **M1**：`thzip-shell-ext` 骨架，`DllGetClassObject` 可用，单元测试在进程内调 `GetTitle`。
2. **M2**：`IExplorerCommand` 四个子命令 + `IEnumExplorerCommand`。
3. **M3**：稀疏包清单与 Inno 注册步骤；Win11 实机验收清单。
4. **M4**：签名证书接入后发布（依赖技术债 #15）。

## 风险与备选

- 没证书时：只保留旧式动词 + 经典菜单开关（现状）。
- 稀疏包在某些企业策略下被禁：保留旧式动词作为回退，菜单重复出现时
  可以用设置里的开关关闭旧式注册。
- 若 `windows` crate 的 COM 宏在当前工具链上有坑：退回手写 vtable
  （与 `taskbar.rs` 相同的做法）。
