//! 江城：格子、街区、地块（lot）、总部、商圈场所、目的地和城外住区。
//! 与原型一致，城市由固定种子 20261118 生成（`mr`），同一版本永远是同一座城。

pub mod calendar;
pub mod config;
pub mod km;
pub mod path;
pub mod roads;
pub mod weather;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, OnceLock, RwLock};

use serde::{Deserialize, Serialize};
use simcore::rng::Rng;

/// 城市地图宽（地块数）。
pub const MAP_W: u32 = 57;
/// 城市地图高（地块数）。
pub const MAP_H: u32 = 47;
/// 总部地块的通用名。各剧本在给客户端的城市数据里换成自己公司的名字。
pub const HQ_NAME: &str = "总部";

/// 城市生成的随机种子（原型 `mulberry32(20261118)`）。
pub const MAP_SEED: u32 = 20_261_118;

/// 横向道路所在的行（23、24 是江北岸的双向四车道大道）。
pub const ROAD_R: [u32; 8] = [2, 9, 16, 23, 24, 30, 37, 44];
/// 纵向道路所在的列（23 是中山大桥路，单格道路；纵路 x 与 56-x 成对，关于中心列 28 对称；中心大列是 24..=32）。
pub const ROAD_C: [u32; 6] = [5, 14, 23, 33, 42, 51];
/// 河道所在的行（两行）。只有桥所在的列是路，其余是水。
pub const RIVER: [u32; 2] = [28, 29];

/// 八个街区带的行范围：公园、五排大街区、河岸（高 3）、公园；河岸和河道在第 3、4 排之间。
pub const RB: [(u32, u32); 8] = [(0, 1), (3, 8), (10, 15), (17, 22), (25, 27), (31, 36), (38, 43), (45, 46)];
/// 七个街区带的列范围：两侧各一条 5 格宽的住宅窄带 + 中间五个大列（中心大列 24..=32 是 9 格宽，其余四个是 8 格宽）。
pub const CB: [(u32, u32); 7] = [(0, 4), (6, 13), (15, 22), (24, 32), (34, 41), (43, 50), (52, 56)];

/// 大街区的行（`RB` 下标）：第 1–5 排。
pub const BIG_BANDS: [usize; 5] = [1, 2, 3, 5, 6];
/// 大街区的列（`CB` 下标）：第 1–5 列。
pub const BIG_COLS: [usize; 5] = [1, 2, 3, 4, 5];
/// 大街区数（5 排 × 5 列）。
pub const BIG_CELLS: usize = 25;
/// 出城口轮转的步长：开工口、住区出口都按 `exits[(i * EXIT_STRIDE) % len]` 取，
/// 步长要和出城口个数（28）互质，轮转才能走遍所有口。
pub const EXIT_STRIDE: usize = 5;

/// 区块类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zone {
    Park,
    Res,
    Cbd,
    Hq,
    Food,
    Night,
    River,
    Snack,
    Hotel,
}

impl Zone {
    pub const fn as_str(self) -> &'static str {
        match self {
            Zone::Park => "park",
            Zone::Res => "res",
            Zone::Cbd => "cbd",
            Zone::Hq => "hq",
            Zone::Food => "food",
            Zone::Night => "night",
            Zone::River => "river",
            Zone::Snack => "snack",
            Zone::Hotel => "hotel",
        }
    }

    pub fn from_key(k: &str) -> Option<Zone> {
        Some(match k {
            "park" => Zone::Park,
            "res" => Zone::Res,
            "cbd" => Zone::Cbd,
            "hq" => Zone::Hq,
            "food" => Zone::Food,
            "night" => Zone::Night,
            "river" => Zone::River,
            "snack" => Zone::Snack,
            "hotel" => Zone::Hotel,
            _ => return None,
        })
    }
}

impl std::fmt::Display for Zone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 街区带划分：`ZONES[行带][列带]`。5×5 大街区的类型（每格一种，每格至少一个出单场所）：
///
/// | 排\\列 | 1 | 2 | 3 | 4 | 5 |
/// |---|---|---|---|---|---|
/// | 1 | hotel | cbd | cbd | cbd | hotel |
/// | 2 | food | food | night | food | snack |
/// | 3 | snack | night | **night（中心）** | night | snack |
/// | 4 | food | snack | food | snack | food |
/// | 5 | hotel | food | snack | food | hotel |
pub const ZONES: [[Zone; 7]; 8] = {
    use Zone::{Cbd as C, Food as F, Hotel as H, Night as N, Park as P, Res as R, River as V, Snack as S};
    [
        [P, P, P, P, P, P, P],
        [R, H, C, C, C, H, R],
        [R, F, F, N, F, S, R],
        [R, S, N, N, N, S, R],
        [V, V, V, V, V, V, V],
        [R, F, S, F, S, F, R],
        [R, H, F, S, F, H, R],
        [P, P, P, P, P, P, P],
    ]
};

