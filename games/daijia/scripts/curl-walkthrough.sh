#!/usr/bin/env bash
# 用 curl 走一遍完整链路并做一次篡改提交（DS-95）：
#   匿名登录 → /api/me → /api/daijia/cmd hire → /api/daijia/run/start → /api/daijia/run/finish（诚实）
#   → 再开一晚，提交时篡改 clientHash → 核对 hashMatch=false 且 /api/me 的现金等于服务器重算结果。
# 期望值由本地 sim（WASM）算同一晚（种子和开始存档来自服务器的开始响应）。
#
# 用法：先在另一个终端启动服务（ORIGIN 必须等于 BASE），然后：
#   BASE=http://127.0.0.1:8080 bash scripts/curl-walkthrough.sh
# 每一步的完整 HTTP 响应（状态行、头、响应体）保存在 OUT 目录（默认 .beluga/scratch/walk），
# 退出码 0 表示全部核对通过。
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
BASE="${BASE:-http://127.0.0.1:8080}"
# Origin 必须等于服务的 ORIGIN（默认等于 BASE）；经过隧道访问自签证书时用 CURL_EXTRA="-k --resolve ..."。
ORIGIN_HDR="${ORIGIN_HDR:-$BASE}"
CURL_EXTRA="${CURL_EXTRA:-}"
OUT="${OUT:-$ROOT/.beluga/scratch/walk}"
mkdir -p "$OUT"
rm -f "$OUT"/*.http "$OUT"/*.body

# 1. 本地 sim（WASM）：与 determinism.mjs 相同的构建方式，产物放在 target/determinism/wasm。
if [ ! -f server/target/determinism/wasm/daijia.js ]; then
  (cd server && cargo build --release --target wasm32-unknown-unknown -p daijia --lib >/dev/null)
  mkdir -p server/target/determinism/wasm
  wasm-bindgen --target nodejs --out-dir server/target/determinism/wasm \
    server/target/wasm32-unknown-unknown/release/daijia.wasm
fi

FAILS=0
check() { # 名称 结果(0/1)
  if [ "$2" = 0 ]; then echo "PASS  $1"; else echo "FAIL  $1"; FAILS=$((FAILS + 1)); fi
}

COOKIE=""
# req 步骤名 方法 路径 [JSON 体]：保存完整响应，设置 STATUS 和 BODY。
req() {
  local name=$1 method=$2 path=$3 body=${4:-}
  local args=(-s -i ${CURL_EXTRA} -X "$method" "$BASE$path" -H "Origin: $ORIGIN_HDR")
  [ -n "$COOKIE" ] && args+=(-H "Cookie: __Host-sid=$COOKIE")
  [ -n "$body" ] && args+=(-H 'Content-Type: application/json' --data-binary "$body")
  curl "${args[@]}" > "$OUT/$name.http"
  STATUS=$(head -1 "$OUT/$name.http" | awk '{print $2}')
  BODY=$(awk 'f{print} /^\r?$/{f=1}' "$OUT/$name.http")
  printf '%s' "$BODY" > "$OUT/$name.body"
  echo "--- $name: $method $path -> $STATUS"
  cat "$OUT/$name.http"; echo
}
# jget 表达式：从 BODY 取字段（如 .nightId）。
jget() {
  printf '%s' "$BODY" | node -e 'const o=JSON.parse(require("fs").readFileSync(0,"utf8")); const v=eval("o"+process.argv[1]); process.stdout.write(typeof v==="object"?JSON.stringify(v):String(v))' "$1"
}
# expect 文件：用本地 sim 算期望（输入是开始响应 JSON）。
expect_of() {
  printf '%s' "$1" | node scripts/curl-walkthrough-expect.mjs
}
jexp() { printf '%s' "$EXPECT" | node -e 'const o=JSON.parse(require("fs").readFileSync(0,"utf8")); const v=o[process.argv[1]]; process.stdout.write(typeof v==="object"?JSON.stringify(v):String(v))' "$1"; }

# 2. 从服务器城市列表取首发城市并匿名登录（不走司机端票据）。
req 00-cities GET /api/cities
check "00 /api/cities 200" $([ "$STATUS" = 200 ] && echo 0 || echo 1)
CITY=$(jget '[0].code')
[ -n "$CITY" ] && [ "$CITY" != "undefined" ] || { echo "城市列表为空"; exit 1; }

req 01-anon POST /api/auth/anon "{\"city\":\"$CITY\"}"
check "01 匿名登录 201" $([ "$STATUS" = 201 ] && echo 0 || echo 1)
COOKIE=$(grep -i '^set-cookie: __Host-sid=' "$OUT/01-anon.http" | sed 's/.*__Host-sid=\([^;]*\).*/\1/' | tr -d '\r')
[ -n "$COOKIE" ] || { echo "没有拿到会话 Cookie"; exit 1; }

