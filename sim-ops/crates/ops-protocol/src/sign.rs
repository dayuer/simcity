//! GM 协议 v1 请求签名与验签（HMAC-SHA256）。

use std::fmt;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::{MAX_TIMESTAMP_SKEW_MS, MIN_SECRET_LEN};

type HmacSha256 = Hmac<Sha256>;

/// 签名错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignError {
    /// 密钥长度不足 32 字节。
    WeakSecret,
}

impl fmt::Display for SignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WeakSecret => write!(f, "签名密钥长度不足 {MIN_SECRET_LEN} 字节"),
        }
    }
}

impl std::error::Error for SignError {}

/// 验签错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    /// 密钥长度不足 32 字节。
    WeakSecret,
    /// 请求时间戳与当前时间偏差超过允许范围（60 秒）。
    Expired,
    /// 签名格式非法或与期望值不匹配。
    BadSignature,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WeakSecret => write!(f, "验签密钥长度不足 {MIN_SECRET_LEN} 字节"),
            Self::Expired => write!(
                f,
                "请求时间戳已过期（偏差超过 {MAX_TIMESTAMP_SKEW_MS} 毫秒）"
            ),
            Self::BadSignature => write!(f, "请求签名不匹配"),
        }
    }
}

impl std::error::Error for VerifyError {}

/// 构造待签名的规范字符串。
fn canonical_payload(
    method: &str,
    path_and_query: &str,
    timestamp_ms: i64,
    request_id: &str,
    body: &[u8],
) -> String {
    let body_hash = hex::encode(Sha256::digest(body));
    format!("{method}\n{path_and_query}\n{timestamp_ms}\n{request_id}\n{body_hash}")
}

/// 对 GM HTTP 请求计算 HMAC-SHA256 签名（返回小写十六进制字符串）。
///
/// GET 等无请求体的请求应传入空切片 `b""`。
pub fn sign(
    secret: &[u8],
    method: &str,
    path_and_query: &str,
    timestamp_ms: i64,
    request_id: &str,
    body: &[u8],
) -> Result<String, SignError> {
    if secret.len() < MIN_SECRET_LEN {
        return Err(SignError::WeakSecret);
    }
    let payload = canonical_payload(method, path_and_query, timestamp_ms, request_id, body);
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| SignError::WeakSecret)?;
    mac.update(payload.as_bytes());
    Ok(hex::encode(mac.finalize().into_bytes()))
}