/// 区块的显示名。
pub const ZNAME: [(&str, &str); 7] = [
    ("food", "餐饮街"),
    ("night", "酒吧街"),
    ("snack", "夜宵街"),
    ("cbd", "商务区"),
    ("hotel", "酒店区"),
    ("res", "住宅区"),
    ("hq", "公司"),
];

/// 有出行需求的区块（按原型 VENUE_Z 的顺序，求和时顺序不能变）。
pub const VENUE_Z: [Zone; 5] = [Zone::Food, Zone::Night, Zone::Snack, Zone::Cbd, Zone::Hotel];

/// 各区块的场所名候选池。
pub const NAMES: [(&str, &[&str]); 6] = [
    (
        "food",
        &["老街火锅", "川味小馆", "湘江菜馆", "粤式茶楼", "东北饺子馆", "老街烤鱼", "江南私房菜", "牛肉面馆", "羊蝎子", "潮汕砂锅粥", "重庆小面", "兰州拉面", "云南米线", "贵州酸汤", "上海小笼", "西北羊肉", "北京烤鸭", "台式卤味", "日式拉面", "韩式烤肉", "泰式小厨", "越南河粉", "麻辣香锅", "黄焖鸡米饭", "煲仔饭", "砂锅米线", "石锅拌饭", "客家擂茶", "桂林米粉", "胡辣汤", "螺蛳粉店", "烧腊饭堂", "鲜虾云吞", "豆花小铺", "葱油饼铺", "早茶点心"],
    ),
    ("night", &["星光KTV", "蓝调酒吧", "午夜Livehouse", "麦霸KTV", "月亮湾清吧", "霓虹酒馆", "黑胶小馆", "回声KTV", "夜色酒廊", "摇滚Livehouse", "深蓝酒吧", "星海KTV", "微醺清吧", "午夜剧场", "派对KTV", "爵士酒馆", "灯影酒吧", "不眠小酒馆"]),
    ("snack", &["阿强烧烤", "河边大排档", "小龙虾馆", "深夜串串", "老李烤串", "烤生蚝", "砂锅宵夜", "铁板鱿鱼", "炭火羊肉串", "夜市炒饭", "蒜蓉扇贝", "麻辣龙虾", "烤羊排", "老张烧烤", "深夜麻辣烫", "夜宵煲仔", "炸串小摊", "鸡翅烤架", "烤玉米摊", "鱼蛋粉铺", "宵夜炒粉", "夜市烤鱼", "烤茄子", "烤韭菜", "刷肉串摊", "卤味宵夜"]),
    ("cbd", &["金融中心", "环球大厦", "科创园", "云顶写字楼", "港汇中心", "恒通大厦", "东方广场", "汇金中心", "新城写字楼", "星河国际", "国贸大厦", "天汇大厦", "锦程商务楼", "盛世写字楼"]),
    ("hotel", &["滨河大酒店", "星辰酒店", "悦居酒店", "南站宾馆", "云栖酒店", "江畔宾馆", "凤栖酒店", "望江酒店", "东湖宾馆", "晨光酒店", "芳草地宾馆", "花园酒店", "海悦酒店", "中心宾馆", "云端酒店", "鸿运旅馆"]),
    (
        "res",
        &["阳光花园", "翠湖小区", "锦绣家园", "梧桐苑", "书香门第", "滨江公寓", "枫林小区", "幸福里", "桂花园", "学府小区", "春风里", "青年公寓", "和平新村", "望江苑", "金桥小区", "银杏小区", "长乐小区", "明珠花园", "碧水湾", "紫荆苑", "湖畔新城", "东方小区", "绿洲家园", "龙湖苑", "园丁小区", "福安里", "嘉和苑", "丽景小区"],
    ),
];

/// 一座建筑地块（一个场所/小区）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lot {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    pub z: Zone,
    /// 出入口（靠着的路格）的下标。
    pub ent: u32,
    pub ex: u32,
    pub ey: u32,
    /// 出入口在地块上方（北面）还是下方。
    pub up: bool,
    pub name: String,
}

/// 一个街区带的矩形。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    pub z: Zone,
}

/// 城外住区：居民的家，从某条边路出城。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub name: String,
    pub ent: u32,
}

/// 一座桥（夜间施工可能封闭）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bridge {
    pub n: &'static str,
    pub cols: &'static [u32],
}

/// 桥的数据（随 city_json 给客户端）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BridgeInfo {
    pub n: &'static str,
    pub cols: Vec<u32>,
}

/// 三座过河桥（桥所在的列必须是 `ROAD_C` 里的列）。
pub const BRIDGES: [Bridge; 3] = [
    Bridge { n: "西桥", cols: &[14] },
    Bridge { n: "中山大桥", cols: &[23] },
    Bridge { n: "东桥", cols: &[42] },
];

/// 出城口的显示名（长途单的目的地）。
pub const EXIT_NAMES: [&str; 6] = ["机场", "高铁站", "邻市·临江", "邻市·东川", "郊外别墅区", "开发区"];

