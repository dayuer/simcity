//! 规则移植比对：原型 index.html 导出的 fixtures/proto-rules.json vs crates/sim/src/rules。
//! 验收标准（DS-37）：
//! - 城市地图：v52 起改成 5×5 大街区（不再和原型逐格比对），只比名字表，布局由 city.rs 单测和 reachability 守住；
//! - 每张表条目数和原型一致（完整比对，条目数自然包含在内）。
//!
//! O2O 第 2 步起日历不再照原型：季节、天气、节日的三组对照（SEASONS / WEATHER / HOLIDAYS）
//! 已删——原型是阶段 0 的产物，代驾改读 city.jsonc 的真实日历，由 tests/calendar.rs 守住。
//!
//! 改了原型数值后，先 `node tools/prototype/export-proto-rules.mjs` 重新导出，再让这里的测试指出差异。

use daijia::config::cfg;
use serde_json::{json, Map, Value};

use daijia::rules::{buffs, cards, chapters, constants, decisions, demand, equipment, events, ops};
use ::city;

fn fixture() -> Value {
    let text = include_str!("fixtures/proto-rules.json");
    serde_json::from_str(text).expect("fixture 是合法 JSON")
}

/// 数字统一成 f64 再比（fixture 里的整数解析成 u64，Rust 侧可能是 f64）。
fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect())
        }
        other => other.clone(),
    }
}

/// 收集第一处（最多 30 处）差异，给出可读路径。
fn collect_diffs(path: &str, proto: &Value, sim: &Value, out: &mut Vec<String>) {
    match (proto, sim) {
        (Value::Object(p), Value::Object(s)) => {
            for (k, pv) in p {
                match s.get(k) {
                    Some(sv) => collect_diffs(&format!("{path}.{k}"), pv, sv, out),
                    None => out.push(format!("{path}.{k}：原型有，sim 没有")),
                }
            }
            for k in s.keys() {
                if !p.contains_key(k) {
                    out.push(format!("{path}.{k}：sim 有，原型没有"));
                }
            }
        }
        (Value::Array(p), Value::Array(s)) => {
            if p.len() != s.len() {
                out.push(format!("{path}：条目数 {} ≠ {}", p.len(), s.len()));
            }
            for (i, (pv, sv)) in p.iter().zip(s.iter()).enumerate() {
                collect_diffs(&format!("{path}[{i}]"), pv, sv, out);
            }
        }
        _ if proto == sim => {}
        _ => out.push(format!("{path}：原型={proto} sim={sim}")),
    }
}

