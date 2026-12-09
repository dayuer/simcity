//! 运营配置（维护模式、公告、公司名屏蔽词）：库表 `ops_config` 与内存缓存。

use std::sync::RwLock;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};

pub const KEY_MAINTENANCE: &str = "maintenance";
pub const KEY_NOTICE: &str = "notice";
pub const KEY_BLOCKED_WORDS: &str = "blockedWords";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaintenanceConfig {
    pub on: bool,
    pub until: Option<i64>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoticeConfig {
    pub id: Option<String>,
    pub text: String,
    pub until: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlockedWordsConfig {
    pub words: Vec<String>,
}

impl Default for BlockedWordsConfig {
    fn default() -> Self {
        Self {
            words: vec![
                "官方".to_string(),
                "客服".to_string(),
                "管理员".to_string(),
                "admin".to_string(),
                "official".to_string(),
            ],
        }
    }
}

#[derive(Debug, Clone, Default)]
struct OpsConfigData {
    maintenance: MaintenanceConfig,
    notice: NoticeConfig,
    blocked_words: BlockedWordsConfig,
}

#[derive(Debug)]
pub enum SetOpsConfigError {
    UnknownKey(String),
    InvalidValue(String),
    VersionConflict,
    Db(sqlx::Error),
}

impl From<sqlx::Error> for SetOpsConfigError {
    fn from(e: sqlx::Error) -> Self {
        Self::Db(e)
    }
}

/// 进程内运营配置缓存：读走内存锁，写通过 `set` 更新库（带乐观锁版本）并立即刷新缓存。
pub struct OpsConfigCache {
    data: RwLock<OpsConfigData>,
}

impl Default for OpsConfigCache {
    fn default() -> Self {
        Self {
            data: RwLock::new(OpsConfigData::default()),
        }
    }
}

impl OpsConfigCache {
    pub fn maintenance(&self) -> MaintenanceConfig {
        self.data
            .read()
            .expect("ops_config 锁")
            .maintenance
            .clone()
    }

    pub fn notice(&self) -> NoticeConfig {
        self.data.read().expect("ops_config 锁").notice.clone()
    }

    pub fn blocked_words(&self) -> Vec<String> {
        self.data
            .read()
            .expect("ops_config 锁")
            .blocked_words
            .words
            .clone()
    }

    /// 从数据库加载全部运营配置并覆盖内存缓存（启动时和外部改库后调用）。
    pub async fn reload(&self, pool: &PgPool) -> Result<(), sqlx::Error> {
        let rows: Vec<(String, Value)> = sqlx::query_as("SELECT key, value FROM ops_config")
            .fetch_all(pool)
            .await?;
        let mut next = self.data.read().expect("ops_config 锁").clone();
        for (key, value) in rows {
            match key.as_str() {
                KEY_MAINTENANCE => {
                    if let Ok(v) = serde_json::from_value(value) {
                        next.maintenance = v;
                    }
                }
                KEY_NOTICE => {
                    if let Ok(v) = serde_json::from_value(value) {
                        next.notice = v;
                    }
                }
                KEY_BLOCKED_WORDS => {
                    if let Ok(v) = serde_json::from_value(value) {
                        next.blocked_words = v;
                    }
                }
                _ => {}
            }
        }
        *self.data.write().expect("ops_config 锁") = next;
        Ok(())
    }

    /// 读取数据库中的原始配置值和当前版本号。
    pub async fn get(&self, pool: &PgPool, key: &str) -> Result<Option<(Value, i64)>, sqlx::Error> {
        sqlx::query_as("SELECT value, version FROM ops_config WHERE key = $1")
            .bind(key)
            .fetch_optional(pool)
            .await
    }

    /// 按期望版本号更新数据库中的运营配置，并立即刷新内存缓存。版本不符返回 `VersionConflict`。
    pub async fn set(
        &self,
        pool: &PgPool,
        key: &str,
        value: Value,
        expect_version: i64,
    ) -> Result<i64, SetOpsConfigError> {
        let mut conn = pool.acquire().await?;
        let parsed = Self::validate_and_update(&mut conn, key, value, expect_version).await?;
        let new_version = parsed.version();
        self.apply_parsed(parsed);
        Ok(new_version)
    }

    /// 在已有事务/连接中校验并更新 `ops_config`，返回待应用到内存缓存的值；调用方在事务提交后调用 `apply_parsed`。
    pub async fn validate_and_update(
        conn: &mut PgConnection,
        key: &str,
        value: Value,
        expect_version: i64,
    ) -> Result<ValidatedOpsConfig, SetOpsConfigError> {
        let kind = match key {
            KEY_MAINTENANCE => ValidatedKind::Maintenance(
                serde_json::from_value(value.clone())
                    .map_err(|e| SetOpsConfigError::InvalidValue(e.to_string()))?,
            ),
            KEY_NOTICE => ValidatedKind::Notice(
                serde_json::from_value(value.clone())
                    .map_err(|e| SetOpsConfigError::InvalidValue(e.to_string()))?,
            ),
            KEY_BLOCKED_WORDS => ValidatedKind::BlockedWords(
                serde_json::from_value(value.clone())
                    .map_err(|e| SetOpsConfigError::InvalidValue(e.to_string()))?,
            ),
            other => return Err(SetOpsConfigError::UnknownKey(other.to_string())),
        };

        let new_version: Option<i64> = sqlx::query_scalar(
            "UPDATE ops_config SET value = $2, version = version + 1, updated_at = now() \
             WHERE key = $1 AND version = $3 RETURNING version",
        )
        .bind(key)
        .bind(&value)
        .bind(expect_version)
        .fetch_optional(conn)
        .await?;

        let Some(new_version) = new_version else {
            return Err(SetOpsConfigError::VersionConflict);
        };

        Ok(ValidatedOpsConfig {
            kind,
            version: new_version,
        })
    }

    pub fn apply_parsed(&self, validated: ValidatedOpsConfig) {
        let mut guard = self.data.write().expect("ops_config 锁");
        match validated.kind {
            ValidatedKind::Maintenance(v) => guard.maintenance = v,
            ValidatedKind::Notice(v) => guard.notice = v,
            ValidatedKind::BlockedWords(v) => guard.blocked_words = v,
        }
    }
}

pub enum ValidatedKind {
    Maintenance(MaintenanceConfig),
    Notice(NoticeConfig),
    BlockedWords(BlockedWordsConfig),
}

pub struct ValidatedOpsConfig {
    kind: ValidatedKind,
    version: i64,
}

impl ValidatedOpsConfig {
    pub fn version(&self) -> i64 {
        self.version
    }
}
