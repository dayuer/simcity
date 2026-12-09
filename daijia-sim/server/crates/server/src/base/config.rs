//! 配置：只从环境变量读取（规格 4.4）。缺必填项或格式不对时启动失败，并说明是哪一项。
//! 首发只有三项必填：DATABASE_URL、ORIGIN、RECOVERY_PEPPER（宿主 App 的票据和回调已删除）。

use std::fmt;
use std::net::SocketAddr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub database_url: String,
    /// 监听地址，默认 127.0.0.1:8080（由 nginx 反代）。
    pub listen: SocketAddr,
    /// Prometheus 指标监听地址，默认 127.0.0.1:9100。
    pub metrics_listen: SocketAddr,
    /// 游戏域名，写请求的 Origin 必须等于它（如 https://example.com）。
    pub origin: String,
    /// 恢复码的 HMAC 密钥（解码后至少 32 字节，只放在主机上，不进库）。
    pub recovery_pepper: Vec<u8>,
    /// 日志过滤，默认 info。
    pub rust_log: String,
    /// 游戏配置目录（GAME_CONFIG_DIR），目录下有 city.jsonc 和 games/daijia.jsonc，缺哪个文件用哪个的
    /// 编译进二进制的默认值。不设就全用默认配置（启动日志会明说）。
    pub game_config_dir: Option<String>,
    /// 小游戏 AppID（WX_APP_ID）。不是机密，缺省为正式小游戏的 AppID。
    pub wx_app_id: String,
    /// 小游戏 AppSecret（WX_APP_SECRET）。只从环境变量读，不设则微信登录接口返回 503。
    pub wx_app_secret: Option<WxSecret>,
    /// 白天命令历史保留天数（CMD_HISTORY_DAYS），默认 30，必须 >= 1。
    pub cmd_history_days: i64,
    /// 业务事件表保留天数（EVENTS_RETENTION_DAYS），默认 90，必须 >= 1。
    pub events_retention_days: i64,
    /// GM 回档允许回退的最大最近夜晚数（GM_RESTORE_MAX_NIGHTS），默认 7，必须 >= 1。
    pub gm_restore_max_nights: i64,
    /// GM 内网监听地址（GM_LISTEN）。必须与 GM_SECRET 成对设置。
    pub gm_listen: Option<SocketAddr>,
    /// GM 接口 HMAC 密钥（GM_SECRET，十六进制，解码后至少 32 字节）。必须与 GM_LISTEN 成对设置。
    pub gm_secret: Option<GmSecret>,
}

/// 缺省的白天命令历史保留天数。
pub const DEFAULT_CMD_HISTORY_DAYS: i64 = 30;
/// 缺省的业务事件保留天数。
pub const DEFAULT_EVENTS_RETENTION_DAYS: i64 = 90;
/// 缺省的 GM 回档最大最近夜晚数。
pub const DEFAULT_GM_RESTORE_MAX_NIGHTS: i64 = 7;

/// 缺省的小游戏 AppID（已写在 apps/minigame/project.config.json 里）。
pub const DEFAULT_WX_APP_ID: &str = "wxc7ae941e5c7e9983";

/// 机密字符串：Debug 输出不含内容，避免配置被打印到日志里时泄露。
#[derive(Clone, PartialEq, Eq)]
pub struct WxSecret(String);

impl WxSecret {
    /// 只在调用微信接口时取值，不要记日志。
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for WxSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WxSecret(<redacted>)")
    }
}

/// GM HMAC 机密密钥：Debug 输出不含内容，避免配置被打印到日志里时泄露。
#[derive(Clone, PartialEq, Eq)]
pub struct GmSecret(Vec<u8>);

impl GmSecret {
    /// 仅用于构建（测试用）。
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// 只在 GM 签名校验时取值，不要记日志。
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for GmSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GmSecret(<redacted>)")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Missing(&'static str),
    Invalid { name: &'static str, reason: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Missing(name) => write!(f, "配置错误：缺少必填项 {name}"),
            ConfigError::Invalid { name, reason } => write!(f, "配置错误：{name} {reason}"),
        }
    }
}

impl std::error::Error for ConfigError {}

