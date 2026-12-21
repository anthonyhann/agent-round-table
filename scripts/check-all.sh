#!/usr/bin/env bash
# 一键检查：编译 + 测试 + 前端语法 + 脱敏门禁
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

echo "==> cargo check"
cargo check --quiet

echo "==> cargo test"
cargo test --quiet

echo "==> 前端 JS 语法检查"
if command -v node >/dev/null 2>&1; then
  for f in web/assets/js/*.js web/assets/js/views/*.js; do
    node --input-type=module --check < "$f"
  done
  echo "✅ JS 语法通过"
else
  echo "⚠️ 未找到 node，跳过 JS 语法检查"
fi

echo "==> 脱敏门禁"
bash scripts/check-sensitive.sh

echo "✅ 全部检查通过"
