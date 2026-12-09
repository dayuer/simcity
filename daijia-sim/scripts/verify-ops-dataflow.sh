#!/bin/sh
# 只读核对：游戏 → 运营中台的数据通路。在生产主机上执行：
#   ssh root@1.12.75.218 'sh -s' < scripts/verify-ops-dataflow.sh
# 不写任何数据，不重启任何容器。
set -u

hr() { printf '\n== %s ==\n' "$1"; }
prom() { docker exec ops-prometheus wget -qO- "http://localhost:9090/api/v1/$1" 2>/dev/null; }
simsql() { docker exec sim-db-1 psql -U sim -d sim -Atc "$1" 2>&1; }
opssql() { docker exec ops-ops-db-1 psql -U ops -d ops -Atc "$1" 2>&1; }

hr "1. Prometheus 采集目标（应都是 up）"
prom 'targets?state=active' | tr '{' '\n' | grep -oE '"job":"[^"]+"|"health":"[^"]+"|"lastError":"[^"]*"' | paste - - - 2>/dev/null

hr "2. 游戏指标当前值（Prometheus 里查）"
for q in ws_connections nights_running 'sum(settle_failures_total)' 'sum(gm_actions_total)' save_conflicts_total 'sum(night_hash_mismatch_total)'; do
  v=$(prom "query?query=$(printf %s "$q" | sed 's/(/%28/g; s/)/%29/g')" | grep -oE '"value":\[[^]]*\]' | head -1)
  printf '%-32s %s\n' "$q" "${v:-（无数据）}"
done

hr "3. 备份文本指标"
ls -l /opt/node-exporter/textfile/ 2>&1
cat /opt/node-exporter/textfile/sim_backup.prom 2>/dev/null || echo "（还没有 sim_backup.prom：要等 backup.sh 成功跑一次）"
v=$(prom 'query?query=sim_backup_last_success_timestamp_seconds' | grep -oE '"value":\[[^]]*\]')
echo "Prometheus 里：${v:-（无数据）}"

hr "4. 业务事件：游戏侧 vs 中台侧"
echo "游戏 game_events  总数|最大id|最新时间：$(simsql "SELECT count(*), coalesce(max(id),0), coalesce(max(at)::text,'-') FROM game_events")"
echo "游戏 按 kind：";   simsql "SELECT kind, count(*) FROM game_events GROUP BY kind ORDER BY kind"
echo "中台 game_events  总数|最大source_id|最新时间：$(opssql "SELECT count(*), coalesce(max(source_id),0), coalesce(max(at)::text,'-') FROM game_events WHERE game='daijia'")"
echo "中台 按 kind：";   opssql "SELECT kind, count(*) FROM game_events WHERE game='daijia' GROUP BY kind ORDER BY kind"
echo "中台 同步游标：";  opssql "SELECT stream, cursor, updated_at FROM sync_cursors WHERE game='daijia' ORDER BY stream"
echo "抽查：游戏最新 3 条 与 中台同 id 的 3 条（kind/player/data 应一致）"
simsql "SELECT id, player_id, kind, data FROM game_events ORDER BY id DESC LIMIT 3"
ids=$(simsql "SELECT string_agg(id::text, ',') FROM (SELECT id FROM game_events ORDER BY id DESC LIMIT 3) t")
[ -n "$ids" ] && opssql "SELECT source_id, player_id, kind, data FROM game_events WHERE game='daijia' AND source_id IN ($ids) ORDER BY source_id DESC"

hr "5. ops-hub 最近的同步与 GM 调用日志（错误优先）"
docker logs --since 15m ops-hub 2>&1 | grep -iE 'error|错误|失败|warn|events|sync|签名|401|403' | tail -20

hr "6. 当前触发中的告警（Prometheus）"
prom 'alerts' | grep -oE '"alertname":"[^"]+"|"state":"[^"]+"' | paste - - 2>/dev/null || true