const MIN_SECRET_BYTES: usize = 32;

impl Config {
    /// 从环境变量读取。
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// 从任意查找函数读取（测试用）。空字符串视为未设置。
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |k: &str| get(k).filter(|v| !v.trim().is_empty());
        let required = |name: &'static str| get(name).ok_or(ConfigError::Missing(name));

        let database_url = required("DATABASE_URL")?;

        let origin = required("ORIGIN")?;
        if !(origin.starts_with("https://") || origin.starts_with("http://")) || origin.ends_with('/') {
            return Err(ConfigError::Invalid {
                name: "ORIGIN",
                reason: "必须是 http(s)://域名，末尾不能有 /".to_string(),
            });
        }

        let recovery_pepper = parse_hex_secret("RECOVERY_PEPPER", &required("RECOVERY_PEPPER")?)?;

        let listen = parse_addr("LISTEN", get("LISTEN"), "127.0.0.1:8080")?;
        let metrics_listen = parse_addr("METRICS_LISTEN", get("METRICS_LISTEN"), "127.0.0.1:9100")?;

        let wx_app_id = get("WX_APP_ID").unwrap_or_else(|| DEFAULT_WX_APP_ID.to_string());
        let wx_app_secret = get("WX_APP_SECRET").map(WxSecret);
        let cmd_history_days = parse_positive_days("CMD_HISTORY_DAYS", get("CMD_HISTORY_DAYS"), DEFAULT_CMD_HISTORY_DAYS)?;
        let events_retention_days = parse_positive_days(
            "EVENTS_RETENTION_DAYS",
            get("EVENTS_RETENTION_DAYS"),
            DEFAULT_EVENTS_RETENTION_DAYS,
        )?;
        let gm_restore_max_nights = parse_positive_days(
            "GM_RESTORE_MAX_NIGHTS",
            get("GM_RESTORE_MAX_NIGHTS"),
            DEFAULT_GM_RESTORE_MAX_NIGHTS,
        )?;

        let (gm_listen, gm_secret) = match (get("GM_LISTEN"), get("GM_SECRET")) {
            (None, None) => (None, None),
            (Some(_), None) => {
                return Err(ConfigError::Missing(
                    "GM_SECRET（已设置 GM_LISTEN 时必须同时设置 GM_SECRET）",
                ))
            }
            (None, Some(_)) => {
                return Err(ConfigError::Missing(
                    "GM_LISTEN（已设置 GM_SECRET 时必须同时设置 GM_LISTEN）",
                ))
            }
            (Some(addr_raw), Some(secret_raw)) => {
                let addr = parse_addr("GM_LISTEN", Some(addr_raw), "")?;
                let secret = parse_hex_secret("GM_SECRET", &secret_raw)?;
                (Some(addr), Some(GmSecret(secret)))
            }
        };

        Ok(Config {
            database_url,
            listen,
            metrics_listen,
            origin,
            recovery_pepper,
            rust_log: get("RUST_LOG").unwrap_or_else(|| "info".to_string()),
            game_config_dir: get("GAME_CONFIG_DIR"),
            wx_app_id,
            wx_app_secret,
            cmd_history_days,
            events_retention_days,
            gm_restore_max_nights,
            gm_listen,
            gm_secret,
        })
    }
}

fn parse_positive_days(
    name: &'static str,
    value: Option<String>,
    default: i64,
) -> Result<i64, ConfigError> {
    let Some(raw) = value else {
        return Ok(default);
    };
    let days: i64 = raw.trim().parse().map_err(|_| ConfigError::Invalid {
        name,
        reason: format!("必须是正整数：{raw}"),
    })?;
    if days < 1 {
        return Err(ConfigError::Invalid {
            name,
            reason: format!("必须 >= 1，当前为 {days}"),
        });
    }
    Ok(days)
}

fn parse_addr(name: &'static str, value: Option<String>, default: &str) -> Result<SocketAddr, ConfigError> {
    let raw = value.unwrap_or_else(|| default.to_string());
    raw.parse().map_err(|_| ConfigError::Invalid {
        name,
        reason: format!("不是合法的地址：{raw}"),
    })
}

