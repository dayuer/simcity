//! 代驾视角的 TS 导出（计划 D3）。底座的响应结构（`base::runs::RunStartResp` 等）里
//! `start` / `ctx` / `result` 是透传的 JSON，不能写 `#[ts(as = "daijia::…")]`（边界检查
//! 会拦）；这里声明同名的强类型结构专门用于导出，生成的文件名和内容都和搬家前一致
//! （NightStartResp.ts、NightFinishResp.ts、CmdResp.ts），前端类型引用一处都不用改。

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct NightStartResp {
    pub night_id: i64,
    pub seed: i64,
    #[ts(as = "daijia::State")]
    pub start: Value,
    #[ts(as = "daijia::NightCtx")]
    pub ctx: Value,
    pub started_at: i64,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct NightFinishResp {
    #[ts(as = "daijia::NightResult")]
    pub result: Value,
    pub version: i64,
    pub hash_match: Option<bool>,
    pub version_changed: bool,
}

#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CmdResp {
    pub version: i64,
    #[ts(as = "daijia::State")]
    pub state: Value,
}
