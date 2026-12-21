# 圆桌派 · Round Table 安装脚本（Windows PowerShell）
# 用法：.\install.ps1 [-Prefix DIR] [-NoBuild]
param(
  [string]$Prefix = "$HOME\.local\bin",
  [switch]$NoBuild
)

$ErrorActionPreference = 'Stop'
$RootDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Bin = Join-Path $RootDir 'target\release\agent-round-table.exe'

if (-not $NoBuild) {
  if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error '未找到 cargo，请先安装 Rust 工具链：https://rustup.rs'
    exit 1
  }
  Write-Host '==> 正在构建 agent-round-table（release）…'
  Push-Location $RootDir
  try { cargo build --release } finally { Pop-Location }
}

if (-not (Test-Path $Bin)) {
  Write-Error "未找到可执行文件：$Bin（请先运行 cargo build --release）"
  exit 1
}

New-Item -ItemType Directory -Force -Path $Prefix | Out-Null
New-Item -ItemType Directory -Force -Path "$HOME\.agent-round-table" | Out-Null
Copy-Item $Bin (Join-Path $Prefix 'agent-round-table.exe') -Force

$WebDest = Join-Path "$HOME\.agent-round-table" 'web'
if (Test-Path $WebDest) { Remove-Item -Recurse -Force $WebDest }
Copy-Item -Recurse (Join-Path $RootDir 'web') $WebDest

Write-Host "✅ 已安装：$(Join-Path $Prefix 'agent-round-table.exe')"
$UserPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($UserPath -notlike "*$Prefix*") {
  Write-Host "提示：请把下列目录加入 PATH：$Prefix"
}
Write-Host ''
Write-Host '下一步：'
Write-Host '  agent-round-table doctor    # 检查引擎与模型平台'
Write-Host '  agent-round-table serve     # 启动服务（默认 http://127.0.0.1:8779）'
Write-Host "数据目录：$HOME\.agent-round-table"
