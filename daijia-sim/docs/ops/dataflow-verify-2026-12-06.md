# 生产数据链路只读核对留档（2026-12-06）

DS-463 执行：`ssh root@1.12.75.218 'sh -s' < scripts/verify-ops-dataflow.sh`，只读。
当日生产运行 release `e7198ef4db47`（12-03 上线）。结论与断点分析见
`.beluga/reports/2026-12-06-02-34-daijia-sim-sim-ops-2026-12-06.md`（联调报告）；
断点已开任务 DS-469（归档文件名不匹配）、DS-470（指标零值预注册）。

## verify-ops-dataflow.sh 六节原始输出

```console
$ ssh root@1.12.75.218 'sh -s' < scripts/verify-ops-dataflow.sh

== 1. Prometheus 采集目标（应都是 up） ==
"job":"node"	"job":"node"	"lastError":""
"health":"up"	"job":"sim"	"job":"sim"
"lastError":""	"health":"up"	

== 2. 游戏指标当前值（Prometheus 里查） ==
ws_connections                   "value":[1796524140.254,"0"]
nights_running                   "value":[1796524140.347,"0"]
sum(settle_failures_total)       "value":[1796524140.433,"0"]
sum(gm_actions_total)            （无数据）
save_conflicts_total             "value":[1796524140.609,"0"]
sum(night_hash_mismatch_total)   （无数据）

== 3. 备份文本指标 ==
total 4
-rw-r--r-- 1 root root 346 Dec  6 03:10 sim_backup.prom
# HELP sim_backup_last_success_timestamp_seconds 最近一次备份成功的时间
# TYPE sim_backup_last_success_timestamp_seconds gauge
sim_backup_last_success_timestamp_seconds 1796497801
# HELP sim_backup_last_size_bytes 最近一次备份文件的大小（字节）
# TYPE sim_backup_last_size_bytes gauge
sim_backup_last_size_bytes 1481481
Prometheus 里："value":[1796524140.802,"1796497801"]

== 4. 业务事件：游戏侧 vs 中台侧 ==
游戏 game_events  总数|最大id|最新时间：5|5|2026-11-29 16:56:06.596132+00
游戏 按 kind：
night_settled|5
中台 game_events  总数|最大source_id|最新时间：5|5|2026-11-29 16:56:06.596+00
中台 按 kind：
night_settled|5
中台 同步游标：
events|5|2026-12-06 02:28:51.064083+00
moderation.names|1|2026-11-29 16:49:19.083165+00
抽查：游戏最新 3 条 与 中台同 id 的 3 条（kind/player/data 应一致）
5|2|night_settled|{"ch": 1, "day": 41, "net": 1933, "status": "finished", "nightId": 73, "bankrupt": false}
4|2|night_settled|{"ch": 1, "day": 40, "net": 885, "status": "finished", "nightId": 72, "bankrupt": false}
3|2|night_settled|{"ch": 1, "day": 39, "net": 2002, "status": "finished", "nightId": 71, "bankrupt": false}
5|2|night_settled|{"ch": 1, "day": 41, "net": 1933, "status": "finished", "nightId": 73, "bankrupt": false}
4|2|night_settled|{"ch": 1, "day": 40, "net": 885, "status": "finished", "nightId": 72, "bankrupt": false}
3|2|night_settled|{"ch": 1, "day": 39, "net": 2002, "status": "finished", "nightId": 71, "bankrupt": false}

== 5. ops-hub 最近的同步与 GM 调用日志（错误优先） ==
（近 15 分钟无匹配行）

== 6. 当前触发中的告警（Prometheus） ==
（无触发中告警）
```

## 补充只读核查（同日）

- **回放**：ops 库 replay_jobs=0、investigations=0；artifacts 表 daijia 有 4 条登记（全部 11-29/11-30，sim v58、config_hash 1af02c54）。12-03 两次 incoming 上传（`4eb1a9b9…`、`e7198ef4…`，后者即当前运行 release）均校验失败改名 `.failed`，原因"缺少必需文件 sim.js"：上传的是 `daijia.js`/`daijia_bg.wasm`/`city.jsonc`/`games/daijia.jsonc`（deploy/release.sh:61），ops-hub 要求 `sim.js`/`sim_bg.wasm`/`gameplay.jsonc`（sim-ops crates/ops-hub/src/artifacts.rs:17）。
- **GM**：sim 库 gm_actions=0 行；ops 库 audit_log=0 行。games 表 gm_base_url=http://sim-server:8081。
- **告警规则**：Prometheus 加载 6 条（BackupStale、DiskLow、GameDown、HashMismatchHigh、High5xx、SettleFailures），0 触发；alert_events 历史 3 条。
- **ops-hub 日志**：共 93 行，最后一条 12-03 12:44。12-03 12:39–12:42 为 sim-server 重启窗口的同步失败（自愈）；12-03 12:44 为上述归档校验失败。此后静默，游标 updated_at 证明同步仍在推进。
- **备份时间**：1796497801 = 2026-12-06 02:10（+07），核对发生在约 7.3 小时后。
