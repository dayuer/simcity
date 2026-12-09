//! 运行期配置加载与校验：仅从环境变量及 `OPS_CONFIG` 指定的 TOML 读取。

use std::collections::BTreeMap;
use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

use serde::Deserialize;

/// 默认监听地址。
pub const DEFAULT_LISTEN: &str = "127.0.0.1:8090";
/// 默认归档根目录（容器内挂载路径）。
pub const DEFAULT_ARTIFACTS_DIR: &str = "/data/artifacts";
/// 默认回放结果根目录（容器内挂载路径）。
pub const DEFAULT_REPLAYS_DIR: &str = "/data/replays";
/// 默认 GitHub API 地址。
pub const DEFAULT_GITHUB_API_BASE: &str = "https://api.github.com";
/// 默认 Prometheus 地址（ops-net 内部服务名）。
pub const DEFAULT_PROMETHEUS_URL: &str = "http://ops-prometheus:9090";
/// 游戏 GM 密钥最小字节数。
pub const MIN_GM_SECRET_LEN: usize = ops_protocol::MIN_SECRET_LEN;

/// 脱敏字节密钥：Debug 输出时不泄露真实内容。
#[derive(Clone, PartialEq, Eq)]
pub struct SecretBytes(Vec<u8>);

impl SecretBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// TOML 配置文件中的游戏定义。
#[derive(Debug, Clone, Deserialize)]
pub struct GameFileConfig {
    pub name: String,
    pub gm_base_url: String,
    #[serde(default)]
    pub prometheus_job: Option<String>,
}

/// TOML 配置文件中的 Prometheus 配置。
#[derive(Debug, Clone, Deserialize)]
pub struct PrometheusFileConfig {
    pub url: String,
}

/// `ops-hub.toml` 文件结构。
#[derive(Debug, Clone, Deserialize)]
struct FileConfig {
    #[serde(default)]
    grant_caps: BTreeMap<String, i64>,
    #[serde(default)]
    confirm_words: BTreeMap<String, String>,
    #[serde(default)]
    prometheus: Option<PrometheusFileConfig>,
    #[serde(default)]
    games: BTreeMap<String, GameFileConfig>,
}

/// 合并密钥后的游戏运行配置。
#[derive(Debug, Clone)]
pub struct GameRuntimeConfig {
    pub id: String,
    pub name: String,
    pub gm_base_url: String,
    pub prometheus_job: Option<String>,
    pub secret: SecretBytes,
}

/// `ops-hub serve` 完整运行配置。
#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub listen: SocketAddr,
    pub static_dir: Option<PathBuf>,
    pub prometheus_url: String,
    pub grant_caps: BTreeMap<String, i64>,
    pub confirm_words: BTreeMap<String, String>,
    pub games: BTreeMap<String, GameRuntimeConfig>,
}

/// 配置加载错误（包含明确缺失或非法的变量名）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// 仅读取并校验 `DATABASE_URL`（供 `admin create` 等子命令使用）。
pub fn database_url_from_env() -> Result<String, ConfigError> {
    required_env(&|k| std::env::var(k).ok(), "DATABASE_URL")
}

/// 读取归档根目录（优先 `ARTIFACTS_DIR`，默认 `/data/artifacts`）。
pub fn artifacts_dir_from_env() -> PathBuf {
    std::env::var("ARTIFACTS_DIR")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_ARTIFACTS_DIR))
}

/// 读取回放结果根目录（优先 `REPLAYS_DIR`，默认 `/data/replays`）。
pub fn replays_dir_from_env() -> PathBuf {
    std::env::var("REPLAYS_DIR")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_REPLAYS_DIR))
}

/// 读取 GitHub 访问令牌（来自 `GITHUB_TOKEN`，未配置或为空时返回 `None`）。
pub fn github_token_from_env() -> Option<String> {
    std::env::var("GITHUB_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 读取 GitHub API 基础地址（优先 `GITHUB_API_BASE`，默认 `https://api.github.com`）。
pub fn github_api_base_from_env() -> String {
    std::env::var("GITHUB_API_BASE")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_GITHUB_API_BASE.to_string())
}

fn required_env<F>(get_env: &F, name: &str) -> Result<String, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    match get_env(name) {
        Some(v) if !v.trim().is_empty() => Ok(v),
        _ => Err(ConfigError(format!("缺少必填环境变量 {name}"))),
    }
}

