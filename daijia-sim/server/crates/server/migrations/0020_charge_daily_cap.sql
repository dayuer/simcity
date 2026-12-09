-- 夜晚储备的每日自动补充上限：记下计数属于哪一天（北京时间，自 1970-01-01 起的天数）和当天已自动补了几晚。
ALTER TABLE saves
    ADD COLUMN charges_day      INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN charges_refilled INTEGER NOT NULL DEFAULT 0;
