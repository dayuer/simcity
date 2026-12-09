//! GM 协议 v1 的全部请求、响应与清单数据类型。
//!
//! 所有结构体与枚举字段均采用 `camelCase` 序列化，并通过 `ts-rs` 导出 TypeScript 类型。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// 游戏基本元信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GameInfo {
    pub id: String,
    pub name: String,
    pub build: String,
    pub sim_version: u32,
    pub config_hash: String,
}

/// 玩家摘要字段类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub enum SummaryFieldType {
    Text,
    Int,
    Money,
}

/// 玩家摘要字段描述（由游戏清单声明，中台据此动态渲染）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct SummaryField {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub field_type: SummaryFieldType,
}

/// 补偿/发放资源种类。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GrantKind {
    pub kind: String,
    pub label: String,
    pub unit: String,
}

/// 运营动态配置项描述。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct OpsConfigSpec {
    pub schema: Value,
}

/// 玩法数值配置仓库与校验 Schema 描述。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GameplayConfigSpec {
    pub repo: String,
    pub path: String,
    pub schema: Value,
}

/// 游戏章节描述。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct ChapterInfo {
    pub n: u32,
    pub title: String,
}

/// `GET /gm/v1/manifest` 响应：游戏能力清单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct Manifest {
    pub protocol: u32,
    pub game: GameInfo,
    pub capabilities: Vec<String>,
    pub player_summary: Vec<SummaryField>,
    pub grants: Vec<GrantKind>,
    pub ops_config: BTreeMap<String, OpsConfigSpec>,
    pub gameplay_config: Option<GameplayConfigSpec>,
    pub chapters: Vec<ChapterInfo>,
}

/// `GET /gm/v1/players?q=` 返回的玩家简要信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct PlayerBrief {
    pub id: i64,
    pub company_name: Option<String>,
    pub banned: bool,
    pub created_at: i64,
}

/// 玩家流水条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub id: i64,
    pub amount: i64,
    pub kind: String,
    pub night_id: Option<i64>,
    pub dedup_key: Option<String>,
    pub created_at: i64,
    pub applied_at: Option<i64>,
    pub voided_by_restore: bool,
}

/// `GET /gm/v1/players/{id}` 返回的玩家详情。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct PlayerDetail {
    pub id: i64,
    pub summary: BTreeMap<String, Value>,
    pub banned: bool,
    pub created_at: i64,
    pub district: Option<String>,
    pub charges: i32,
    pub tokens: i32,
    pub save_version: i64,
    pub save: Value,
    pub pending_ledger: Vec<LedgerEntry>,
    pub recent_ledger: Vec<LedgerEntry>,
}

/// 夜晚记录摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct NightBrief {
    pub id: i64,
    pub status: String,
    pub started_at: i64,
    pub settled_at: Option<i64>,
    pub sim_version: u32,
    pub config_hash: String,
    pub hash_match: Option<bool>,
    pub net: Option<i64>,
}

/// `GET /gm/v1/nights/{id}` 返回的完整夜晚回放记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct NightRecord {
    pub id: i64,
    pub player_id: i64,
    pub status: String,
    pub sim_version: u32,
    pub config_hash: String,
    pub seed: i64,
    pub start_snapshot: Value,
    pub input_log: Option<Value>,
    pub client_checkpoints: Option<Vec<String>>,
    pub server_checkpoints: Option<Vec<String>>,
    pub checkpoint_ticks: Option<Vec<u32>>,
    pub client_hash: Option<String>,
    pub server_hash: Option<String>,
    pub hash_match: Option<bool>,
    pub result: Option<Value>,
    pub started_at: i64,
    pub settled_at: Option<i64>,
}

/// `GET /gm/v1/players/{id}/commands` 返回的白昼指令历史条目。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct CommandEntry {
    pub cmd_id: String,
    pub cmd: Value,
    pub base_version: i64,
    pub response: Value,
    pub created_at: i64,
}

/// `POST /gm/v1/players/{id}/ban` 请求体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct BanRequest {
    pub reason: String,
}

/// `POST /gm/v1/players/{id}/unban` 请求体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct UnbanRequest {
    pub reason: String,
}

/// 通用写操作成功结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct ActionResult {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// 单条资源发放项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GrantItem {
    pub player_id: i64,
    pub kind: String,
    pub amount: i64,
}

/// `POST /gm/v1/grants` 请求体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GrantRequest {
    pub items: Vec<GrantItem>,
    pub key: String,
    pub note: String,
}