impl Config {
    /// 从当前进程环境变量与 TOML 配置文件加载配置。
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_with(|k| std::env::var(k).ok())
    }

    /// 可注入环境变量读取函数，便于单元测试覆盖。
    pub fn from_env_with<F>(get_env: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let database_url = required_env(&get_env, "DATABASE_URL")?;

        let listen_raw = get_env("LISTEN")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_LISTEN.to_string());
        let listen: SocketAddr = listen_raw
            .parse()
            .map_err(|e| ConfigError(format!("LISTEN 格式非法 ({listen_raw}): {e}")))?;

        let static_dir = get_env("STATIC_DIR")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let ops_config_path = required_env(&get_env, "OPS_CONFIG")?;
        let toml_text = std::fs::read_to_string(&ops_config_path).map_err(|e| {
            ConfigError(format!(
                "无法读取 OPS_CONFIG 指向的文件 {ops_config_path}: {e}"
            ))
        })?;
        let file_cfg: FileConfig = toml::from_str(&toml_text).map_err(|e| {
            ConfigError(format!("解析 OPS_CONFIG 文件 {ops_config_path} 失败: {e}"))
        })?;

        let mut games = BTreeMap::new();
        for (id, g) in file_cfg.games {
            if g.gm_base_url.trim().is_empty() {
                return Err(ConfigError(format!("游戏 {id} 的 gm_base_url 不能为空")));
            }
            let secret_env = format!("GM_SECRET_{}", id.to_ascii_uppercase());
            let hex_secret = required_env(&get_env, &secret_env)?;
            let raw_secret = hex::decode(hex_secret.trim()).map_err(|e| {
                ConfigError(format!(
                    "环境变量 {secret_env} 不是合法的十六进制字符串: {e}"
                ))
            })?;
            if raw_secret.len() < MIN_GM_SECRET_LEN {
                return Err(ConfigError(format!(
                    "环境变量 {secret_env} 解码后长度不足 {MIN_GM_SECRET_LEN} 字节"
                )));
            }
            let prometheus_job = match g.prometheus_job {
                Some(raw) => {
                    let trimmed = raw.trim().to_string();
                    if trimmed.is_empty() {
                        None
                    } else if trimmed
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
                    {
                        Some(trimmed)
                    } else {
                        return Err(ConfigError(format!(
                            "游戏 {id} 的 prometheus_job 包含非法字符: {trimmed}"
                        )));
                    }
                }
                None => None,
            };
            games.insert(
                id.clone(),
                GameRuntimeConfig {
                    id,
                    name: g.name,
                    gm_base_url: g.gm_base_url.trim_end_matches('/').to_string(),
                    prometheus_job,
                    secret: SecretBytes::new(raw_secret),
                },
            );
        }

        let prometheus_url = match file_cfg.prometheus {
            Some(p) => {
                let trimmed = p.url.trim().trim_end_matches('/').to_string();
                if trimmed.is_empty() {
                    return Err(ConfigError("prometheus.url 不能为空".into()));
                }
                trimmed
            }
            None => DEFAULT_PROMETHEUS_URL.to_string(),
        };

        Ok(Self {
            database_url,
            listen,
            static_dir,
            prometheus_url,
            grant_caps: file_cfg.grant_caps,
            confirm_words: file_cfg.confirm_words,
            games,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::io::Write;

    use super::*;

    fn write_temp_toml(content: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("ops-hub-test-{}.toml", uuid::Uuid::new_v4()));
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        path
    }

    #[test]
    fn missing_database_url_reports_var_name() {
        let env = HashMap::from([("OPS_CONFIG", "/tmp/none.toml".to_string())]);
        let err = Config::from_env_with(|k| env.get(k).cloned()).unwrap_err();
        assert!(err.0.contains("DATABASE_URL"), "实际错误: {err}");
    }

    #[test]
    fn missing_ops_config_reports_var_name() {
        let env = HashMap::from([(
            "DATABASE_URL",
            "postgres://postgres@127.0.0.1:5432/postgres".to_string(),
        )]);
        let err = Config::from_env_with(|k| env.get(k).cloned()).unwrap_err();
        assert!(err.0.contains("OPS_CONFIG"), "实际错误: {err}");
    }

    #[test]
    fn missing_or_short_gm_secret_reports_var_name() {
        let toml_path = write_temp_toml(
            r#"
[grant_caps]
cash = 50000
charges = 8
tokens = 5

[confirm_words]
maintenance = "维护"

[games.daijia]
name = "超级代驾"
gm_base_url = "http://sim-server:8081"
"#,
        );

        let base_env = HashMap::from([
            (
                "DATABASE_URL",
                "postgres://postgres@127.0.0.1:5432/postgres".to_string(),
            ),
            ("OPS_CONFIG", toml_path.to_string_lossy().into_owned()),
        ]);

        let err_missing = Config::from_env_with(|k| base_env.get(k).cloned()).unwrap_err();
        assert!(
            err_missing.0.contains("GM_SECRET_DAIJIA"),
            "实际错误: {err_missing}"
        );

        let mut short_env = base_env.clone();
        short_env.insert("GM_SECRET_DAIJIA", "00112233".to_string());
        let err_short = Config::from_env_with(|k| short_env.get(k).cloned()).unwrap_err();
        assert!(
            err_short.0.contains("GM_SECRET_DAIJIA"),
            "实际错误: {err_short}"
        );

        let mut valid_env = base_env;
        valid_env.insert("GM_SECRET_DAIJIA", "ab".repeat(32));
        let cfg = Config::from_env_with(|k| valid_env.get(k).cloned()).expect("合法配置应成功");
        assert_eq!(cfg.listen, "127.0.0.1:8090".parse::<SocketAddr>().unwrap());
        assert_eq!(cfg.prometheus_url, DEFAULT_PROMETHEUS_URL);
        assert_eq!(cfg.grant_caps.get("cash"), Some(&50_000));
        assert_eq!(
            cfg.confirm_words.get("maintenance").map(String::as_str),
            Some("维护")
        );
        assert_eq!(cfg.games["daijia"].name, "超级代驾");
        assert_eq!(cfg.games["daijia"].secret.as_bytes().len(), 32);

        let _ = std::fs::remove_file(toml_path);
    }

    #[test]
    fn prometheus_url_loaded_and_trimmed_from_toml() {
        let toml_path = write_temp_toml(
            r#"
[prometheus]
url = "http://127.0.0.1:19090/"
"#,
        );
        let env = HashMap::from([
            (
                "DATABASE_URL",
                "postgres://postgres@127.0.0.1:5432/postgres".to_string(),
            ),
            ("OPS_CONFIG", toml_path.to_string_lossy().into_owned()),
        ]);
        let cfg = Config::from_env_with(|k| env.get(k).cloned()).expect("含 prometheus 配置应成功");
        assert_eq!(cfg.prometheus_url, "http://127.0.0.1:19090");
        let _ = std::fs::remove_file(toml_path);
    }

    #[test]
    fn prometheus_job_loaded_and_validated() {
        let valid_toml = write_temp_toml(
            r#"
[games.daijia]
name = "超级代驾"
gm_base_url = "http://sim-server:8081"
prometheus_job = " sim-prod_1.0 "
"#,
        );
        let env = HashMap::from([
            (
                "DATABASE_URL",
                "postgres://postgres@127.0.0.1:5432/postgres".to_string(),
            ),
            ("OPS_CONFIG", valid_toml.to_string_lossy().into_owned()),
            ("GM_SECRET_DAIJIA", "ab".repeat(32)),
        ]);
        let cfg =
            Config::from_env_with(|k| env.get(k).cloned()).expect("合法 prometheus_job 应成功");
        assert_eq!(
            cfg.games["daijia"].prometheus_job.as_deref(),
            Some("sim-prod_1.0")
        );
        let _ = std::fs::remove_file(valid_toml);

        let bad_toml = write_temp_toml(
            r#"
[games.daijia]
name = "超级代驾"
gm_base_url = "http://sim-server:8081"
prometheus_job = "sim\"bad"
"#,
        );
        let bad_env = HashMap::from([
            (
                "DATABASE_URL",
                "postgres://postgres@127.0.0.1:5432/postgres".to_string(),
            ),
            ("OPS_CONFIG", bad_toml.to_string_lossy().into_owned()),
            ("GM_SECRET_DAIJIA", "ab".repeat(32)),
        ]);
        let err = Config::from_env_with(|k| bad_env.get(k).cloned()).unwrap_err();
        assert!(err.0.contains("prometheus_job"), "实际错误: {err}");
        let _ = std::fs::remove_file(bad_toml);
    }
}
