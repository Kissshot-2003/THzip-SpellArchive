# 基准回归对比：在基线 ref 与当前工作区各跑一遍 criterion，用 critcmp 对比，
# 超过阈值的变慢会让脚本以非零码退出。
#
# 用法：powershell -File scripts/bench-compare.ps1 [-Baseline main] [-Threshold 20] [-Bench natural_sort]
# 依赖：critcmp（cargo install critcmp 或在 CI 里用 taiki-e/install-action@critcmp）。
param(
    [string]$Baseline = "main",
    [double]$Threshold = 20.0,
    [string[]]$Bench = @("classify", "list_entries", "extract_zip", "pack_sevenz", "natural_sort")
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$worktree = Join-Path $root "target\bench-baseline"

if (-not (Get-Command critcmp -ErrorAction SilentlyContinue)) {
    throw "critcmp 未安装：cargo install critcmp"
}

# 上一次残留的 worktree 先清掉，否则 git worktree add 会拒绝。
git -C $root worktree remove --force $worktree 2>$null | Out-Null
git -C $root worktree add --detach $worktree $Baseline | Out-Null
if ($LASTEXITCODE -ne 0) { throw "git worktree add 失败：$Baseline" }

# 两个 worktree 共用一个 target 目录，criterion 的基线数据才会写进同一处，
# critcmp 才能按名字对比。
$sharedTarget = Join-Path $root "target"
$benchArgs = @()
foreach ($name in $Bench) { $benchArgs += @("--bench", $name) }

try {
    Write-Host "== 基线 $Baseline =="
    Push-Location $worktree
    $env:CARGO_TARGET_DIR = $sharedTarget
    cargo bench -p thzip-core @benchArgs -- --quick --save-baseline main
    if ($LASTEXITCODE -ne 0) { throw "基线基准运行失败" }
    Pop-Location

    Write-Host "== 当前工作区 =="
    Push-Location $root
    $env:CARGO_TARGET_DIR = $sharedTarget
    cargo bench -p thzip-core @benchArgs -- --quick --save-baseline pr
    if ($LASTEXITCODE -ne 0) { throw "当前基准运行失败" }
    Pop-Location
} finally {
    Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
    git -C $root worktree remove --force $worktree 2>$null | Out-Null
}

# 只列出超过阈值的差异；有「变慢」行即失败。
$report = critcmp main pr --threshold $Threshold
$report | ForEach-Object { Write-Host $_ }
$reportText = $report -join "`n"
$slower = [regex]::Matches($reportText, '(\d+(?:\.\d+)?)x slower')
if ($slower.Count -gt 0) {
    $factors = $slower | ForEach-Object { [double]$_.Groups[1].Value } | Sort-Object -Descending
    Write-Host "FAIL: $($slower.Count) 项基准变慢超过 $Threshold%，最大 $($factors[0])x"
    exit 1
}
Write-Host "OK: 无超过 $Threshold% 的变慢"
