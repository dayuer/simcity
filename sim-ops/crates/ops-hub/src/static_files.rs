//! 可选前端静态资源目录服务（由 `STATIC_DIR` 指定，供生产容器内提供 `apps/ops-web/dist`）。

use std::path::{Component, Path, PathBuf};

use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};

const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const NO_CACHE: &str = "no-cache";

fn sanitize_rel_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim_start_matches('/');
    if trimmed.is_empty() {
        return Some(PathBuf::from("index.html"));
    }
    if trimmed.contains('\\') {
        return None;
    }
    let rel = Path::new(trimmed);
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        Some(PathBuf::from("index.html"))
    } else {
        Some(clean)
    }
}

async fn read_contained_file(root: &Path, rel: &Path) -> Option<Vec<u8>> {
    let canonical_root = tokio::fs::canonicalize(root).await.ok()?;
    let target = canonical_root.join(rel);
    let canonical_target = tokio::fs::canonicalize(&target).await.ok()?;
    if !canonical_target.starts_with(&canonical_root) {
        return None;
    }
    let meta = tokio::fs::metadata(&canonical_target).await.ok()?;
    if !meta.is_file() {
        return None;
    }
    tokio::fs::read(&canonical_target).await.ok()
}

fn file_response(rel: &Path, bytes: Vec<u8>) -> Response {
    let rel_str = rel.to_string_lossy();
    let cache = if rel_str.starts_with("assets/") {
        IMMUTABLE
    } else {
        NO_CACHE
    };
    let mime = mime_for(&rel_str);
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(mime)),
            (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
        ],
        bytes,
    )
        .into_response()
}

/// 从 `root` 目录提供单页应用静态文件。
///
/// - 命中的静态文件直接返回；`assets/` 目录带长期不可变缓存头。
/// - `assets/` 下未命中的文件返回 404，避免缺失 chunk 被静默替换成 HTML。
/// - 其余前端路由回退到 `index.html`。
pub async fn serve(root: &Path, uri: Uri) -> Response {
    let Some(rel) = sanitize_rel_path(uri.path()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };

    if let Some(bytes) = read_contained_file(root, &rel).await {
        return file_response(&rel, bytes);
    }

    if rel.starts_with("assets") {
        return StatusCode::NOT_FOUND.into_response();
    }

    let index = Path::new("index.html");
    match read_contained_file(root, index).await {
        Some(bytes) => file_response(index, bytes),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn mime_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;

    #[tokio::test]
    async fn serves_assets_spa_fallback_and_blocks_traversal() {
        let dir = std::env::temp_dir().join(format!("ops-static-{}", uuid::Uuid::new_v4()));
        let assets = dir.join("assets");
        tokio::fs::create_dir_all(&assets).await.unwrap();
        tokio::fs::write(dir.join("index.html"), b"<html>spa</html>")
            .await
            .unwrap();
        tokio::fs::write(assets.join("app-123.js"), b"console.log(1);")
            .await
            .unwrap();

        // 1. 命中的 asset 带 immutable 缓存头
        let js_resp = serve(&dir, "/assets/app-123.js".parse().unwrap()).await;
        assert_eq!(js_resp.status(), StatusCode::OK);
        assert_eq!(
            js_resp.headers().get(header::CACHE_CONTROL).unwrap(),
            IMMUTABLE
        );

        // 2. 缺失的 asset 返回 404，不回退到 index.html
        let missing_js = serve(&dir, "/assets/missing.js".parse().unwrap()).await;
        assert_eq!(missing_js.status(), StatusCode::NOT_FOUND);

        // 3. SPA 子路由回退到 index.html
        let spa = serve(&dir, "/audit".parse().unwrap()).await;
        assert_eq!(spa.status(), StatusCode::OK);
        let body = spa.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"<html>spa</html>");

        // 4. 路径穿越被拒绝
        let bad = serve(&dir, "/../etc/passwd".parse().unwrap()).await;
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
