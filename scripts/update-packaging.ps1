# 从一次发布的产物生成 winget / Scoop 清单（填充版本号、日期与哈希）。
#
# 用法：powershell -File scripts/update-packaging.ps1 `
#          -Version 0.3.0 `
#          -SetupExe dist\THzip-SpellArchive-0.3.0-setup.exe `
#          -PortableZip dist\THzip-SpellArchive.zip
# 输出：packaging\out\winget\*.yaml 与 packaging\out\scoop\*.json
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$SetupExe,
    [Parameter(Mandatory = $true)][string]$PortableZip,
    [string]$OutDir = "packaging\out"
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$date = (Get-Date).ToString('yyyy-MM-dd')
$setupHash = (Get-FileHash -LiteralPath $SetupExe -Algorithm SHA256).Hash.ToLowerInvariant()
$zipHash = (Get-FileHash -LiteralPath $PortableZip -Algorithm SHA256).Hash.ToLowerInvariant()

$out = Join-Path $root $OutDir
$wingetOut = Join-Path $out "winget"
$scoopOut = Join-Path $out "scoop"
New-Item -ItemType Directory -Force -Path $wingetOut, $scoopOut | Out-Null

# 模板里遗留任何占位符都直接失败，避免把半成品清单提上去。
function Expand-Template([string]$Text, [hashtable]$Values) {
    foreach ($key in $Values.Keys) {
        $Text = $Text.Replace($key, $Values[$key])
    }
    if ($Text -match '__[A-Z0-9_]+__') {
        throw "模板仍有未替换的占位符：$($Matches[0])"
    }
    return $Text
}

$wingetValues = @{
    '__VERSION__'      = $Version
    '__DATE__'         = $date
    '__SHA256_SETUP__' = $setupHash
}
foreach ($file in Get-ChildItem (Join-Path $root "packaging\winget") -Filter *.yaml) {
    $text = [IO.File]::ReadAllText($file.FullName, [Text.Encoding]::UTF8)
    $expanded = Expand-Template $text $wingetValues
    $target = Join-Path $wingetOut $file.Name
    [IO.File]::WriteAllText($target, $expanded, [Text.UTF8Encoding]::new($false))
    Write-Host "winget: $target"
}

$scoopFile = Join-Path $root "packaging\scoop\thzip-spellarchive.json"
$scoopText = [IO.File]::ReadAllText($scoopFile, [Text.Encoding]::UTF8)
$scoopExpanded = Expand-Template $scoopText @{
    '__VERSION__'    = $Version
    '__SHA256_ZIP__' = $zipHash
}
$scoopTarget = Join-Path $scoopOut "thzip-spellarchive.json"
[IO.File]::WriteAllText($scoopTarget, $scoopExpanded, [Text.UTF8Encoding]::new($false))
Write-Host "scoop: $scoopTarget"

Write-Host "完成。提交步骤见 packaging/README.md。"