/// 整座城市（静态数据，与夜晚状态无关；由 `seed` 决定模块化拼装结果）。
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct City {
    /// 生成这座城市的种子（默认标准城为 `MAP_SEED`）。
    pub seed: u32,
    /// 地图宽、高（格）。客户端布局从这里读，不再抄常量。
    pub w: u32,
    pub h: u32,
    /// 横路所在的行、竖路所在的列、河道行、桥（与本文件的常量一致，随 city_json 给客户端）。
    pub road_r: Vec<u32>,
    pub road_c: Vec<u32>,
    pub river: Vec<u32>,
    pub bridges: Vec<BridgeInfo>,
    /// 0 空地、1 道路、2 水、3 桥。
    pub grid: Vec<u8>,
    pub blocks: Vec<Block>,
    pub lots: Vec<Lot>,
    /// 总部在 `lots` 里的下标。
    pub hq: usize,
    /// 每个地块所在的大街区格（排 × 5 + 列，0..25）；不在大街区里的地块（两侧窄带）是 -1。
    pub lot_cell: Vec<i8>,
    /// 商圈场所的下标（zone 属于 VENUE_Z）。
    pub venues: Vec<usize>,
    /// 可作为目的地的地块下标（住宅、酒店）。
    pub dest: Vec<usize>,
    /// 出城口格子下标。
    pub exits: Vec<u32>,
    /// 城外住区。
    pub areas: Vec<Area>,
    /// 全部路面格（桥也算路）。
    pub road_tiles: Vec<u32>,
}

impl City {
    /// 无封闭时的「这个格子是不是路」。
    pub fn is_road(&self, i: u32) -> bool {
        let g = self.grid[i as usize];
        g == 1 || g == 3
    }
}

/// 拿到默认标准城市（进程内只生成一次，供兼容旧接口与默认测试）。
pub fn city() -> &'static City {
    static CITY: OnceLock<Arc<City>> = OnceLock::new();
    CITY.get_or_init(|| Arc::new(build_city_with_seed(MAP_SEED)))
}

/// 按地图种子拿到或模块化组装一座城市（带进程内缓存，多线程并发安全）。
/// `seed == 0` 或 `seed == MAP_SEED` 返回默认标准城；其余种子按 5×5 模块化规范组装新图。
pub fn city_for_seed(seed: u32) -> Arc<City> {
    let norm = if seed == 0 { MAP_SEED } else { seed };
    if norm == MAP_SEED {
        static DEFAULT: OnceLock<Arc<City>> = OnceLock::new();
        return Arc::clone(DEFAULT.get_or_init(|| Arc::new(build_city_with_seed(MAP_SEED))));
    }
    static CACHE: OnceLock<RwLock<BTreeMap<u32, Arc<City>>>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| RwLock::new(BTreeMap::new()));
    if let Ok(guard) = lock.read() {
        if let Some(hit) = guard.get(&norm) {
            return Arc::clone(hit);
        }
    }
    let built = Arc::new(build_city_with_seed(norm));
    if let Ok(mut guard) = lock.write() {
        if guard.len() >= 256 {
            guard.clear();
        }
        return Arc::clone(guard.entry(norm).or_insert_with(|| Arc::clone(&built)));
    }
    built
}

/// 非默认种子扩展候选池（仅在模块化组装城某类地块超出标准池时补足，绝不修改标准池 `NAMES` 与顺序）。
const EXTRA_NAMES: [(&str, &[&str]); 6] = [
    ("food", &["蜀香冒菜", "江南小馆", "老坛酸菜鱼", "巴渝烤鱼", "潮味牛肉锅", "淮扬小厨", "鲁菜馆", "顺德私房菜", "川渝串串", "海鲜大酒楼", "京味涮肉", "本帮菜馆"]),
    ("night", &["月光Live", "暗夜爵士", "星夜酒吧", "幻影KTV", "蓝鲸酒馆", "极光清吧", "节奏派对", "夜航酒廊"]),
    ("snack", &["老陈铁板", "深夜炸鸡", "桥头卤煮", "巷口馄饨", "炭火烤鱼", "小街锅贴", "江畔串吧", "老王砂锅", "夜市生煎", "香辣蟹煲"]),
    ("cbd", &["未来大厦", "时代广场", "融创中心", "创新大厦", "领航国际", "数字港"]),
    ("hotel", &["江景大酒店", "锦江宾馆", "天际酒店", "悦澜宾馆", "迎宾馆", "金陵酒店"]),
    ("res", &["雅苑小区", "金辉花园", "碧桂小区", "江畔新村"]),
];