/// 单玩家发放结果状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub enum GrantStatus {
    Granted,
    AlreadyGranted,
    Refused,
}

/// `POST /gm/v1/grants` 单个玩家的发放结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GrantOutcome {
    pub player_id: i64,
    pub status: GrantStatus,
    pub reason: Option<String>,
}

/// `POST /gm/v1/players/{id}/rename` 请求体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct RenameRequest {
    pub name: String,
    pub reason: String,
}

/// `POST /gm/v1/players/{id}/restore` 请求体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct RestoreRequest {
    pub night_id: i64,
    pub dry_run: bool,
}

/// 存档恢复预演结果（`dryRun: true`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct RestorePreview {
    pub save_summary_before: BTreeMap<String, Value>,
    pub save_summary_after: BTreeMap<String, Value>,
    pub voided_nights: u32,
    pub ledger_affected: u32,
    pub gm_grants_affected: u32,
    pub not_rolled_back: Vec<String>,
}

/// 存档恢复执行结果（`dryRun: false`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct RestoreResult {
    pub applied: bool,
    pub save_version: i64,
    pub save_summary_before: BTreeMap<String, Value>,
    pub save_summary_after: BTreeMap<String, Value>,
    pub voided_nights: u32,
    pub ledger_affected: u32,
    pub gm_grants_affected: u32,
    pub not_rolled_back: Vec<String>,
}

/// 单项运营动态配置当前值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct OpsConfigEntry {
    pub value: Value,
    pub version: i64,
    pub updated_at: i64,
}

/// `GET /gm/v1/ops-config` 响应映射类型。
pub type OpsConfigMap = BTreeMap<String, OpsConfigEntry>;

/// `PUT /gm/v1/ops-config/{key}` 请求体。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct PutOpsConfigRequest {
    pub value: Value,
    pub expect_version: i64,
}

/// `PUT /gm/v1/ops-config/{key}` 响应体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct PutOpsConfigResponse {
    pub version: i64,
}

/// 改名来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub enum NameChangeSource {
    Player,
    Gm,
}

/// 改名机审判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub enum NameVerdict {
    Pass,
    Risky,
    Unchecked,
}

/// `GET /gm/v1/moderation/names` 返回的公司名变更记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct NameChange {
    pub id: i64,
    pub player_id: i64,
    pub old_name: Option<String>,
    pub new_name: String,
    pub source: NameChangeSource,
    pub verdict: NameVerdict,
    pub operator: Option<String>,
    pub created_at: i64,
}

/// `POST /gm/v1/gameplay-config/validate` 请求体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct ValidateGameplayConfigRequest {
    pub text: String,
}

/// `POST /gm/v1/gameplay-config/validate` 响应体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct ValidateGameplayConfigResponse {
    pub ok: bool,
    pub hash: Option<String>,
    pub errors: Vec<String>,
}

/// GM 接口标准错误体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GmError {
    pub code: String,
    pub message: String,
}

/// `GET /gm/v1/events` 返回的游戏业务事件记录。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "export", ts(export))]
#[ts(rename_all = "camelCase")]
pub struct GameEventRecord {
    pub id: i64,
    pub player_id: i64,
    pub kind: String,
    pub data: Value,
    pub at: i64,
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;
    use serde_json::json;

    use super::*;

