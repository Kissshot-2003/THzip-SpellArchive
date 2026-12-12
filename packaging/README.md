# 分发清单（winget / Scoop）

`packaging/winget` 与 `packaging/scoop` 是带占位符的模板，**不要直接提交**。
每次发布后用发布产物生成填好的清单：

```powershell
powershell -File scripts/update-packaging.ps1 `
  -Version 0.3.0 `
  -SetupExe dist\THzip-SpellArchive-0.3.0-setup.exe `
  -PortableZip dist\THzip-SpellArchive.zip
```

产物在 `packaging\out\`（已被 .gitignore 忽略）。

## winget

1. 打开 `packaging\out\winget\`，确认三个文件版本一致。
2. `winget validate --manifest <目录>` 通过后，本地试装：
   `winget install --manifest <目录>`。
3. Fork [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs)，把三个
   文件放到 `manifests/k/Kissshot2003/THzip/<版本>/`，提 PR。
4. 首次提交需要等人工审核（通常几天）；之后版本更新由 wingetcreate 自动校验。

## Scoop

1. 把 `packaging\out\scoop\thzip-spellarchive.json` 放进任意 bucket 仓库
   （例如你自己的 bucket 或 `scoop install` 时添加的私人 bucket）。
2. `scoop bucket add <bucket> <仓库地址>` 后 `scoop install thzip-spellarchive`。
3. 清单带 `checkver` / `autoupdate`，新版本可 `scoop update` 自动跟进
   （hash 需在 bucket 的 CI 或手动更新）。

发布工作流会上传 `SHA256SUMS-release.txt`，两份清单的哈希都以它为准。