/// 十六进制解码，至少 32 字节（恢复码的 pepper 用）。
fn parse_hex_secret(name: &'static str, raw: &str) -> Result<Vec<u8>, ConfigError> {
    let invalid = |reason: &str| ConfigError::Invalid {
        name,
        reason: reason.to_string(),
    };
    let raw = raw.trim();
    if !raw.len().is_multiple_of(2) || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid("必须是十六进制字符串"));
    }
    let bytes: Vec<u8> = (0..raw.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&raw[i..i + 2], 16).expect("已校验为十六进制"))
        .collect();
    if bytes.len() < MIN_SECRET_BYTES {
        return Err(invalid(&format!(
            "太短：至少 {MIN_SECRET_BYTES} 字节，即 {} 个十六进制字符",
            MIN_SECRET_BYTES * 2
        )));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn base() -> Vec<(&'static str, String)> {
        vec![
            ("DATABASE_URL", "postgres://u:p@127.0.0.1:5440/db".to_string()),
            ("ORIGIN", "https://game.example".to_string()),
            ("RECOVERY_PEPPER", "cd".repeat(32)),
        ]
    }

    fn load(pairs: &[(&str, String)]) -> Result<Config, ConfigError> {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn only_three_variables_are_needed_and_defaults_apply() {
        let cfg = load(&base()).expect("应当成功");
        assert_eq!(cfg.listen.to_string(), "127.0.0.1:8080");
        assert_eq!(cfg.metrics_listen.to_string(), "127.0.0.1:9100");
        assert_eq!(cfg.rust_log, "info");
        assert_eq!(cfg.recovery_pepper.len(), 32);
    }

    #[test]
    fn each_required_field_is_named_when_missing() {
        for name in ["DATABASE_URL", "ORIGIN", "RECOVERY_PEPPER"] {
            let pairs: Vec<_> = base().into_iter().filter(|(k, _)| *k != name).collect();
            assert_eq!(load(&pairs), Err(ConfigError::Missing(name)));
        }
    }

    #[test]
    fn empty_string_counts_as_missing() {
        let mut pairs = base();
        pairs.retain(|(k, _)| *k != "RECOVERY_PEPPER");
        pairs.push(("RECOVERY_PEPPER", "   ".to_string()));
        assert_eq!(load(&pairs), Err(ConfigError::Missing("RECOVERY_PEPPER")));
    }

    #[test]
    fn bad_origin_is_refused() {
        let mut pairs = base();
        pairs.retain(|(k, _)| *k != "ORIGIN");
        pairs.push(("ORIGIN", "https://game.example/".to_string()));
        assert!(matches!(load(&pairs), Err(ConfigError::Invalid { name: "ORIGIN", .. })));
    }

    #[test]
    fn short_recovery_pepper_is_refused_and_named() {
        let mut pairs = base();
        pairs.retain(|(k, _)| *k != "RECOVERY_PEPPER");
        pairs.push(("RECOVERY_PEPPER", "ab".repeat(16)));
        let err = load(&pairs).expect_err("16 字节应当拒绝");
        assert!(matches!(
            err,
            ConfigError::Invalid {
                name: "RECOVERY_PEPPER",
                ..
            }
        ));
        assert!(err.to_string().contains("RECOVERY_PEPPER"));
    }

    #[test]
    fn non_hex_recovery_pepper_is_refused() {
        let mut pairs = base();
        pairs.retain(|(k, _)| *k != "RECOVERY_PEPPER");
        pairs.push(("RECOVERY_PEPPER", "zz".repeat(32)));
        assert!(matches!(
            load(&pairs),
            Err(ConfigError::Invalid {
                name: "RECOVERY_PEPPER",
                ..
            })
        ));
    }

    #[test]
    fn wx_secret_is_optional_and_never_printed() {
        let cfg = load(&base()).expect("应当成功");
        assert_eq!(cfg.wx_app_id, DEFAULT_WX_APP_ID);
        assert!(cfg.wx_app_secret.is_none());

        let mut pairs = base();
        pairs.push(("WX_APP_SECRET", "s3cr3t-value-xyz".to_string()));
        let cfg = load(&pairs).expect("应当成功");
        let secret = cfg.wx_app_secret.clone().expect("已配置");
        assert_eq!(secret.expose(), "s3cr3t-value-xyz");
        assert!(!format!("{cfg:?}").contains("s3cr3t-value-xyz"));
    }

    #[test]
    fn bad_listen_address_is_named() {
        let mut pairs = base();
        pairs.push(("LISTEN", "not-an-address".to_string()));
        assert!(matches!(load(&pairs), Err(ConfigError::Invalid { name: "LISTEN", .. })));
    }

    #[test]
    fn cmd_history_days_defaults_to_30_and_rejects_invalid() {
        let cfg = load(&base()).expect("应当成功");
        assert_eq!(cfg.cmd_history_days, 30);

        let mut pairs = base();
        pairs.push(("CMD_HISTORY_DAYS", "14".to_string()));
        assert_eq!(load(&pairs).expect("应当成功").cmd_history_days, 14);

        for bad in ["0", "-5", "abc"] {
            let mut pairs = base();
            pairs.push(("CMD_HISTORY_DAYS", bad.to_string()));
            let err = load(&pairs).expect_err("非法天数应当拒绝");
            assert!(matches!(
                err,
                ConfigError::Invalid {
                    name: "CMD_HISTORY_DAYS",
                    ..
                }
            ));
            assert!(err.to_string().contains("CMD_HISTORY_DAYS"));
        }
    }

    #[test]
    fn events_retention_days_defaults_to_90_and_rejects_invalid() {
        let cfg = load(&base()).expect("应当成功");
        assert_eq!(cfg.events_retention_days, 90);

        let mut pairs = base();
        pairs.push(("EVENTS_RETENTION_DAYS", "180".to_string()));
        assert_eq!(load(&pairs).expect("应当成功").events_retention_days, 180);

        for bad in ["0", "-5", "abc"] {
            let mut pairs = base();
            pairs.push(("EVENTS_RETENTION_DAYS", bad.to_string()));
            let err = load(&pairs).expect_err("非法天数应当拒绝");
            assert!(matches!(
                err,
                ConfigError::Invalid {
                    name: "EVENTS_RETENTION_DAYS",
                    ..
                }
            ));
            assert!(err.to_string().contains("EVENTS_RETENTION_DAYS"));
        }
    }

    #[test]
    fn gm_config_requires_both_or_neither_and_redacts_secret() {
        let cfg = load(&base()).expect("都不设应当成功");
        assert!(cfg.gm_listen.is_none());
        assert!(cfg.gm_secret.is_none());

        let mut only_listen = base();
        only_listen.push(("GM_LISTEN", "127.0.0.1:8081".to_string()));
        let err = load(&only_listen).expect_err("只设 GM_LISTEN 应失败");
        assert!(err.to_string().contains("GM_SECRET"));

        let mut only_secret = base();
        only_secret.push(("GM_SECRET", "ab".repeat(32)));
        let err = load(&only_secret).expect_err("只设 GM_SECRET 应失败");
        assert!(err.to_string().contains("GM_LISTEN"));

        let mut short_secret = base();
        short_secret.push(("GM_LISTEN", "127.0.0.1:8081".to_string()));
        short_secret.push(("GM_SECRET", "ab".repeat(31)));
        assert!(matches!(
            load(&short_secret),
            Err(ConfigError::Invalid {
                name: "GM_SECRET",
                ..
            })
        ));

        let mut both = base();
        let hex_secret = "ab".repeat(32);
        both.push(("GM_LISTEN", "127.0.0.1:8081".to_string()));
        both.push(("GM_SECRET", hex_secret.clone()));
        let cfg = load(&both).expect("两个都设应当成功");
        assert_eq!(cfg.gm_listen.unwrap().to_string(), "127.0.0.1:8081");
        let secret = cfg.gm_secret.as_ref().expect("gm_secret");
        assert_eq!(secret.expose(), vec![0xab; 32].as_slice());
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains(&hex_secret));
        assert!(!dbg.contains("171, 171"));
        assert!(dbg.contains("GmSecret(<redacted>)"));
    }
}