/// 按 5×5 大街区生产规范模块化组装功能区布局：
/// - 保持公园/河道/两侧住宅窄带骨架不变；
/// - 中心格 (2,2) 固定为 Night；
/// - 严格保持 food=8 / snack=6 / hotel=4 / night=4 / cbd=3 总数配比；
/// - 四角/外环优先放 hotel 与 cbd，中心四邻优先放活力街区（night/food/snack）。
fn assemble_zone_grid(mr: &mut Rng) -> [[Zone; 7]; 8] {
    let mut grid = ZONES;
    let shuffle = |rng: &mut Rng, items: &mut [(usize, usize)]| {
        for i in (1..items.len()).rev() {
            let j = rng.js_below(i as u32 + 1) as usize;
            items.swap(i, j);
        }
    };
    let shuffle_z = |rng: &mut Rng, items: &mut [Zone]| {
        for i in (1..items.len()).rev() {
            let j = rng.js_below(i as u32 + 1) as usize;
            items.swap(i, j);
        }
    };

    let mut assigned = [[None::<Zone>; 5]; 5];
    assigned[2][2] = Some(Zone::Night); // 中心格永远为酒吧街（需求曲线最宽、最热闹）

    // 1. 先在 4 个角格及南北两排外围格里安置 4 个 hotel 和 3 个 cbd（避开中心和中心四邻）
    let mut corners = [(0usize, 0usize), (0, 4), (4, 0), (4, 4)];
    shuffle(mr, &mut corners);
    // 至少在南北各放 2 个 hotel，或者在 4 角 + 外围里抽 4 个位置
    let mut outer: Vec<(usize, usize)> = vec![(0, 1), (0, 2), (0, 3), (1, 0), (1, 4), (3, 0), (3, 4), (4, 1), (4, 2), (4, 3)];
    shuffle(mr, &mut outer);
    let mut hotel_slots = Vec::with_capacity(4);
    hotel_slots.extend_from_slice(&corners[..2]);
    // 再从剩余角格和外围南/北边取 2 个 hotel
    let mut rest_outer: Vec<(usize, usize)> = corners[2..].iter().chain(outer.iter()).copied().collect();
    shuffle(mr, &mut rest_outer);
    for pos in rest_outer.iter().copied() {
        if hotel_slots.len() >= 4 {
            break;
        }
        hotel_slots.push(pos);
    }
    for (r, c) in hotel_slots {
        assigned[r][c] = Some(Zone::Hotel);
    }

    let mut cbd_candidates: Vec<(usize, usize)> = rest_outer
        .into_iter()
        .filter(|&(r, c)| assigned[r][c].is_none())
        .collect();
    shuffle(mr, &mut cbd_candidates);
    for (r, c) in cbd_candidates.into_iter().take(3) {
        assigned[r][c] = Some(Zone::Cbd);
    }

    // 2. 中心四邻（(1,2),(2,1),(2,3),(3,2)）填入剩余 3 个 Night + 1 个 Food/Snack，保证中心全夜接力
    let mut ring = [(1usize, 2usize), (2, 1), (2, 3), (3, 2)];
    shuffle(mr, &mut ring);
    let mut pool_rest = vec![
        Zone::Food, Zone::Food, Zone::Food, Zone::Food, Zone::Food, Zone::Food, Zone::Food, Zone::Food,
        Zone::Snack, Zone::Snack, Zone::Snack, Zone::Snack, Zone::Snack, Zone::Snack,
    ];
    shuffle_z(mr, &mut pool_rest);
    let mut center_ring_zones = vec![Zone::Night, Zone::Night, Zone::Night, pool_rest.pop().unwrap()];
    shuffle_z(mr, &mut center_ring_zones);
    for ((r, c), z) in ring.into_iter().zip(center_ring_zones) {
        assigned[r][c] = Some(z);
    }

    // 3. 剩余空位用剩下的 food / snack 填满
    for row in &mut assigned {
        for cell in row {
            if cell.is_none() {
                *cell = Some(pool_rest.pop().expect("剩余区块数量精确匹配"));
            }
        }
    }

    for r in 0..5 {
        for c in 0..5 {
            grid[BIG_BANDS[r]][BIG_COLS[c]] = assigned[r][c].expect("已填满");
        }
    }
    grid
}