fn assert_same(what: &str, proto: &Value, sim: &Value) {
    let mut out = Vec::new();
    collect_diffs(what, &norm(proto), &norm(sim), &mut out);
    assert!(
        out.is_empty(),
        "{what} 与原型不一致（{} 处）：\n{}",
        out.len(),
        out.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}



fn obj_from_defs<K: ToString, T, F>(defs: &[(K, T)], view: F) -> Value
where
    F: Fn(&T) -> Value,
{
    let mut m = Map::new();
    for (k, d) in defs {
        m.insert(k.to_string(), view(d));
    }
    Value::Object(m)
}

fn slice_json<T: serde::Serialize>(v: &[T]) -> Value {
    json!(v)
}

#[test]
fn city_names_match_prototype_and_layout_is_self_consistent() {
    // 城市布局已按「5×5 大街区」重做（SIM_VERSION 52），不再和原型的 30×40 城逐格比对；
    // 布局的形状、可达性由 rules/city.rs 的单测和 tests/reachability.rs 守住。
    // 这里只保留和布局无关的表：出城口名字、各类场所的名字候选池。
    let f = fixture();
    let c = city::city();
    assert_same("EXIT_NAMES", &f["EXIT_NAMES"], &json!(city::EXIT_NAMES));
    // 场所名字池允许追加：原型的候选名保持在前面、顺序不变，sim 可以在后面加名字（为减少“N 期”后缀）
    for (k, pv) in f["NAMES"].as_object().expect("NAMES 是对象") {
        let proto: Vec<&str> = pv.as_array().expect("候选名是数组").iter().map(|x| x.as_str().expect("名字是字符串")).collect();
        let sim: &[&str] = city::NAMES.iter().find(|(z, _)| *z == k.as_str()).map(|(_, v)| *v).unwrap_or(&[]);
        assert!(sim.len() >= proto.len() && sim[..proto.len()] == proto[..], "NAMES.{k}：原型候选名应保持在前面、顺序不变（sim {} 个，原型 {} 个）", sim.len(), proto.len());
    }

    // 路面格与地形自洽（桥也算路）
    assert_eq!(c.grid.len(), (city::MAP_W * city::MAP_H) as usize);
    let expect_roads: Vec<u32> = (0..c.grid.len() as u32)
        .filter(|&i| c.grid[i as usize] == 1 || c.grid[i as usize] == 3)
        .collect();
    assert_eq!(c.road_tiles, expect_roads);
}

#[test]
fn constants_and_simple_tables_match_prototype() {
    let f = fixture();
    let consts = json!({
        "TS": constants::TILE,
        "NIGHT_START": cfg().night.night_start,
        "NIGHT_END": cfg().night.night_end,
        "SPAWN_END": cfg().night.spawn_end,
        "PATIENCE": cfg().night.patience,
        // RESCUE_CASH / RESCUE_CD 随救济一起删除（历史线任务 4，D5）
        "HIRE_COST": cfg().economy.hire_cost,
        "MAX_DRIVERS": cfg().economy.max_drivers,
        "ADS_COST": cfg().economy.ads_cost,
        "KM_PER_TILE": city::config::cfg().map.km_per_tile,
        "VIP_STARS": cfg().night.vip_stars,
        "AUTO_RANGE": cfg().night.auto_range,
        "MANAGER_REST": cfg().night.manager_rest,
        "FREE_DAYS": cfg().economy.free_days,
        "INFO_FEE": cfg().economy.info_fee,
        "COUPON_NIGHT": cfg().economy.coupon_night,
        "BUFF_MAX": cfg().economy.buff_max,
        "RIVAL": constants::RIVAL,
    });
    // DS-171 已知分歧：保险从按司机每人每晚 ¥10 改为按完成单数每单 ¥2（INS_PER_ORDER）。
    // DS-197 已知分歧：COUPON_NIGHT 从 ¥90 降至 ¥80。
    // DS-201 已知分歧（W1）：夜班改为 18:00–06:00（NIGHT_END=1800, SPAWN_END=1770）。
    let mut proto_consts = f["consts"].clone();
    let consts_obj = proto_consts.as_object_mut().expect("consts 是对象");
    consts_obj.remove("INS_PER_DRIVER");
    // 历史线删除的常量（任务 4 救济、任务 6 对手按章推进）：原型侧一并剔除再比
    consts_obj.remove("RESCUE_CASH");
    consts_obj.remove("RESCUE_CD");
    consts_obj.remove("RIVAL_CH");
    // 城市尺寸已不是原型的 30×40（5×5 大街区，SIM_VERSION 52）
    consts_obj.remove("MW");
    consts_obj.remove("MH");
    consts_obj.remove("COUPON_NIGHT");
    consts_obj.remove("NIGHT_END");
    consts_obj.remove("SPAWN_END");
    let mut sim_consts = consts.clone();
    let sim_obj = sim_consts.as_object_mut().expect("consts 是对象");
    sim_obj.remove("COUPON_NIGHT");
    sim_obj.remove("NIGHT_END");
    sim_obj.remove("SPAWN_END");
    // 历史线任务 18：按单保费挪进 insurance 组（原 economy.ins_per_order = 2，初值改 3）
    assert_eq!(cfg().insurance.per_order, 3);
    assert_eq!(cfg().economy.coupon_night, 80);
    assert_eq!(cfg().night.night_end, 30 * 60);
    assert_eq!(cfg().night.spawn_end, 29 * 60 + 30);
    assert_same("consts(-INS_PER_DRIVER,-COUPON_NIGHT,-NIGHT_END,-SPAWN_END,-RESCUE_CASH,-RESCUE_CD,-RIVAL_CH)", &proto_consts, &sim_consts);
    assert_same("DOW", &f["DOW"], &json!(constants::DOW));
    // DS-202 已知分歧（W1）：DOW_MULT 重定为 [0.82, 0.85, 0.92, 1.0, 1.38, 1.52, 0.90]
    assert_eq!(cfg().economy.dow_mult, [0.82, 0.85, 0.92, 1.0, 1.38, 1.52, 0.90]);
    assert_same("TAKE_MORALE", &f["TAKE_MORALE"], &json!(cfg().economy.take_morale));
    assert_same("DRIVER_NAMES", &f["DRIVER_NAMES"], &json!(constants::DRIVER_NAMES));
    assert_same("PRICES", &f["PRICES"], &slice_json(&daijia::config::cfg().fare.prices[..]));
    assert_same("TAKES", &f["TAKES"], &slice_json(&daijia::config::cfg().fare.takes[..]));
    assert_same("ZNAME", &f["ZNAME"], &obj_from_defs(&city::ZNAME, |v| json!(v)));
}

#[test]
fn business_tables_match_prototype() {
    let f = fixture();

    // 季节、天气、节日不再和原型对照（O2O 第 2 步）：原型是阶段 0 的产物，日历已经换成
    // city.jsonc 里 2010–2026 的真实日历，代驾只配对城市事实的反应（calendar.holiday_react
    // 等），正确性由 tests/calendar.rs（真实日期上的用例）和 city 的 calendar_vs_tyme 守住。

    // 突发事件
    assert_same("NIGHT_EVENTS", &f["NIGHT_EVENTS"], &slice_json(&events::NIGHT_EVENTS));

    // 运营手段、装备、卡片、拍板。
    // DECISIONS：原型有 7 个三字段事件（含已移除的 vomit）；改版后 sim 为 16 个（v58 移除 vomit）。
    let proto_decs: Vec<Value> = f["DECISIONS"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["k"] != "vomit")
        .cloned()
        .collect();
    let sim_decs_old: Vec<Value> = decisions::DECISIONS[..6]
        .iter()
        .map(|d| json!({ "k": d.k, "needD": d.need_d, "prefer": d.prefer, "needFree": d.need_free }))
        .collect();
    assert_same("DECISIONS[..6](旧字段,-vomit)", &json!(proto_decs), &json!(sim_decs_old));
    // 自动派单改版（2026-11-20 §1）删 center；DS-170 删 ebike（改为司机个人购买）；
    // W3 加 dashcam（原型没有）——比对时把 center/ebike 从原型侧剔掉、dashcam 从 sim 侧剔掉。
    let mut proto_ups = f["UPS"].clone();
    let ups_obj = proto_ups.as_object_mut().expect("UPS 是对象");
    ups_obj.remove("center");
    ups_obj.remove("ebike");
    // main：保险改由司机出后司管从 ¥3,000 提到 ¥6,000，原型侧按新价比对
    if let Some(m) = ups_obj.get_mut("manager").and_then(|v| v.as_object_mut()) {
        m.insert("cost".into(), json!(6000));
    }
    // W3：sim 侧多一件行车记录仪（原型没有），比对时从 sim 侧剔掉
    let sim_ups_old: Vec<(&str, Value)> = equipment::UPS
        .iter()
        .filter(|(k, _)| *k != "dashcam")
        .map(|(k, d)| {
            let mut v = json!(d);
            v["cost"] = json!(equipment::up_cost(k));
            (*k, v)
        })
        .collect();
    assert_same("UPS(-center-ebike-dashcam)", &proto_ups, &obj_from_defs(&sim_ups_old, |d| d.clone()));
    // 「接入万象出行入口」卡随服务商合同删掉（历史线任务 11 / D7）：原型侧只留 sim 卡池里还存在的 op
    let sim_card_ops: Vec<&str> = cards::CARDS.iter().filter_map(|c| c.op).collect();
    let proto_cards: Vec<Value> = f["CARDS"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["op"].as_str().map(|o| sim_card_ops.contains(&o)).unwrap_or(true))
        .cloned()
        .collect();
    assert_same("CARDS", &json!(proto_cards), &slice_json(&cards::CARDS));

    // BUFF 与里程碑
    assert_same("BUFFS", &f["BUFFS"], &obj_from_defs(&buffs::BUFFS, |d| json!(d)));
    // DS-205 已知分歧（W1）：首档里程碑由 5000 调至 3500
    assert_eq!(cfg().chapters.milestones, vec![3500, 18000, 48000, 100000]);

    // W7 已知分歧：原有七章改为五阶段成长（个体户→小车队→区级公司→连锁品牌→江城巨头），
    // 每级目标改为份额+服务指标、每升一级解锁新经营手段，与原型 3 章不再逐字比对；
    // 复盘指标前 5 项仍与原型一致。历史线任务 1 之后章定义在配置 chapters.list 里。
    assert_eq!(cfg().chapters.list.len(), 5);
    assert_same("METRIC[..5]", &f["METRIC"], &obj_from_defs(&chapters::METRIC[..5], |d| json!(d)));

    // 需求曲线参数
    let zd = obj_from_defs(demand::zd(), |d| json!({"w": d.w, "c": d.c, "s": d.s}));
    assert_same("ZD", &f["ZD"], &zd);
}

#[test]
fn demand_aggregates_match_prototype() {
    let f = fixture();
    let close = |what: &str, proto: f64, sim: f64| {
        let rel = (sim - proto).abs() / proto.abs().max(1e-12);
        assert!(rel <= 1e-9, "{what}：原型={proto} sim={sim}（相对差 {rel}）");
    };
    // DS-201 已知分歧（W1）：SPAWN_END 从 27:30 延后到 29:30，全夜积分 GZ 略微增大
    assert!(demand::gz() > f["GZ"].as_f64().unwrap());
    close("GMAX", f["GMAX"].as_f64().unwrap(), demand::gmax());
    // OWL_SHARE 分母 GZ 随 SPAWN_END 延后略微增大，仍保持在合理区间
    assert!((demand::owl_share() - f["OWL_SHARE"].as_f64().unwrap()).abs() < 0.02);
}

#[test]
fn table_entry_counts_summary() {
    // 给「每张表条目数一致」一个一眼能看的总账（完整比对在上面三个测试里）。
    let f = fixture();
    // 「接入万象出行入口」随服务商合同删掉（历史线任务 11 / D7）：原型侧只数 sim 表里还存在的 key
    let sim_op_keys: Vec<&str> = ops::OPS.iter().map(|(k, _)| *k).collect();
    let sim_card_ops: Vec<&str> = cards::CARDS.iter().filter_map(|c| c.op).collect();
    let proto_ops_n = f["OPS"].as_object().unwrap().iter().filter(|(k, _)| sim_op_keys.contains(&k.as_str())).count();
    let proto_cards_n = f["CARDS"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["op"].as_str().map(|o| sim_card_ops.contains(&o)).unwrap_or(true))
        .count();
    let counts: Vec<(&str, usize, usize)> = vec![
        ("NIGHT_EVENTS", f["NIGHT_EVENTS"].as_array().unwrap().len(), events::NIGHT_EVENTS.len()),
        ("OPS", proto_ops_n, ops::OPS.len()),
        // center 随自动派单改版删除、ebike 随 DS-170 改为司机个人购买（原型侧剔掉再数）；
        // dashcam 是 W3 新装备（原型侧没有，sim 侧多 1 件）。
        ("UPS(-center-ebike)", f["UPS"].as_object().unwrap().len() - 1, equipment::UPS.len()),
        ("CARDS", proto_cards_n, cards::CARDS.len()),
        // 改版后 sim 的拍板池为 16 个（原型 7 个移除 vomit + 改版 6 个 + W3 难缠客人 4 个）。
        ("DECISIONS(-vomit)", f["DECISIONS"].as_array().unwrap().len() + 9, decisions::DECISIONS.len()),
        ("BUFFS", f["BUFFS"].as_object().unwrap().len(), buffs::BUFFS.len()),
        ("MILESTONES", f["MILESTONES"].as_array().unwrap().len(), cfg().chapters.milestones.len()),
        ("窗口(5章)", 5, cfg().chapters.list.len()),
        ("DRIVER_NAMES", f["DRIVER_NAMES"].as_array().unwrap().len(), constants::DRIVER_NAMES.len()),
    ];
    let bad: Vec<String> = counts
        .iter()
        .filter(|(_, p, s)| p != s)
        .map(|(name, p, s)| format!("{name}：原型 {p} 条，sim {s} 条"))
        .collect();
    assert!(bad.is_empty(), "条目数不一致：\n{}", bad.join("\n"));
}
