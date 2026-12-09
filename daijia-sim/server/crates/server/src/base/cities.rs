//! 城市列表（规格 3.1、5.1）：建号时只能从这里选，服务器只接受列表里的编码。
//! 编码是固定的英文标识，显示名是给玩家看的中文名；两者不能混用（显示名不是编码）。
//! 规格只定义了江城一座城市，所以列表里只有一项；以后加城市只改这里。
//! 前端通过 `GET /api/cities` 拿到列表（公开接口，建号前就要用）。

use axum::Json;
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct City {
    pub code: &'static str,
    pub name: &'static str,
}

/// 首发的城市列表。
pub const CITIES: &[City] = &[City {
    code: "jiangcheng",
    name: "江城",
}];

/// 新建玩家没有指定城市时用的编码（管理员路径等）。
pub const DEFAULT_CODE: &str = "jiangcheng";

/// `GET /api/cities`：城市列表（编码 + 显示名），公开接口。
pub async fn list() -> Json<&'static [City]> {
    Json(CITIES)
}

/// 按编码查找城市；只做精确匹配，不去空格、不忽略大小写。
pub fn lookup(code: &str) -> Option<&'static City> {
    CITIES.iter().find(|c| c.code == code)
}

/// 显示名：编码不在列表里时（只可能是旧数据）退回编码本身。
pub fn name_of(code: &str) -> &str {
    lookup(code).map_or(code, |c| c.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_is_exact() {
        assert_eq!(lookup("jiangcheng").map(|c| c.name), Some("江城"));
        assert!(lookup("江城").is_none(), "显示名不是编码");
        assert!(lookup("Jiangcheng").is_none());
        assert!(lookup(" jiangcheng").is_none());
        assert!(lookup("").is_none());
    }

    #[test]
    fn default_is_on_the_list() {
        assert!(lookup(DEFAULT_CODE).is_some());
    }
}