/// 校验 GM HTTP 请求签名与时间戳（使用常量时间比较）。
#[allow(clippy::too_many_arguments)]
pub fn verify(
    secret: &[u8],
    method: &str,
    path_and_query: &str,
    timestamp_ms: i64,
    request_id: &str,
    body: &[u8],
    signature: &str,
    now_ms: i64,
) -> Result<(), VerifyError> {
    if secret.len() < MIN_SECRET_LEN {
        return Err(VerifyError::WeakSecret);
    }
    let skew = (now_ms as i128 - timestamp_ms as i128).abs();
    if skew > MAX_TIMESTAMP_SKEW_MS as i128 {
        return Err(VerifyError::Expired);
    }
    let sig_bytes = hex::decode(signature).map_err(|_| VerifyError::BadSignature)?;
    let payload = canonical_payload(method, path_and_query, timestamp_ms, request_id, body);
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| VerifyError::WeakSecret)?;
    mac.update(payload.as_bytes());
    mac.verify_slice(&sig_bytes)
        .map_err(|_| VerifyError::BadSignature)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";

    #[test]
    fn sign_and_verify_roundtrip() {
        let now = 1_700_000_000_000;
        let req_id = "550e8400-e29b-41d4-a716-446655440000";
        let body = br#"{"reason":"test"}"#;

        let sig = sign(
            TEST_SECRET,
            "POST",
            "/gm/v1/players/42/ban?dry=0",
            now,
            req_id,
            body,
        )
        .expect("sign 应成功");

        assert!(verify(
            TEST_SECRET,
            "POST",
            "/gm/v1/players/42/ban?dry=0",
            now,
            req_id,
            body,
            &sig,
            now,
        )
        .is_ok());

        // GET 请求空 body 及时间边界 ±60_000ms 也应通过
        let get_sig = sign(TEST_SECRET, "GET", "/gm/v1/manifest", now, req_id, b"").unwrap();
        assert!(verify(
            TEST_SECRET,
            "GET",
            "/gm/v1/manifest",
            now,
            req_id,
            b"",
            &get_sig,
            now + MAX_TIMESTAMP_SKEW_MS,
        )
        .is_ok());
        assert!(verify(
            TEST_SECRET,
            "GET",
            "/gm/v1/manifest",
            now,
            req_id,
            b"",
            &get_sig,
            now - MAX_TIMESTAMP_SKEW_MS,
        )
        .is_ok());
    }

    #[test]
    fn verify_rejects_any_tampered_field() {
        let now = 1_700_000_000_000;
        let req_id = "550e8400-e29b-41d4-a716-446655440000";
        let path = "/gm/v1/players/42/ban?x=1";
        let body = br#"{"reason":"spam"}"#;
        let sig = sign(TEST_SECRET, "POST", path, now, req_id, body).unwrap();

        assert_eq!(
            verify(TEST_SECRET, "PUT", path, now, req_id, body, &sig, now,),
            Err(VerifyError::BadSignature)
        );
        assert_eq!(
            verify(
                TEST_SECRET,
                "POST",
                "/gm/v1/players/43/ban?x=1",
                now,
                req_id,
                body,
                &sig,
                now,
            ),
            Err(VerifyError::BadSignature)
        );
        assert_eq!(
            verify(TEST_SECRET, "POST", path, now + 1, req_id, body, &sig, now,),
            Err(VerifyError::BadSignature)
        );
        assert_eq!(
            verify(
                TEST_SECRET,
                "POST",
                path,
                now,
                "550e8400-e29b-41d4-a716-446655440001",
                body,
                &sig,
                now,
            ),
            Err(VerifyError::BadSignature)
        );
        assert_eq!(
            verify(
                TEST_SECRET,
                "POST",
                path,
                now,
                req_id,
                br#"{"reason":"other"}"#,
                &sig,
                now,
            ),
            Err(VerifyError::BadSignature)
        );
        // 篡改签名本身或传入非十六进制字符
        let mut bad_sig = sig.clone();
        let replacement = if bad_sig.starts_with('0') { '1' } else { '0' };
        bad_sig.replace_range(0..1, &replacement.to_string());
        assert_eq!(
            verify(TEST_SECRET, "POST", path, now, req_id, body, &bad_sig, now),
            Err(VerifyError::BadSignature)
        );
        assert_eq!(
            verify(
                TEST_SECRET,
                "POST",
                path,
                now,
                req_id,
                body,
                "not-hex!",
                now
            ),
            Err(VerifyError::BadSignature)
        );
    }

    #[test]
    fn verify_rejects_expired_timestamp() {
        let ts = 1_700_000_000_000;
        let req_id = "550e8400-e29b-41d4-a716-446655440000";
        let sig = sign(TEST_SECRET, "GET", "/gm/v1/manifest", ts, req_id, b"").unwrap();

        assert_eq!(
            verify(
                TEST_SECRET,
                "GET",
                "/gm/v1/manifest",
                ts,
                req_id,
                b"",
                &sig,
                ts + MAX_TIMESTAMP_SKEW_MS + 1,
            ),
            Err(VerifyError::Expired)
        );
        assert_eq!(
            verify(
                TEST_SECRET,
                "GET",
                "/gm/v1/manifest",
                ts,
                req_id,
                b"",
                &sig,
                ts - MAX_TIMESTAMP_SKEW_MS - 1,
            ),
            Err(VerifyError::Expired)
        );
    }

    #[test]
    fn rejects_weak_secret() {
        let short = b"too-short-secret-31-bytes-only!";
        assert_eq!(short.len(), 31);
        assert_eq!(
            sign(
                short,
                "GET",
                "/gm/v1/manifest",
                1_700_000_000_000,
                "id",
                b""
            ),
            Err(SignError::WeakSecret)
        );
        assert_eq!(
            sign(b"", "GET", "/gm/v1/manifest", 1_700_000_000_000, "id", b""),
            Err(SignError::WeakSecret)
        );
        assert_eq!(
            verify(
                short,
                "GET",
                "/gm/v1/manifest",
                1_700_000_000_000,
                "id",
                b"",
                "00",
                1_700_000_000_000,
            ),
            Err(VerifyError::WeakSecret)
        );
    }
}
