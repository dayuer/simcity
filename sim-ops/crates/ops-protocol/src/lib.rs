//! 运营中台与游戏服务共用的 GM 协议 v1。
//!
//! 本 crate 不依赖任何 Web 框架（如 axum），供游戏服务端与运营中台共同引用。

pub mod capability;
pub mod sign;
pub mod types;

/// GM 协议版本号。
pub const PROTOCOL_VERSION: u32 = 1;
/// GM 接口路径前缀。
pub const GM_PREFIX: &str = "/gm/v1";

/// 游戏编号请求头（如 `daijia`）。
pub const HEADER_GAME: &str = "X-Ops-Game";
/// 操作人编号请求头（管理员用户名）。
pub const HEADER_OPERATOR: &str = "X-Ops-Operator";
/// 请求幂等键请求头（UUID）。
pub const HEADER_REQUEST_ID: &str = "X-Ops-Request-Id";
/// 请求时间戳请求头（Unix 毫秒）。
pub const HEADER_TIMESTAMP: &str = "X-Ops-Timestamp";
/// HMAC-SHA256 签名请求头（小写十六进制）。
pub const HEADER_SIGNATURE: &str = "X-Ops-Signature";

/// 签名密钥最小字节数。
pub const MIN_SECRET_LEN: usize = 32;
/// 验签允许的最大时间偏差（毫秒）。
pub const MAX_TIMESTAMP_SKEW_MS: i64 = 60_000;

pub use sign::{sign, verify, SignError, VerifyError};
pub use types::*;