/// 校验一座城市是否完全符合 5×5 地图生产规范（尺寸、配比、出入口落路、全城及封桥连通性、无重名）。
pub fn validate_city(c: &City) -> Result<(), String> {
    if c.w != MAP_W || c.h != MAP_H || c.grid.len() != (MAP_W * MAP_H) as usize {
        return Err(format!("地图尺寸非法：{}x{} grid={}", c.w, c.h, c.grid.len()));
    }
    if c.blocks.len() != 8 * 7 {
        return Err(format!("街区数非法：{}", c.blocks.len()));
    }
    if c.exits.len() != 28 {
        return Err(format!("出城口数非法：{}", c.exits.len()));
    }
    let mut counts: std::collections::BTreeMap<&'static str, usize> = std::collections::BTreeMap::new();
    for r in 0..5 {
        for k in 0..5 {
            let (y0, y1) = RB[BIG_BANDS[r]];
            let (x0, x1) = CB[BIG_COLS[k]];
            let blk = c
                .blocks
                .iter()
                .find(|b| b.x0 == x0 && b.y0 == y0 && b.x1 == x1 && b.y1 == y1)
                .ok_or_else(|| format!("缺少大街区 ({r},{k})"))?;
            if r == 2 && k == 2 && blk.z != Zone::Night {
                return Err(format!("中心街区必须为 night，实际为 {}", blk.z));
            }
            *counts.entry(blk.z.as_str()).or_insert(0) += 1;
            let cell = (r * 5 + k) as i8;
            let cell_venues: Vec<usize> = c
                .venues
                .iter()
                .copied()
                .filter(|&v| c.lot_cell[v] == cell)
                .collect();
            if cell_venues.is_empty() {
                return Err(format!("大街区 ({r},{k}) 缺少出单场所"));
            }
            if !cell_venues.iter().all(|&v| c.lots[v].z == blk.z) {
                return Err(format!("大街区 ({r},{k}) 出单场所类型与街区不一致"));
            }
        }
    }
    for (k, expect) in [("food", 8), ("snack", 6), ("hotel", 4), ("night", 4), ("cbd", 3)] {
        if counts.get(k).copied().unwrap_or(0) != expect {
            return Err(format!("大街区类型 {k} 数量应为 {expect}，实际 {:?}", counts.get(k)));
        }
    }
    if c.lots[c.hq].z != Zone::Hq || c.dest.contains(&c.hq) {
        return Err("总部地块类型或目的地排除异常".into());
    }
    let mut seen_names = BTreeSet::new();
    for (i, l) in c.lots.iter().enumerate() {
        if !c.is_road(l.ent) {
            return Err(format!("地块 {i}（{}）出入口 {} 不在路面", l.name, l.ent));
        }
        if l.name.contains('期') {
            return Err(format!("地块 {i} 名称含期数后缀：{}", l.name));
        }
        if !seen_names.insert(l.name.as_str()) {
            return Err(format!("地块名称重复：{}", l.name));
        }
    }
    for a in &c.areas {
        if !c.is_road(a.ent) {
            return Err(format!("住区 {} 出入口 {} 不在路面", a.name, a.ent));
        }
    }
    // 连通性校验：从总部门口沿路面（且分别试封每座桥）可达全部地块门口和全部出城口
    let road_set: BTreeSet<u32> = c.road_tiles.iter().copied().collect();
    let bfs_check = |closed: &BTreeSet<u32>| -> Result<(), String> {
        let start = c.lots[c.hq].ent;
        let mut seen = BTreeSet::new();
        let mut q = VecDeque::from([start]);
        seen.insert(start);
        while let Some(cur) = q.pop_front() {
            let x = cur % MAP_W;
            let y = cur / MAP_W;
            let mut nbs = [None; 4];
            if x + 1 < MAP_W { nbs[0] = Some(cur + 1); }
            if x > 0 { nbs[1] = Some(cur - 1); }
            if y + 1 < MAP_H { nbs[2] = Some(cur + MAP_W); }
            if y > 0 { nbs[3] = Some(cur - MAP_W); }
            for nb in nbs.into_iter().flatten() {
                if road_set.contains(&nb) && !closed.contains(&nb) && seen.insert(nb) {
                    q.push_back(nb);
                }
            }
        }
        for (i, l) in c.lots.iter().enumerate() {
            if !seen.contains(&l.ent) {
                return Err(format!("地块 {i}（{}）从总部不可达", l.name));
            }
        }
        for &ex in &c.exits {
            if !seen.contains(&ex) {
                return Err(format!("出城口 {ex} 从总部不可达"));
            }
        }
        Ok(())
    };
    bfs_check(&BTreeSet::new())?;
    for b in BRIDGES.iter() {
        let mut closed = BTreeSet::new();
        for &col in b.cols {
            for r in RIVER {
                closed.insert(r * MAP_W + col);
            }
        }
        bfs_check(&closed)?;
    }
    Ok(())
}