# 3. /api/me
req 02-me GET /api/me
check "02 /api/me 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
VERSION=$(jget .version)
# 开夜时要带服务器当前公布的 simVersion（来自 /api/me）。
SIMV=$(jget .simVersion)

# 4. 雇一名司机（hire）。
req 03-hire-cmd POST /api/daijia/cmd "{\"cmdId\":\"walk-hire-1\",\"baseVersion\":$VERSION,\"cmd\":{\"type\":\"hire\"}}"
check "03 hire 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)

req 04-me-after-hire GET /api/me
VERSION=$(jget .version)

# 5. 开第一晚，诚实提交（clientHash = 本地 sim 的哈希）。
req 05-night-start POST /api/daijia/run/start "{\"simVersion\":$SIMV}"
check "05 night/start 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
[ "${STATUS:0:1}" = 2 ] || { echo "开夜失败，停止（见 05-night-start.http）"; exit 1; }
START1="$BODY"; NIGHT1=$(jget .nightId)
EXPECT=$(expect_of "$START1")
echo "本地 sim 期望（第一晚）：$EXPECT"
H1=$(jexp hash); CASH1=$(jexp cash); CPS1=$(jexp checkpoints)

req 06-night-finish-honest POST /api/daijia/run/finish "{\"nightId\":$NIGHT1,\"inputLog\":[],\"clientHash\":\"$H1\",\"checkpoints\":$CPS1}"
check "06 诚实提交 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
check "06 诚实提交 hashMatch=true" $([ "$(jget .hashMatch)" = true ] && echo 0 || echo 1)

req 07-me-after-honest GET /api/me
check "07 诚实一晚后现金 = 本地 sim 结果（$CASH1）" $([ "$(jget .state.cash)" = "$CASH1" ] && echo 0 || echo 1)

# 6. 再开一晚，篡改 clientHash 再提交。
req 08-night-start-2 POST /api/daijia/run/start "{\"simVersion\":$SIMV}"
check "08 第二晚 start 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
[ "${STATUS:0:1}" = 2 ] || { echo "第二晚开夜失败，停止（见 08-night-start-2.http）"; exit 1; }
START2="$BODY"; NIGHT2=$(jget .nightId)
EXPECT=$(expect_of "$START2")
echo "本地 sim 期望（第二晚）：$EXPECT"
CASH2=$(jexp cash); CPS2=$(jexp checkpoints)

# 篡改提交：检查点序列如实（本地 sim 现算），只把最终 clientHash 换成假值——
# 服务器重算后 hashMatch=false，这晚会进入 ops 侧哈希不一致排查 + 回放链路。
req 09-night-finish-tampered POST /api/daijia/run/finish "{\"nightId\":$NIGHT2,\"inputLog\":[],\"clientHash\":\"0000000000000000\",\"checkpoints\":$CPS2}"
check "09 篡改提交 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
check "09 篡改提交 hashMatch=false" $([ "$(jget .hashMatch)" = false ] && echo 0 || echo 1)

req 10-me-after-tampered GET /api/me
check "10 篡改后 /api/me 现金 = 服务器重算结果（$CASH2）" $([ "$(jget .state.cash)" = "$CASH2" ] && echo 0 || echo 1)
# 结算让存档版本号前进了，白天命令要用最新 baseVersion。
VERSION=$(jget .version)

# 7. 改版玩法的一晚（rw-spec §2/§3/§5）：白天定重点商圈 → 开夜 →
#    提交含「引导热区」（callZone）和「处理客诉」（decide）的操作日志 → 结算。
req 11-focus-cmd POST /api/daijia/cmd "{\"cmdId\":\"walk-focus-1\",\"baseVersion\":$VERSION,\"cmd\":{\"type\":\"setFocus\",\"slots\":[3,7]}}"
check "11 定重点商圈 setFocus 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)

