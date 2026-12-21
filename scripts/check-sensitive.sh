#!/usr/bin/env bash
# 脱敏门禁：检查仓库中是否残留旧品牌、内部平台或公司相关词汇，以及 .py 残留文件。
# 命中任意一项即返回非零退出码。
set -uo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

# 词表（不区分大小写，按需维护）
PATTERN='meituan|sankuai|美团|catpaw|catdesk|magpie|mccodex|学城|大象|麦芽田|archon|方寸|agentdesk'

FAIL=0

echo "==> 扫描敏感词"
if command -v rg >/dev/null 2>&1; then
  HITS=$(rg -ni --hidden \
    --glob '!.git/**' --glob '!target/**' --glob '!Cargo.lock' \
    --glob '!scripts/check-sensitive.sh' --glob '!scripts/check-all.sh' \
    --glob '!*.png' --glob '!*.jpg' --glob '!*.ico' --glob '!*.wasm' \
    "$PATTERN" . || true)
else
  HITS=$(grep -rniE --exclude-dir=.git --exclude-dir=target \
    --exclude=check-sensitive.sh --exclude=check-all.sh --exclude=Cargo.lock \
    "$PATTERN" . || true)
fi

if [[ -n "$HITS" ]]; then
  echo "❌ 发现敏感词残留：" >&2
  echo "$HITS" >&2
  FAIL=1
else
  echo "✅ 未发现敏感词"
fi

echo "==> 检查 Python 残留文件"
PY_FILES=$(find . -path ./.git -prune -o -path ./target -prune -o -name '*.py' -print 2>/dev/null || true)
if [[ -n "$PY_FILES" ]]; then
  echo "❌ 发现未清理的 Python 文件：" >&2
  echo "$PY_FILES" >&2
  FAIL=1
else
  echo "✅ 无 Python 残留"
fi

echo "==> 检查旧品牌协议常量"
LEGACY=$(grep -rnE --exclude-dir=.git --exclude-dir=target --exclude=check-sensitive.sh \
  --exclude=check-all.sh --exclude=Cargo.lock 'ARCHON_|archon_' . || true)
if [[ -n "$LEGACY" ]]; then
  echo "❌ 发现旧协议常量：" >&2
  echo "$LEGACY" >&2
  FAIL=1
else
  echo "✅ 协议常量已统一为 AGENT_ROUND_TABLE_*"
fi

exit "$FAIL"
