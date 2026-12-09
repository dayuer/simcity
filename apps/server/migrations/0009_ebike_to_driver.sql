-- DS-170：电动车从公司装备（up.ebike）迁移为司机个人装备（drivers[*].ebike），SIM_VERSION 12 → 13。
-- 1) 买过公司电动车的旧存档（up.ebike = true），把当时在册每位司机的 ebike 设为 true。
-- 2) 剥掉 up.ebike 字段，避免旧字段被再次写回；SQL 自身幂等，可重复执行。

-- 1a) 存档：up.ebike = true 的公司，给在册司机全部配上电动车
UPDATE saves
SET data = jsonb_set(
        data,
        '{drivers}',
        (SELECT COALESCE(jsonb_agg(d || '{"ebike": true}'::jsonb), '[]'::jsonb)
         FROM jsonb_array_elements(data->'drivers') AS d)
    ),
    updated_at = now()
WHERE data->'up'->>'ebike' = 'true'
  AND jsonb_typeof(data->'drivers') = 'array';

-- 1b) 存档：剥掉 up.ebike
UPDATE saves
SET data = jsonb_set(data, '{up}', (data->'up') - 'ebike'),
    updated_at = now()
WHERE data->'up' ? 'ebike';

-- 2a) 在跑夜晚快照：up.ebike = true 的公司，给在册司机配上电动车
UPDATE nights
SET start_snapshot = jsonb_set(
        start_snapshot,
        '{state,drivers}',
        (SELECT COALESCE(jsonb_agg(d || '{"ebike": true}'::jsonb), '[]'::jsonb)
         FROM jsonb_array_elements(start_snapshot->'state'->'drivers') AS d)
    )
WHERE status = 'running'
  AND start_snapshot->'state'->'up'->>'ebike' = 'true'
  AND jsonb_typeof(start_snapshot->'state'->'drivers') = 'array';

-- 2b) 在跑夜晚快照：剥掉 up.ebike
UPDATE nights
SET start_snapshot = jsonb_set(
        start_snapshot,
        '{state,up}',
        (start_snapshot->'state'->'up') - 'ebike'
    )
WHERE status = 'running'
  AND start_snapshot->'state'->'up' ? 'ebike';

-- 3a) 已结算夜晚结果：up.ebike = true 的公司，给在册司机配上电动车
UPDATE nights
SET result = jsonb_set(
        result,
        '{state,drivers}',
        (SELECT COALESCE(jsonb_agg(d || '{"ebike": true}'::jsonb), '[]'::jsonb)
         FROM jsonb_array_elements(result->'state'->'drivers') AS d)
    )
WHERE result IS NOT NULL
  AND result->'state'->'up'->>'ebike' = 'true'
  AND jsonb_typeof(result->'state'->'drivers') = 'array';

-- 3b) 已结算夜晚结果：剥掉 up.ebike
UPDATE nights
SET result = jsonb_set(
        result,
        '{state,up}',
        (result->'state'->'up') - 'ebike'
    )
WHERE result IS NOT NULL
  AND result->'state'->'up' ? 'ebike';
