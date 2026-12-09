//! 公司名变更记录（供中台审核队列拉取）。

use sqlx::PgConnection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameSource {
    Player,
    Gm,
}

impl NameSource {
    pub fn as_str(self) -> &'static str {
        match self {
            NameSource::Player => "player",
            NameSource::Gm => "gm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameVerdict {
    Pass,
    Risky,
    Unchecked,
}

impl NameVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            NameVerdict::Pass => "pass",
            NameVerdict::Risky => "risky",
            NameVerdict::Unchecked => "unchecked",
        }
    }
}

/// 写入一条改名记录。调用方负责在合适的时候开启/提交事务。
pub async fn record_name_change(
    conn: &mut PgConnection,
    player_id: i64,
    old_name: Option<&str>,
    new_name: &str,
    source: NameSource,
    verdict: NameVerdict,
    operator: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO name_changes (player_id, old_name, new_name, source, verdict, operator) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(player_id)
    .bind(old_name)
    .bind(new_name)
    .bind(source.as_str())
    .bind(verdict.as_str())
    .bind(operator)
    .execute(&mut *conn)
    .await?;
    Ok(())
}
