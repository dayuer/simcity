-- DS-113：challenges 表增加随机种子列，用于按 sim::Rng 复算单次挑战胜负。
ALTER TABLE challenges ADD COLUMN IF NOT EXISTS seed BIGINT;
