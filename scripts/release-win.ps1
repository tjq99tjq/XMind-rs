<#
  一键发版（Windows / PowerShell 7）
  用法：
    ./scripts/release-win.ps1 -Version 0.3.1
    ./scripts/release-win.ps1 -Version 0.3.1 -NotesFile notes.md -Proxy http://127.0.0.1:7897

  做四件事：改版本号并刷新 Cargo.lock → 提交 → 打 tag 并推送 → 建 Release（CI 自动灌产物）。
  前置：CHANGELOG.md 里已经有 `## [版本] - 日期` 段；工作区干净或只剩本次发版改动。
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)][string]$Version,
  [string]$NotesFile = '',
  [string]$Proxy = '',
  [string]$Repo = 'tjq99tjq/XMind-rs'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $root
$tag = "v$Version"

if (-not (Select-String -LiteralPath 'CHANGELOG.md' -Pattern "## \[$Version\]" -Quiet)) {
  throw "CHANGELOG.md 缺少 ## [$Version] 段，先补日志再发版"
}

# 1. 版本号与 lock
$cargo = (Get-Content -LiteralPath 'Cargo.toml' -Raw) -replace '(?m)^version = "[^"]+"$', "version = `"$Version`""
Set-Content -LiteralPath 'Cargo.toml' -Value $cargo -NoNewline -Encoding utf8
& cargo build --release -p xmind-app -p xmind-cli
if ($LASTEXITCODE -ne 0) { throw '编译失败，停止发版' }

# 2. 提交
git add -A
git commit -m "chore(release): $Version"
if ($LASTEXITCODE -ne 0) { throw '提交失败（工作区可能没有改动）' }

# 3. tag + 推送
git tag -a $tag -m "$tag"
$extra = @()
if ($Proxy) { $extra = @('-c', "http.proxy=$Proxy") }
git @extra push origin main
if ($LASTEXITCODE -ne 0) { throw '推送 main 失败' }
git @extra push origin $tag
if ($LASTEXITCODE -ne 0) { throw '推送 tag 失败' }

# 4. 取凭据建 Release（git 凭据管理器里已有 GitHub 登录）
$credOut = "protocol=https`nhost=github.com`n`n" | git credential fill
$env:GH_TOKEN = (($credOut | Where-Object { $_ -match '^password=' }) -replace 'password=', '').Trim()
if (-not $env:GH_TOKEN) { throw '取不到 GitHub 凭据，先执行一次 git push 完成登录' }

$gh = 'C:\Program Files\GitHub CLI\gh.exe'
if (-not (Test-Path $gh)) { $gh = 'gh' }
if ($NotesFile) {
  & $gh release create $tag --repo $Repo --title $tag --notes-file $NotesFile --verify-tag
} else {
  & $gh release create $tag --repo $Repo --title $tag --notes "见 CHANGELOG.md 的 $Version 段" --verify-tag
}
if ($LASTEXITCODE -ne 0) { throw '创建 Release 失败' }

Write-Host "发布完成：https://github.com/$Repo/releases/tag/$tag"
Write-Host 'CI 构建完成后用 gh release view 核对产物是否齐全'
