#!/usr/bin/env bash
# 圆桌派 · Round Table 安装脚本（macOS / Linux）
# 用法：./install.sh [--prefix DIR] [--no-build]
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${HOME}/.local/bin"
NO_BUILD=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix) PREFIX="$2"; shift 2 ;;
    --no-build) NO_BUILD=1; shift ;;
    -h|--help)
      echo "用法：./install.sh [--prefix DIR] [--no-build]"
      echo "  --prefix DIR   安装可执行文件的目录（默认 ~/.local/bin）"
      echo "  --no-build     跳过 cargo build --release，直接使用已构建产物"
      exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done

BIN="$ROOT_DIR/target/release/agent-round-table"

if [[ "$NO_BUILD" -eq 0 ]]; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "未找到 cargo，请先安装 Rust 工具链：https://rustup.rs" >&2
    exit 1
  fi
  echo "==> 正在构建 agent-round-table（release）…"
  (cd "$ROOT_DIR" && cargo build --release)
fi

if [[ ! -x "$BIN" ]]; then
  echo "未找到可执行文件：$BIN（请先运行 cargo build --release）" >&2
  exit 1
fi

mkdir -p "$PREFIX" "$HOME/.agent-round-table"
cp "$BIN" "$PREFIX/agent-round-table"
chmod 755 "$PREFIX/agent-round-table"

# 同时安装前端静态资源到 ~/.agent-round-table/web，便于从任意目录启动
rm -rf "$HOME/.agent-round-table/web"
cp -R "$ROOT_DIR/web" "$HOME/.agent-round-table/web"

echo "✅ 已安装：$PREFIX/agent-round-table"
case ":$PATH:" in
  *":$PREFIX:"*) ;;
  *) echo "提示：$PREFIX 不在 PATH 中，请把下面一行加入 shell 配置："
     echo "  export PATH=\"$PREFIX:\$PATH\"" ;;
esac
echo
echo "下一步："
echo "  agent-round-table doctor                  # 检查引擎与模型平台"
echo "  agent-round-table serve                   # 启动服务（默认 http://127.0.0.1:8779）"
echo "数据目录：$HOME/.agent-round-table"
