# 圆桌派 · Round Table 卸载脚本（Windows PowerShell）
# 默认只卸载可执行文件与静态资源，加 -Purge 时一并删除数据目录。
param(
  [string]$Prefix = "$HOME\.local\bin",
  [switch]$Purge
)

$ErrorActionPreference = 'Stop'
$Exe = Join-Path $Prefix 'agent-round-table.exe'
if (Test-Path $Exe) {
  Remove-Item -Force $Exe
  Write-Host "已移除可执行文件：$Exe"
} else {
  Write-Host "未找到 $Exe（可用 -Prefix 指定其他目录）"
}

$WebDir = Join-Path "$HOME\.agent-round-table" 'web'
if (Test-Path $WebDir) {
  Remove-Item -Recurse -Force $WebDir
  Write-Host "已移除前端静态资源：$WebDir"
}

if ($Purge) {
  $ans = Read-Host '确认删除数据目录 ~/.agent-round-table（包含会话、配置与密钥）？[y/N]'
  if ($ans -match '^[Yy]$') {
    Remove-Item -Recurse -Force "$HOME\.agent-round-table"
    Write-Host '已删除数据目录'
  } else {
    Write-Host '已跳过数据目录删除'
  }
} else {
  Write-Host "数据目录保留：$HOME\.agent-round-table（如需删除请加 -Purge）"
}