/// 按种子生成城市。`MAP_SEED` 保持与原型完全一致的布局；其余种子走模块化街区拼装。
pub fn build_city_with_seed(seed: u32) -> City {
    let seed = if seed == 0 { MAP_SEED } else { seed };
    let is_default = seed == MAP_SEED;
    let n = (MAP_W * MAP_H) as usize;

    // 1. 格子：路、河、桥
    let mut grid = vec![0u8; n];
    for y in 0..MAP_H {
        for x in 0..MAP_W {
            let riv = RIVER.contains(&y);
            let bridge = BRIDGES.iter().any(|b| b.cols.contains(&x));
            let road = ROAD_R.contains(&y) || ROAD_C.contains(&x);
            grid[(y * MAP_W + x) as usize] = if riv {
                if bridge { 3 } else { 2 }
            } else if road {
                1
            } else {
                0
            };
        }
    }
    let is_road = |i: usize| grid[i] == 1 || grid[i] == 3;

    // 2. 地块：逐街区切分，宽度与街区排布由 mr 决定
    let mut mr = Rng::new(seed);
    let zone_grid = if is_default { ZONES } else { assemble_zone_grid(&mut mr) };
    let mut lots: Vec<Lot> = Vec::new();
    let mut lot_cell: Vec<i8> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    for (ri, &(y0, y1)) in RB.iter().enumerate() {
        for (ci, &(x0, x1)) in CB.iter().enumerate() {
            let z = zone_grid[ri][ci];
            let cell: i8 = match (BIG_BANDS.iter().position(|&b| b == ri), BIG_COLS.iter().position(|&c| c == ci)) {
                (Some(r), Some(c)) => (r * 5 + c) as i8,
                _ => -1,
            };
            blocks.push(Block { x0, y0, x1, y1, z });
            if z == Zone::Park || z == Zone::River {
                continue;
            }
            let bh = y1 - y0 + 1;
            let rows: Vec<(u32, u32)> = if bh >= 6 {
                let half = bh / 2;
                vec![(y0, y0 + half - 1), (y0 + half, y1)]
            } else {
                vec![(y0, y1)]
            };
            for (k, &(ly0, ly1)) in rows.iter().enumerate() {
                let mut x = x0;
                while x <= x1 {
                    let mut w = 3 + mr.js_below(3);
                    if x1 - x + 1 < w + 3 {
                        w = x1 - x + 1;
                    }
                    let lx1 = x1.min(x + w - 1);
                    let ex = (x + lx1) / 2;
                    let mut ey: i32 = if rows.len() == 2 && k == 0 {
                        ly0 as i32 - 1
                    } else {
                        ly1 as i32 + 1
                    };
                    let on_road = ey >= 0 && ey < MAP_H as i32 && is_road((ey as u32 * MAP_W + ex) as usize);
                    if !on_road {
                        // 原型：翻到另一侧再试一次（不检查第二次的结果）
                        ey = if ey == ly1 as i32 + 1 { ly0 as i32 - 1 } else { ly1 as i32 + 1 };
                    }
                    let ey = ey as u32;
                    lot_cell.push(cell);
                    lots.push(Lot {
                        x0: x,
                        y0: ly0,
                        x1: lx1,
                        y1: ly1,
                        z,
                        ent: ey * MAP_W + ex,
                        ex,
                        ey,
                        up: ey < ly0,
                        name: String::new(),
                    });
                    x = lx1 + 1;
                }
            }
        }
    }

    // 3. 总部：默认城放在东北角酒店街区最东侧；模块化城在 4 个酒店街区中随机挑 1 个并保留该格其余出单地块
    let hq = if is_default {
        let hq_cell = (BIG_COLS.len() - 1) as i8;
        lots.iter()
            .enumerate()
            .filter(|(i, l)| lot_cell[*i] == hq_cell && l.y0 == RB[BIG_BANDS[0]].0)
            .max_by_key(|(_, l)| l.x0)
            .map(|(i, _)| i)
            .expect("总部地块存在")
    } else {
        let mut hotel_cells: Vec<i8> = (0..25i8)
            .filter(|&cell| {
                lots.iter()
                    .enumerate()
                    .filter(|(i, l)| lot_cell[*i] == cell && l.z == Zone::Hotel)
                    .count()
                    >= 2
            })
            .collect();
        if hotel_cells.is_empty() {
            hotel_cells.push(0);
        }
        let chosen_cell = hotel_cells[mr.js_below(hotel_cells.len() as u32) as usize];
        let mut candidates: Vec<usize> = lots
            .iter()
            .enumerate()
            .filter(|(i, l)| lot_cell[*i] == chosen_cell && l.z == Zone::Hotel)
            .map(|(i, _)| i)
            .collect();
        let pick = mr.js_below(candidates.len() as u32) as usize;
        candidates.swap_remove(pick)
    };
    lots[hq].z = Zone::Hq;
    lots[hq].name = HQ_NAME.into();

    // 4. 起名：按区首次出现的顺序分组，Fisher-Yates 洗牌候选池后依次分配
    let mut order: Vec<Zone> = Vec::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, l) in lots.iter().enumerate() {
        match order.iter().position(|&z| z == l.z) {
            Some(gi) => groups[gi].push(i),
            None => {
                order.push(l.z);
                groups.push(vec![i]);
            }
        }
    }
    for (z, idxs) in order.iter().zip(&groups) {
        let pool: &[&str] = NAMES.iter().find(|(k, _)| *k == z.as_str()).map(|(_, v)| *v).unwrap_or(&[]);
        if pool.is_empty() {
            continue; // 总部已有名字
        }
        let mut pool: Vec<&str> = pool.to_vec();
        if !is_default {
            if let Some((_, extra)) = EXTRA_NAMES.iter().find(|(k, _)| *k == z.as_str()) {
                pool.extend_from_slice(extra);
            }
        }
        for i in (1..pool.len()).rev() {
            let j = mr.js_below(i as u32 + 1) as usize;
            pool.swap(i, j);
        }
        for (i, &li) in idxs.iter().enumerate() {
            if !lots[li].name.is_empty() {
                continue;
            }
            let suffix = if i >= pool.len() { format!("{}号", i / pool.len() + 1) } else { String::new() };
            lots[li].name = format!("{}{}", pool[i % pool.len()], suffix);
        }
    }

    // 5. 场所、目的地、出城口、住区
    let venues: Vec<usize> = lots
        .iter()
        .enumerate()
        .filter(|(_, l)| VENUE_Z.contains(&l.z))
        .map(|(i, _)| i)
        .collect();
    let dest: Vec<usize> = lots
        .iter()
        .enumerate()
        .filter(|(_, l)| l.z == Zone::Res || l.z == Zone::Hotel)
        .map(|(i, _)| i)
        .collect();

    let mut exits: Vec<u32> = Vec::new();
    for &x in ROAD_C.iter() {
        exits.push(x);
        exits.push((MAP_H - 1) * MAP_W + x);
    }
    for &y in ROAD_R.iter() {
        exits.push(y * MAP_W);
        exits.push(y * MAP_W + MAP_W - 1);
    }

    let extra = ["大学城", "工业园", "滨江新区", "老城区", "南湖片区", "北岸花园"];
    let res_names: &[&str] = NAMES.iter().find(|(k, _)| *k == "res").map(|(_, v)| *v).unwrap_or(&[]);
    let areas: Vec<Area> = res_names
        .iter()
        .chain(extra.iter())
        .enumerate()
        .map(|(i, &name)| Area { name: name.into(), ent: exits[i * EXIT_STRIDE % exits.len()] })
        .collect();

    let road_tiles: Vec<u32> = (0..n as u32).filter(|&i| is_road(i as usize)).collect();

    let bridges = BRIDGES.iter().map(|b| BridgeInfo { n: b.n, cols: b.cols.to_vec() }).collect();
    City {
        seed,
        w: MAP_W,
        h: MAP_H,
        road_r: ROAD_R.to_vec(),
        road_c: ROAD_C.to_vec(),
        river: RIVER.to_vec(),
        bridges,
        grid,
        blocks,
        lots,
        hq,
        lot_cell,
        venues,
        dest,
        exits,
        areas,
        road_tiles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn city_shape_is_expected() {
        let c = city();
        assert_eq!((c.w, c.h), (57, 47));
        assert_eq!(c.grid.len(), 57 * 47);
        assert_eq!(c.blocks.len(), 8 * 7);
        assert_eq!(c.lots.len(), 121, "大街区地块（中心大列 9 格宽，切分后 121 - 20 = 101 个）+ 两侧窄带 20 个小区");
        assert_eq!(c.venues.len(), 100, "100 个出单场所（大街区地块 101 个去掉总部）");
        assert_eq!(c.dest.len(), 35, "两侧窄带 20 个小区 + 酒店格 15 个地块（16 去掉总部）");
        assert_eq!(c.exits.len(), 28, "纵路 6 条 × 2 + 横路 8 条 × 2");
        assert_eq!(c.areas.len(), 34);
        assert_eq!(c.lots[c.hq].name, HQ_NAME);
        assert_eq!(c.lots[c.hq].z, Zone::Hq);
        assert!(!c.dest.contains(&c.hq), "总部不是目的地（原型按 z==='hq' 排除）");
        assert_eq!(c.lot_cell.len(), c.lots.len());
        // 总部在东北角的酒店格（第 1 排第 5 列），那一格仍有别的场所
        assert_eq!(c.lot_cell[c.hq], 4);
        assert!(c.venues.iter().any(|&v| c.lot_cell[v] == 4));
    }

    #[test]
    fn grid_matches_manual_expectation() {
        let c = city();
        let w = c.w as usize;
        // (0,0) 空地；(5,0) 纵路；河道行 28：桥列是桥、其余是水；不是桥的纵路在河里中断
        assert_eq!(c.grid[0], 0);
        assert_eq!(c.grid[5], 1);
        assert_eq!(c.grid[28 * w + 14], 3, "河道行上的桥列是桥");
        assert_eq!(c.grid[28 * w + 23], 3);
        assert_eq!(c.grid[28 * w + 24], 2, "中山大桥只有 23 一格，24 已是河里的水");
        assert_eq!(c.grid[28 * w + 42], 3);
        assert_eq!(c.grid[28 * w + 5], 2, "不是桥的纵路在河道行是水");
        assert_eq!(c.grid[28 * w + 33], 2, "河道行的普通格是水");
        for b in BRIDGES.iter() {
            assert!(b.cols.iter().all(|x| ROAD_C.contains(x)), "{} 的桥列必须是纵路", b.n);
        }
        assert!(c.road_tiles.len() > 400);
    }

    #[test]
    fn center_column_is_centered_on_map() {
        // 地图宽 57 格，中心列是 28（格坐标 28.5 的那一格）：纵路与街区带都关于 28 对称
        assert_eq!(MAP_W, 57);
        let mirror = MAP_W - 1;
        for &x in ROAD_C.iter() {
            assert!(ROAD_C.contains(&(mirror - x)), "纵路 {x} 的镜像 {} 也应是纵路", mirror - x);
        }
        for (i, &(x0, x1)) in CB.iter().enumerate() {
            let (m0, m1) = CB[CB.len() - 1 - i];
            assert_eq!((x0, x1), (mirror - m1, mirror - m0), "街区带 {i} 与镜像街区带成对");
        }
        let (cx0, cx1) = CB[3];
        assert_eq!((cx0, cx1), (24, 32), "中心大列是 24..=32");
        assert_eq!(cx0 + cx1, 2 * 28, "中心大列的中心是地图中心列 28");
        assert_eq!(BRIDGES[1].cols, &[23], "中山大桥是单格道路");
    }

    #[test]
    fn name_pools_cover_every_zone_without_suffix() {
        let c = city();
        for (key, pool) in NAMES.iter() {
            let mut seen = std::collections::BTreeSet::new();
            for n in pool.iter() {
                assert!(seen.insert(*n), "{key} 候选池里有重名：{n}");
            }
            let count = c.lots.iter().filter(|l| l.z.as_str() == *key).count();
            assert!(pool.len() >= count, "{key}：场所 {count} 个，候选 {} 个，不够分", pool.len());
        }
        let suffixed: Vec<&str> = c.lots.iter().map(|l| l.name.as_str()).filter(|n| n.contains('期')).collect();
        assert!(suffixed.is_empty(), "不应有“N 期”后缀：{suffixed:?}");
    }

    #[test]
    fn five_by_five_big_blocks_each_have_a_venue_of_the_planned_type() {
        let c = city();
        // 大街区的格数、类型分布：food 8 / snack 6 / hotel 4 / night 4 / cbd 3，中心格（第 3 排第 3 列）是 night
        let mut count = std::collections::BTreeMap::new();
        for r in 0..5 {
            for k in 0..5 {
                let z = ZONES[BIG_BANDS[r]][BIG_COLS[k]];
                *count.entry(z.as_str()).or_insert(0) += 1;
                let venues: Vec<_> = c.venues.iter().filter(|&&v| c.lot_cell[v] == (r * 5 + k) as i8).collect();
                assert!(!venues.is_empty(), "大街区 ({r},{k}) 至少要有一个出单场所");
                assert!(venues.iter().all(|&&v| c.lots[v].z == z), "大街区 ({r},{k}) 的场所类型和街区类型一致");
                let (y0, y1) = RB[BIG_BANDS[r]];
                let (x0, x1) = CB[BIG_COLS[k]];
                assert!(y1 - y0 + 1 >= 6 && x1 - x0 + 1 >= 6, "大街区边长不小于 6 格（客户端 BIG_BLOCK_MIN_TILES）");
            }
        }
        assert_eq!(count["food"], 8);
        assert_eq!(count["snack"], 6);
        assert_eq!(count["hotel"], 4);
        assert_eq!(count["night"], 4);
        assert_eq!(count["cbd"], 3);
        assert_eq!(ZONES[BIG_BANDS[2]][BIG_COLS[2]], Zone::Night, "中心街区是 night");
    }

    #[test]
    fn exits_rotate_through_every_exit() {
        let c = city();
        fn gcd(a: usize, b: usize) -> usize {
            if b == 0 { a } else { gcd(b, a % b) }
        }
        assert_eq!(gcd(EXIT_STRIDE, c.exits.len()), 1, "步长要和出城口个数（28）互质，轮转才走遍所有口");
        let distinct: std::collections::BTreeSet<u32> = c.areas.iter().map(|a| a.ent).collect();
        assert!(distinct.len() >= 20, "34 个住区应分散在大多数出城口，实际 {}", distinct.len());
    }

    #[test]
    fn area_entrances_hit_road_tiles() {
        let c = city();
        for a in &c.areas {
            assert!(c.is_road(a.ent), "{} 的出入口 {} 应是路面", a.name, a.ent);
        }
    }

    #[test]
    fn assembled_cities_for_100_seeds_meet_spec_and_differ() {
        validate_city(city()).expect("默认城符合规范");
        let mut layouts = std::collections::BTreeSet::new();
        for s in 1..=100u32 {
            let c = city_for_seed(s * 97 + 13);
            validate_city(&c).unwrap_or_else(|e| panic!("seed {s} 校验失败: {e}"));
            let sig: Vec<String> = c
                .blocks
                .iter()
                .map(|b| b.z.as_str().to_string())
                .chain(c.lots.iter().take(6).map(|l| l.name.clone()))
                .collect();
            layouts.insert(sig);
        }
        assert!(layouts.len() >= 95, "100 个不同种子应拼装出差异明显的城市（实际 {} 种）", layouts.len());
    }
}
