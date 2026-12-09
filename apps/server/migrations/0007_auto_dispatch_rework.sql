-- 自动派单改版的一次性存档迁移（rw-spec 2026-11-20 §10，SIM_VERSION 7 → 8）。
-- 1) 买过调度中心（¥6,000）的玩家补退款流水：kind = 'migrate_center'，按流水规则
--    在下一次夜晚结算或 /api/me 时入账；不进累计净赚（见 save.rs 的口径排除）。
-- 2) 存档剥掉已删除的字段：up.auto、up.center、autoOn。新版 serde 会忽略未知字段，
--    剥掉是为了存档干净、也防止旧字段再被写回。
-- 3) 存档与夜晚快照里排着的小周卡（morningQ 的 {"k":"zhou"}）剥掉：新版 sim 的
--    MorningCard 没有这个枚举变体，反序列化会直接失败（/api/me 报错、过期夜卡死）。
--    running 夜的 start_snapshot 尤其要剥：过期结算是用新代码反序列化旧快照。
-- SQL 自身幂等（NOT EXISTS / 条件 WHERE），重复跑不产生第二笔退款。

-- 1) 调度中心退款流水（每名玩家至多一笔）。
INSERT INTO ledger (player_id, amount, kind, night_id)
SELECT s.player_id, 6000, 'migrate_center', NULL
FROM saves s
WHERE s.data->'up'->>'center' = 'true'
  AND NOT EXISTS (
      SELECT 1 FROM ledger l
      WHERE l.player_id = s.player_id AND l.kind = 'migrate_center'
  );

-- 2) 存档剥掉 up.auto / up.center / autoOn。
UPDATE saves
SET data = jsonb_set(
        data - 'autoOn',
        '{up}',
        (data->'up') - 'auto' - 'center'
    ),
    updated_at = now()
WHERE data ? 'autoOn'
   OR data->'up' ?| ARRAY['auto', 'center'];

-- 3a) 存档的晨间卡队列剥掉小周卡。
UPDATE saves
SET data = jsonb_set(
        data,
        '{morningQ}',
        (SELECT COALESCE(jsonb_agg(c), '[]'::jsonb)
         FROM jsonb_array_elements(data->'morningQ') AS c
         WHERE c->>'k' <> 'zhou')
    ),
    updated_at = now()
WHERE jsonb_typeof(data->'morningQ') = 'array'
  AND EXISTS (SELECT 1
              FROM jsonb_array_elements(data->'morningQ') AS c
              WHERE c->>'k' = 'zhou');

-- 3b) 在跑夜晚的快照剥掉小周卡（过期结算会反序列化它）。
UPDATE nights
SET start_snapshot = jsonb_set(
        start_snapshot,
        '{state,morningQ}',
        (SELECT COALESCE(jsonb_agg(c), '[]'::jsonb)
         FROM jsonb_array_elements(start_snapshot->'state'->'morningQ') AS c
         WHERE c->>'k' <> 'zhou')
    )
WHERE status = 'running'
  AND jsonb_typeof(start_snapshot->'state'->'morningQ') = 'array'
  AND EXISTS (SELECT 1
              FROM jsonb_array_elements(start_snapshot->'state'->'morningQ') AS c
              WHERE c->>'k' = 'zhou');

-- 3c) 已结算夜晚的结果同样剥掉（重复提交会把存的结果原样发回新客户端）。
UPDATE nights
SET result = jsonb_set(
        result,
        '{state,morningQ}',
        (SELECT COALESCE(jsonb_agg(c), '[]'::jsonb)
         FROM jsonb_array_elements(result->'state'->'morningQ') AS c
         WHERE c->>'k' <> 'zhou')
    )
WHERE result IS NOT NULL
  AND jsonb_typeof(result->'state'->'morningQ') = 'array'
  AND EXISTS (SELECT 1
              FROM jsonb_array_elements(result->'state'->'morningQ') AS c
              WHERE c->>'k' = 'zhou');
