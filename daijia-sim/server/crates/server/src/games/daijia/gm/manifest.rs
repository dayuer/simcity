//! `GET /gm/v1/manifest`：返回游戏能力清单。

use std::collections::BTreeMap;

use axum::Json;
use ops_protocol::{
    capability, ChapterInfo, GameInfo, GameplayConfigSpec, GrantKind, Manifest, OpsConfigSpec,
    SummaryField, SummaryFieldType, PROTOCOL_VERSION,
};
use schemars::schema_for;
use daijia::config::config_hash;
use daijia::SIM_VERSION;

use crate::base::ops_config::{
    BlockedWordsConfig, MaintenanceConfig, NoticeConfig, KEY_BLOCKED_WORDS, KEY_MAINTENANCE,
    KEY_NOTICE,
};

use crate::base::gm::GmErrorResp;

fn to_schema_value<T: schemars::JsonSchema>() -> Result<serde_json::Value, GmErrorResp> {
    serde_json::to_value(schema_for!(T)).map_err(GmErrorResp::internal)
}

pub async fn get() -> Result<Json<Manifest>, GmErrorResp> {
    let mut ops_config = BTreeMap::new();
    ops_config.insert(
        KEY_MAINTENANCE.to_string(),
        OpsConfigSpec {
            schema: to_schema_value::<MaintenanceConfig>()?,
        },
    );
    ops_config.insert(
        KEY_NOTICE.to_string(),
        OpsConfigSpec {
            schema: to_schema_value::<NoticeConfig>()?,
        },
    );
    ops_config.insert(
        KEY_BLOCKED_WORDS.to_string(),
        OpsConfigSpec {
            schema: to_schema_value::<BlockedWordsConfig>()?,
        },
    );

    Ok(Json(Manifest {
        protocol: PROTOCOL_VERSION,
        game: GameInfo {
            id: "daijia".to_string(),
            name: "超级代驾".to_string(),
            build: env!("GIT_SHA").to_string(),
            sim_version: SIM_VERSION,
            config_hash: config_hash().to_string(),
        },
        capabilities: vec![
            capability::PLAYER_SEARCH.to_string(),
            capability::PLAYER_BAN.to_string(),
            capability::PLAYER_GRANT.to_string(),
            capability::PLAYER_RENAME.to_string(),
            capability::PLAYER_RESTORE_SNAPSHOT.to_string(),
            capability::NIGHT_READ.to_string(),
            capability::OPS_CONFIG.to_string(),
            capability::MODERATION_NAMES.to_string(),
            capability::GAMEPLAY_CONFIG_VALIDATE.to_string(),
            capability::EVENTS_READ.to_string(),
        ],
        player_summary: vec![
            SummaryField {
                key: "companyName".to_string(),
                label: "公司名".to_string(),
                field_type: SummaryFieldType::Text,
            },
            SummaryField {
                key: "day".to_string(),
                label: "天数".to_string(),
                field_type: SummaryFieldType::Int,
            },
            SummaryField {
                key: "chapter".to_string(),
                label: "章节".to_string(),
                field_type: SummaryFieldType::Int,
            },
            SummaryField {
                key: "cash".to_string(),
                label: "现金".to_string(),
                field_type: SummaryFieldType::Money,
            },
            SummaryField {
                key: "district".to_string(),
                label: "片区".to_string(),
                field_type: SummaryFieldType::Text,
            },
        ],
        grants: vec![
            GrantKind {
                kind: "cash".to_string(),
                label: "现金".to_string(),
                unit: "元".to_string(),
            },
            GrantKind {
                kind: "charges".to_string(),
                label: "夜晚储备".to_string(),
                unit: "晚".to_string(),
            },
            GrantKind {
                kind: "tokens".to_string(),
                label: "出车令".to_string(),
                unit: "张".to_string(),
            },
        ],
        ops_config,
        gameplay_config: Some(GameplayConfigSpec {
            repo: "dayuer/sim-daijia".to_string(),
            // 剧本数值在 config/games/daijia.jsonc；城市事实在 config/city.jsonc（不进 GM 校验，协议里只有一份 schema）
            path: "config/games/daijia.jsonc".to_string(),
            schema: daijia::config::json_schema(),
        }),
        chapters: daijia::config::cfg()
            .chapters
            .list
            .iter()
            .enumerate()
            .map(|(i, c)| ChapterInfo {
                n: i as u32 + 1,
                title: c.n.clone(),
            })
            .collect(),
    }))
}
