#!/bin/sh
# DS-461 数据链核对：真实玩家流量 → 事件同步 → 哈希不一致回放，逐段 PASS/FAIL。
#
#   段 1  玩家流量：scripts/curl-walkthrough.sh 打真服务（含一次篡改 clientHash 的提交）
#   段 2  事件同步：ops 库 game_events（game='daijia'）与游戏侧逐条一致（id/kind/data），
#         sync_cursors 的 events 游标 = 游戏侧最大事件 id
#   段 3  回放闭环：篡改的那晚在 ops 库有 investigation + 完成的 replay_job，结果落盘
#
# 用法：sh scripts/integration/verify-chain.sh
# 环境没起时会先跑 up.sh（首次编译要几分钟）；可覆盖 SIM_OPS_DIR（同 up.sh）。
# 每段输出 PASS/FAIL，全部 PASS 退出码 0，否则退出码 = 失败段数。
set -eu

. "$(dirname -- "$0")/common.sh"

SCRATCH=$REPO_ROOT/.beluga/scratch/verify-chain
mkdir -p "$SCRATCH"

FAILS=0
section() { # 名称 结果(0/1) [说明]
  if [ "$2" = 0 ]; then echo "PASS  $1"; else echo "FAIL  $1${3:+ — $3}"; FAILS=$((FAILS + 1)); fi
}

psql_sim() { docker exec "$SIM_PG_CONTAINER" psql -U ds460 -d daijia -tAc "$1"; }
psql_ops() { docker exec "$OPS_PG_CONTAINER" psql -U ds460 -d ops -tAc "$1"; }

# ── 前置：联调环境在跑 ─────────────────────────────────────────────
if ! nc -z 127.0.0.1 "$SIM_PORT" 2>/dev/null; then
  echo "联调环境没在跑，先拉起（up.sh）……"
  sh "$(dirname -- "$0")/up.sh"
fi

# ── 段 1：真实玩家流量（curl-walkthrough，含一次篡改提交）──────────
echo
echo "== 段 1：玩家流量（curl-walkthrough，含篡改提交） =="
WALK_OUT=$SCRATCH/walk
if BASE="http://127.0.0.1:$SIM_PORT" ORIGIN_HDR="http://127.0.0.1:$SIM_PORT" \
   OUT="$WALK_OUT" bash "$REPO_ROOT/scripts/curl-walkthrough.sh" \
   >"$SCRATCH/walkthrough.log" 2>&1; then
  section "1.1 curl-walkthrough 全部核对通过" 0
else
  rc=$?
  section "1.1 curl-walkthrough 全部核对通过" 1 "退出码 $rc，日志 $SCRATCH/walkthrough.log"
fi
tail -3 "$SCRATCH/walkthrough.log" | sed 's/^/      /'

# 篡改那晚的 nightId（第二晚 start 响应里的 nightId）
NIGHT2=$(node -e 'const o=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));process.stdout.write(String(o.nightId))' \
  "$WALK_OUT/08-night-start-2.body" 2>/dev/null || true)
if [ -n "$NIGHT2" ] && [ "$NIGHT2" != "undefined" ]; then
  section "1.2 拿到篡改提交的 nightId=$NIGHT2" 0
else
  section "1.2 拿到篡改提交的 nightId" 1 "见 $WALK_OUT/08-night-start-2.body"
fi

# ── 等 ops-hub 同步（ticker 60s：events 游标追平游戏侧最大 id）──────
echo
echo "== 等待 ops-hub 同步（每 60s 一轮，最长 200s）…… =="
SIM_MAX_ID=$(psql_sim "SELECT COALESCE(max(id), 0) FROM game_events")
_i=0
while [ "$_i" -lt 200 ]; do
  OPS_CURSOR=$(psql_ops "SELECT cursor FROM sync_cursors WHERE game='daijia' AND stream='events'" | tr -d '[:space:]')
  [ "${OPS_CURSOR:-0}" -ge "$SIM_MAX_ID" ] 2>/dev/null && break
  sleep 5
  _i=$((_i + 5))
done
echo "游戏侧最大事件 id=$SIM_MAX_ID，ops events 游标=${OPS_CURSOR:-无}（等了 ${_i}s）"

# ── 段 2：事件逐条一致 ─────────────────────────────────────────────
echo
echo "== 段 2：game_events 逐条一致 =="
psql_sim "SELECT id || '|' || kind || '|' || data::text FROM game_events ORDER BY id" \
  >"$SCRATCH/events-sim.txt"
psql_ops "SELECT source_id || '|' || kind || '|' || data::text FROM game_events WHERE game='daijia' ORDER BY source_id" \
  >"$SCRATCH/events-ops.txt"
