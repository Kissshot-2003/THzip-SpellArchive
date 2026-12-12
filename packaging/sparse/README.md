# 稀疏包（sparse package）注册说明

现代右键菜单要求应用具有**包标识**。未打包的 Win32 应用通过稀疏包获得标识，
清单在 `AppxManifest.xml`。设计背景见 `docs/design/win11-context-menu.md`。

## 目录结构（注册时的包根）

```text
packaging/sparse/
  AppxManifest.xml
  thzip-spellarchive.exe        # 主程序（或指向安装目录的别名）
  thzip-shell-ext.dll           # cargo build -p thzip-shell-ext --release 的产物
  Assets/
    Square44x44Logo.png
    Square150x150Logo.png
    StoreLogo.png
```

## 注册 / 卸载

```powershell
# 开发期：loose-file 注册（需要开发者模式或签名）
Add-AppxPackage -Register .\packaging\sparse\AppxManifest.xml

# 卸载
Get-AppxPackage THzip.ShellMenu | Remove-AppxPackage
```

安装版由 Inno 在安装步骤里做同样的注册，卸载时反向执行。

## 还没就绪的部分（M2+）

- 包身签名：`Identity/Publisher` 必须与证书主题一致，没有证书时只能在开发者模式下调试。
- `Assets/` 下的图标尚未生成。
- `thzip-shell-ext.dll` 目前只有 M1 的命令对象（标题 / 状态 / 打开），
  子命令（解压到当前文件夹等）在 M2 接入。
