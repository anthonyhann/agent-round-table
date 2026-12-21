#!/usr/bin/env bash
# 圆桌派 · Round Table 卸载脚本（macOS / Linux）
# 默认只卸载可执行文件与静态资源，加 --purge 时一并删除数据目录。
set -euo pipefail

PREFIX="${HOME}/.local/bin"
PURGE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix) PREFIX="$2"; shift 2 ;;
    --purge) PURGE=1; shift ;;
    -h|--help)
      echo "用法：./uninstall.sh [--prefix DIR] [--purge]"
      echo "  --prefix DIR   可执行文件所在目录（默认 ~/.local/bin）"
      echo "  --purge        同时删除数据目录 ~/.agent-round-table（不可恢复）"
      exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done

if [[ -f "$PREFIX/agent-round-table" ]]; then
  rm -f "$PREFIX/agent-round-table"
  echo "已移除可执行文件：$PREFIX/agent-round-table"
else
  echo "未找到 $PREFIX/agent-round-table（可能安装在其他目录，可用 --prefix 指定）"
fi

rm -rf "$HOME/.agent-round-table/web"
echo "已移除前端静态资源：$HOME/.agent-round-table/web"

if [[ "$PURGE" -eq 1 ]]; then
  read -r -p "确认删除数据目录 ~/.agent-round-table（包含会话、配置与密钥）？[y/N] " ans
  if [[ "$ans" =~ ^[Yy]$ ]]; then
    rm -rf "$HOME/.agent-round-table"
    echo "已删除数据目录"
  else
    echo "已跳过数据目录删除"
  fi
else
  echo "数据目录保留：$HOME/.agent-round-table（如需删除请加 --purge）"
fi