SIM_COUNT=$(wc -l <"$SCRATCH/events-sim.txt" | tr -d ' ')
OPS_COUNT=$(wc -l <"$SCRATCH/events-ops.txt" | tr -d ' ')
if [ "$SIM_COUNT" -gt 0 ] && [ "$SIM_COUNT" = "$OPS_COUNT" ] && diff -q "$SCRATCH/events-sim.txt" "$SCRATCH/events-ops.txt" >/dev/null; then
  section "2.1 ops 库 game_events 与游戏侧逐条一致（$SIM_COUNT 条，id/kind/data）" 0
else
  section "2.1 ops 库 game_events 与游戏侧逐条一致" 1 \
    "游戏侧 $SIM_COUNT 条 vs ops 侧 $OPS_COUNT 条，diff 见 $SCRATCH/events-{sim,ops}.txt"
  diff "$SCRATCH/events-sim.txt" "$SCRATCH/events-ops.txt" | head -10 | sed 's/^/      /'
fi
if [ "${OPS_CURSOR:-0}" = "$SIM_MAX_ID" ]; then
  section "2.2 sync_cursors 的 events 游标 = 游戏侧最大 id（$SIM_MAX_ID）" 0
else
  section "2.2 sync_cursors 的 events 游标 = 游戏侧最大 id" 1 "游标=${OPS_CURSOR:-无}，最大 id=$SIM_MAX_ID"
fi

# ── 等回放闭环（investigation + replay_job 完成）───────────────────
echo
echo "== 等待篡改夜晚（#$NIGHT2）的排查与回放闭环（最长 200s）…… =="
_i=0
while [ "$_i" -lt 200 ]; do
  JOB_STATE=$(psql_ops "SELECT i.job_id || ' ' || COALESCE(j.status, '无任务') \
    FROM investigations i LEFT JOIN replay_jobs j ON j.id = i.job_id \
    WHERE i.game='daijia' AND i.night_id=$NIGHT2" | head -1)
  case "$JOB_STATE" in
    *" done") break ;;
  esac
  sleep 5
  _i=$((_i + 5))
done
echo "investigation/replay 状态：${JOB_STATE:-无}（等了 ${_i}s）"

# ── 段 3：排查 + 回放闭环 ─────────────────────────────────────────
echo
echo "== 段 3：篡改夜晚的排查与回放 =="
INV=$(psql_ops "SELECT id, COALESCE(job_id, 0), conclusion FROM investigations \
  WHERE game='daijia' AND night_id=$NIGHT2" | head -1)
if [ -n "$INV" ] && [ "$(printf '%s' "$INV" | awk -F'|' '{print $2}')" != "0" ]; then
  section "3.1 篡改夜晚有 investigation 且挂了回放任务（$INV）" 0
else
  section "3.1 篡改夜晚有 investigation 且挂了回放任务" 1 "查到：${INV:-无}"
fi

JOB_ROW=$(psql_ops "SELECT status, COALESCE(result_path,''), COALESCE(summary::text,''), COALESCE(error,'') \
  FROM replay_jobs WHERE game='daijia' AND kind='locate' \
    AND (params->'night'->>'id')::bigint = $NIGHT2 ORDER BY id DESC LIMIT 1")
JOB_STATUS=$(printf '%s' "$JOB_ROW" | awk -F'|' '{print $1}')
RESULT_PATH=$(printf '%s' "$JOB_ROW" | awk -F'|' '{print $2}')
SUMMARY=$(printf '%s' "$JOB_ROW" | awk -F'|' '{print $3}')
if [ "$JOB_STATUS" = "done" ]; then
  section "3.2 replay_job 回放完成（status=done）" 0
else
  section "3.2 replay_job 回放完成" 1 "status=${JOB_STATUS:-无任务}，$JOB_ROW"
fi
if [ -n "$RESULT_PATH" ] && [ -f "$RESULT_PATH" ]; then
  section "3.3 回放结果落盘（$RESULT_PATH）" 0
else
  section "3.3 回放结果落盘" 1 "result_path=${RESULT_PATH:-空}"
fi
if [ -n "$SUMMARY" ] && [ "$SUMMARY" != "" ]; then
  section "3.4 回放摘要写回 replay_jobs.summary" 0
  printf '      %s\n' "$SUMMARY" | head -c 300; echo
else
  section "3.4 回放摘要写回 replay_jobs.summary" 1 "summary 为空"
fi
# 回放必须复现服务器结果：summary.matchesServer = true（客户端哈希篡改不影响这一条，
# 回放对的是服务器存档和种子；不等说明链路上有精度/配置/版本断点）
case "$SUMMARY" in
  *'"matchesServer": true'*) section "3.5 回放复现服务器结果（matchesServer=true）" 0 ;;
  *) section "3.5 回放复现服务器结果（matchesServer=true）" 1 "summary：$SUMMARY" ;;
esac

# ── 汇总 ──────────────────────────────────────────────────────────
echo
if [ "$FAILS" = 0 ]; then
  echo "结论：PASS（数据链各段全部一致）"
else
  echo "结论：FAIL（$FAILS 项失败）"
fi
exit "$FAILS"