    fn roundtrip<T>(value: &T) -> Value
    where
        T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let v = serde_json::to_value(value).expect("序列化失败");
        let back: T = serde_json::from_value(v.clone()).expect("反序列化失败");
        assert_eq!(&back, value);
        v
    }

    #[test]
    fn all_types_serde_roundtrip_and_camel_case() {
        let manifest = Manifest {
            protocol: crate::PROTOCOL_VERSION,
            game: GameInfo {
                id: "daijia".into(),
                name: "超级代驾".into(),
                build: "abc1234".into(),
                sim_version: 3,
                config_hash: "deadbeef".into(),
            },
            capabilities: vec![
                crate::capability::PLAYER_SEARCH.into(),
                crate::capability::PLAYER_RESTORE_SNAPSHOT.into(),
            ],
            player_summary: vec![SummaryField {
                key: "cash".into(),
                label: "现金".into(),
                field_type: SummaryFieldType::Money,
            }],
            grants: vec![GrantKind {
                kind: "cash".into(),
                label: "现金".into(),
                unit: "元".into(),
            }],
            ops_config: BTreeMap::from([(
                "banner".into(),
                OpsConfigSpec {
                    schema: json!({"type": "object"}),
                },
            )]),
            gameplay_config: Some(GameplayConfigSpec {
                repo: "dayuer/sim-daijia".into(),
                path: "config/gameplay.jsonc".into(),
                schema: json!({"type": "object"}),
            }),
            chapters: vec![ChapterInfo {
                n: 1,
                title: "江城初夜".into(),
            }],
        };
        let mv = roundtrip(&manifest);
        assert_eq!(mv["game"]["simVersion"], 3);
        assert_eq!(mv["game"]["configHash"], "deadbeef");
        assert_eq!(mv["playerSummary"][0]["type"], "money");
        assert!(mv.get("player_summary").is_none());
        assert!(mv["opsConfig"]["banner"].get("schema").is_some());
        assert!(mv["gameplayConfig"].get("repo").is_some());

        let pb = roundtrip(&PlayerBrief {
            id: 7,
            company_name: Some("夜鹰代驾".into()),
            banned: false,
            created_at: 1_700_000_000_000,
        });
        assert!(pb.get("companyName").is_some());
        assert!(pb.get("createdAt").is_some());

        let ledger = LedgerEntry {
            id: 1,
            amount: 500,
            kind: "gm_grant".into(),
            night_id: Some(9),
            dedup_key: Some("k-1".into()),
            created_at: 100,
            applied_at: Some(200),
            voided_by_restore: false,
        };
        let lv = roundtrip(&ledger);
        assert!(lv.get("nightId").is_some());
        assert!(lv.get("dedupKey").is_some());
        assert!(lv.get("appliedAt").is_some());
        assert!(lv.get("voidedByRestore").is_some());

        let pd = roundtrip(&PlayerDetail {
            id: 7,
            summary: BTreeMap::from([("cash".into(), json!(1200))]),
            banned: false,
            created_at: 100,
            district: Some("江汉区".into()),
            charges: 5,
            tokens: 2,
            save_version: 11,
            save: json!({"cash": 1200}),
            pending_ledger: vec![ledger.clone()],
            recent_ledger: vec![ledger],
        });
        assert!(pd.get("saveVersion").is_some());
        assert!(pd.get("pendingLedger").is_some());
        assert!(pd.get("recentLedger").is_some());

        let nb = roundtrip(&NightBrief {
            id: 9,
            status: "finished".into(),
            started_at: 100,
            settled_at: Some(200),
            sim_version: 3,
            config_hash: "abc".into(),
            hash_match: Some(true),
            net: Some(800),
        });
        assert!(nb.get("startedAt").is_some());
        assert!(nb.get("settledAt").is_some());
        assert!(nb.get("simVersion").is_some());
        assert!(nb.get("configHash").is_some());
        assert!(nb.get("hashMatch").is_some());

        let nr = roundtrip(&NightRecord {
            id: 9,
            player_id: 7,
            status: "finished".into(),
            sim_version: 3,
            config_hash: "abc".into(),
            seed: 42,
            start_snapshot: json!({}),
            input_log: Some(json!([])),
            client_checkpoints: Some(vec!["h1".into()]),
            server_checkpoints: Some(vec!["h1".into()]),
            checkpoint_ticks: Some(vec![10]),
            client_hash: Some("h1".into()),
            server_hash: Some("h1".into()),
            hash_match: Some(true),
            result: Some(json!({"net": 800})),
            started_at: 100,
            settled_at: Some(200),
        });
        assert!(nr.get("playerId").is_some());
        assert!(nr.get("startSnapshot").is_some());
        assert!(nr.get("inputLog").is_some());
        assert!(nr.get("clientCheckpoints").is_some());
        assert!(nr.get("serverCheckpoints").is_some());
        assert!(nr.get("checkpointTicks").is_some());
        assert!(nr.get("clientHash").is_some());
        assert!(nr.get("serverHash").is_some());
        assert!(nr.get("hashMatch").is_some());

        let ce = roundtrip(&CommandEntry {
            cmd_id: "c1".into(),
            cmd: json!({"type": "hire"}),
            base_version: 10,
            response: json!({"ok": true}),
            created_at: 300,
        });
        assert!(ce.get("cmdId").is_some());
        assert!(ce.get("baseVersion").is_some());
        assert!(ce.get("createdAt").is_some());

        roundtrip(&BanRequest {
            reason: "作弊".into(),
        });
        roundtrip(&UnbanRequest {
            reason: "误封".into(),
        });
        roundtrip(&ActionResult {
            ok: true,
            message: Some("已完成".into()),
        });

        let gr = roundtrip(&GrantRequest {
            items: vec![GrantItem {
                player_id: 7,
                kind: "cash".into(),
                amount: 1000,
            }],
            key: "grant-001".into(),
            note: "补偿".into(),
        });
        assert!(gr["items"][0].get("playerId").is_some());

        let go = roundtrip(&GrantOutcome {
            player_id: 7,
            status: GrantStatus::AlreadyGranted,
            reason: None,
        });
        assert_eq!(go["status"], "alreadyGranted");
        assert!(go.get("playerId").is_some());

        roundtrip(&RenameRequest {
            name: "合规公司".into(),
            reason: "违规名称".into(),
        });

        let rr = roundtrip(&RestoreRequest {
            night_id: 9,
            dry_run: true,
        });
        assert!(rr.get("nightId").is_some());
        assert!(rr.get("dryRun").is_some());

        let rp = roundtrip(&RestorePreview {
            save_summary_before: BTreeMap::from([("cash".into(), json!(100))]),
            save_summary_after: BTreeMap::from([("cash".into(), json!(500))]),
            voided_nights: 2,
            ledger_affected: 1,
            gm_grants_affected: 0,
            not_rolled_back: vec!["leaderboard".into()],
        });
        assert!(rp.get("saveSummaryBefore").is_some());
        assert!(rp.get("saveSummaryAfter").is_some());
        assert!(rp.get("voidedNights").is_some());
        assert!(rp.get("ledgerAffected").is_some());
        assert!(rp.get("gmGrantsAffected").is_some());
        assert!(rp.get("notRolledBack").is_some());

        let rres = roundtrip(&RestoreResult {
            applied: true,
            save_version: 12,
            save_summary_before: BTreeMap::new(),
            save_summary_after: BTreeMap::new(),
            voided_nights: 1,
            ledger_affected: 0,
            gm_grants_affected: 0,
            not_rolled_back: vec![],
        });
        assert!(rres.get("saveVersion").is_some());

        let oc = roundtrip(&OpsConfigEntry {
            value: json!({"enabled": true}),
            version: 2,
            updated_at: 500,
        });
        assert!(oc.get("updatedAt").is_some());

        let put_req = roundtrip(&PutOpsConfigRequest {
            value: json!({"enabled": false}),
            expect_version: 2,
        });
        assert!(put_req.get("expectVersion").is_some());
        roundtrip(&PutOpsConfigResponse { version: 3 });

        let nc = roundtrip(&NameChange {
            id: 1,
            player_id: 7,
            old_name: Some("旧名".into()),
            new_name: "新名".into(),
            source: NameChangeSource::Gm,
            verdict: NameVerdict::Pass,
            operator: Some("admin".into()),
            created_at: 600,
        });
        assert_eq!(nc["source"], "gm");
        assert_eq!(nc["verdict"], "pass");
        assert!(nc.get("playerId").is_some());
        assert!(nc.get("oldName").is_some());
        assert!(nc.get("newName").is_some());

        roundtrip(&ValidateGameplayConfigRequest { text: "{}".into() });
        roundtrip(&ValidateGameplayConfigResponse {
            ok: true,
            hash: Some("h".into()),
            errors: vec![],
        });
        roundtrip(&GmError {
            code: "NOT_FOUND".into(),
            message: "玩家不存在".into(),
        });

        assert_eq!(crate::capability::EVENTS_READ, "events.read");

        let ev_night = roundtrip(&GameEventRecord {
            id: 42,
            player_id: 7,
            kind: "night_settled".into(),
            data: json!({
                "nightId": 9,
                "status": "finished",
                "day": 3,
                "ch": 1,
                "net": 800,
                "bankrupt": false,
            }),
            at: 1_700_000_000_000,
        });
        assert!(ev_night.get("playerId").is_some());
        assert!(ev_night.get("player_id").is_none());
        assert_eq!(ev_night["kind"], "night_settled");
        assert_eq!(ev_night["data"]["nightId"], 9);

        let ev_ad = roundtrip(&GameEventRecord {
            id: 43,
            player_id: 7,
            kind: "ad_claimed".into(),
            data: json!({}),
            at: 1_700_000_001_000,
        });
        assert!(ev_ad.get("playerId").is_some());
        assert_eq!(ev_ad["data"], json!({}));
    }
}