req 12-me-after-focus GET /api/me
check "12 定完重点后 /api/me 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
check "12 重点商圈已生效 focus=[3,7]" $([ "$(jget .state.focus)" = "[3,7]" ] && echo 0 || echo 1)
VERSION=$(jget .version)

# 开夜并用本地 sim 先跑一遍，生成一份真实会生效的操作日志（引导热区 + 处理客诉）。
# 拍板事件是否挂起看种子：没挂起就把这晚按 callZone 日志结掉，再开一晚（最多 4 次）。
NIGHT3=""; START3=""; INPUTS3="[]"
for ATTEMPT in 1 2 3 4; do
  req 13-night-start-3 POST /api/daijia/run/start "{\"simVersion\":$SIMV}"
  check "13 开夜 2xx（第 $ATTEMPT 次尝试）" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
  [ "${STATUS:0:1}" = 2 ] || { echo "改版一晚开夜失败，停止（见 13-night-start-3.http）"; exit 1; }
  START3="$BODY"; NIGHT3=$(jget .nightId)
  INPUTS3=$(printf '%s' "$START3" | node scripts/curl-walkthrough-craft.mjs)
  echo "第 $ATTEMPT 次尝试的操作日志：$INPUTS3"
  if printf '%s' "$INPUTS3" | grep -q '"type":"decide"'; then break; fi
  if [ "$ATTEMPT" -lt 4 ]; then
    # 这晚没挂起拍板：按 callZone 日志先把这晚结掉，腾出「一晚只能一个」的名额
    MERGED=$(printf '%s' "$START3" | node -e '
      const o = JSON.parse(require("fs").readFileSync(0, "utf8"));
      o.inputs = JSON.parse(process.argv[1]);
      process.stdout.write(JSON.stringify(o));
    ' "$INPUTS3")
    EXPECT=$(expect_of "$MERGED")
    req 13r-night-finish-skip-$ATTEMPT POST /api/daijia/run/finish "{\"nightId\":$NIGHT3,\"inputLog\":$INPUTS3,\"clientHash\":\"$(jexp hash)\",\"checkpoints\":$(jexp checkpoints)}"
    check "13r 第 $ATTEMPT 次尝试的夜结算 2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
  fi
done
check "13 操作日志包含 decide（处理客诉）" $(printf '%s' "$INPUTS3" | grep -q '"type":"decide"' && echo 0 || echo 1)
check "13 操作日志包含 callZone（引导热区）" $(printf '%s' "$INPUTS3" | grep -q '"type":"callZone"' && echo 0 || echo 1)
MERGED3=$(printf '%s' "$START3" | node -e '
  const o = JSON.parse(require("fs").readFileSync(0, "utf8"));
  o.inputs = JSON.parse(process.argv[1]);
  process.stdout.write(JSON.stringify(o));
' "$INPUTS3")
EXPECT=$(expect_of "$MERGED3")
echo "本地 sim 期望（改版一晚）：$EXPECT"
H3=$(jexp hash); CASH3=$(jexp cash); CPS3=$(jexp checkpoints)

req 14-night-finish-rework POST /api/daijia/run/finish "{\"nightId\":$NIGHT3,\"inputLog\":$INPUTS3,\"clientHash\":\"$H3\",\"checkpoints\":$CPS3}"
check "14 改版一晚提交（callZone+decide）2xx" $([ "${STATUS:0:1}" = 2 ] && echo 0 || echo 1)
check "14 改版一晚 hashMatch=true" $([ "$(jget .hashMatch)" = true ] && echo 0 || echo 1)
APPLIED3=$(jget .result.applied)
check "14 操作日志有生效条目（applied>0）" $([ "$APPLIED3" -gt 0 ] && echo 0 || echo 1)

req 15-me-after-rework GET /api/me
check "15 改版一晚后现金 = 本地 sim 结果（$CASH3）" $([ "$(jget .state.cash)" = "$CASH3" ] && echo 0 || echo 1)

echo
if [ "$FAILS" = 0 ]; then echo "结论：通过（全部核对一致）"; else echo "结论：未通过（$FAILS 项失败）"; fi
exit "$FAILS"
