//! 剧本配置：启动时装进 sim，并通过 `GET /api/daijia/config` 发给浏览器。
//!
//! 配置来源（`GAME_CONFIG_DIR` 环境变量，指向一个目录）：
//! - 设了：读目录下的 `city.jsonc` 和 `games/daijia.jsonc`，缺哪个文件用哪个的默认值；
//!   文件存在但内容不合法（JSON 错、字段名拼错、类型不对、数值越界）都会让启动失败并说明
//!   哪一项——不会悄悄改用默认配置；
//! - 没设：用编译进 sim 的默认配置（`config/city.jsonc` + `config/games/daijia.jsonc`），
//!   启动日志会明说用了默认值和哈希。
//!
//! 必须在第一次用 sim 之前调用 [`init`]。

use axum::http::header;
use axum::response::IntoResponse;

/// 读配置并装进 sim，返回 (来源说明, 合成配置哈希)。
/// `dir` 是 `GAME_CONFIG_DIR` 指向的目录；`None` 全用默认值。
pub fn init(dir: Option<&str>) -> Result<(String, String), String> {
    let read = |dir: &str, rel: &str| -> Result<Option<String>, String> {
        match std::fs::read_to_string(std::path::Path::new(dir).join(rel)) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("配置读取失败：GAME_CONFIG_DIR={dir}：{rel}：{e}")),
        }
    };
    let (city, game, source) = match dir {
        Some(d) => (read(d, "city.jsonc")?, read(d, "games/daijia.jsonc")?, d.to_string()),
        None => (None, None, "内置默认配置（未设置 GAME_CONFIG_DIR）".to_string()),
    };
    let hash = daijia::config::install_all(city.as_deref(), game.as_deref())?;
    Ok((source, hash))
}

/// `GET /api/daijia/config`：两份配置（合并默认值之后）和它们的哈希。
/// `hash` 是对外的合成哈希（fnv1a64(city.hash + ":" + game.hash)），开局校验用的就是它。
/// 浏览器端的 sim 装上这两份后比对哈希，对不上就拒绝运行。
pub async fn get_config() -> impl IntoResponse {
    let body = format!(
        "{{\"simVersion\":{},\"hash\":\"{}\",\"city\":{{\"hash\":\"{}\",\"config\":{}}},\"game\":{{\"hash\":\"{}\",\"config\":{}}}}}",
        daijia::SIM_VERSION,
        daijia::config::config_hash(),
        city::config::config_hash(),
        city::config::config_canonical_json(),
        daijia::config::game_config_hash(),
        daijia::config::config_canonical_json()
    );
    ([(header::CONTENT_TYPE, "application/json"), (header::CACHE_CONTROL, "no-store")], body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_dir_file_is_a_clear_error_not_a_silent_default() {
        // 目录不存在：全用默认值，能装上（缺哪个文件用哪个的默认配置）
        let (source, _) = init(Some("/nonexistent/game-config-dir")).unwrap();
        assert!(source.contains("/nonexistent/game-config-dir"), "{source}");
        // 文件读不了（存在但是目录）才是错，错误信息带上变量名和路径
        let dir = std::env::temp_dir().join(format!("gp-dir-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("city.jsonc")).unwrap();
        let e = init(dir.to_str()).unwrap_err();
        assert!(e.contains("GAME_CONFIG_DIR") && e.contains("city.jsonc"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_game_file_is_rejected_with_the_file_name() {
        let dir = std::env::temp_dir().join(format!("gp-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("games");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("daijia.jsonc"), r#"{ "accident": { "trip_base_p": 7 } }"#).unwrap();
        let e = init(dir.to_str()).unwrap_err();
        assert!(e.contains("daijia.jsonc") && e.contains("accident.trip_base_p"), "{e}");
        let typo = dir.join("games").join("typo.jsonc");
        std::fs::write(&typo, r#"{ "alliance": { "alliance_fe": 1 } }"#).unwrap();
        std::fs::remove_file(bad.join("daijia.jsonc")).unwrap();
        std::fs::rename(&typo, bad.join("daijia.jsonc")).unwrap();
        let e = init(dir.to_str()).unwrap_err();
        assert!(e.contains("alliance_fe"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn endpoint_serves_both_configs_with_matching_hashes() {
        use axum::body::to_bytes;
        let resp = get_config().await.into_response();
        let body = to_bytes(resp.into_body(), 1 << 20).await.unwrap();
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["simVersion"], daijia::SIM_VERSION);
        assert_eq!(v["city"]["hash"], city::config::config_hash());
        assert_eq!(v["game"]["hash"], daijia::config::game_config_hash());
        // 合成哈希 = fnv1a64(city.hash + ":" + game.hash)
        let expect = format!(
            "{:016x}",
            simcore::hash::fnv1a64(format!("{}:{}", v["city"]["hash"].as_str().unwrap(), v["game"]["hash"].as_str().unwrap()).as_bytes())
        );
        assert_eq!(v["hash"], expect);
        assert_eq!(v["hash"], daijia::config::config_hash());
        assert_eq!(v["game"]["config"]["alliance"]["alliance_fee"], daijia::config::cfg().alliance.alliance_fee);
        assert_eq!(v["city"]["config"]["roads"]["level_cost"], serde_json::json!([10, 13, 17, 25]));
        // 浏览器端拿这两份 config 装进去，哈希必须一样
        let city_json = v["city"]["config"].to_string();
        let game_json = v["game"]["config"].to_string();
        let h = daijia::config::install_all(Some(city_json.as_str()), Some(game_json.as_str())).unwrap();
        assert_eq!(h, daijia::config::config_hash());
    }
}
