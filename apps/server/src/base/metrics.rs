//! Prometheus 指标。`METRICS_LISTEN`（默认 127.0.0.1:9100）上的任何路径都返回指标文本。

use std::net::SocketAddr;

use metrics_exporter_prometheus::{BuildError, PrometheusBuilder};

/// 每个路由的请求数，标签：route、method、status。
pub const REQUESTS: &str = "http_requests_total";
/// 每个路由的请求耗时（秒），标签：route。
pub const DURATION: &str = "http_request_duration_seconds";
/// 夜晚结算时客户端哈希与服务器不一致的次数。
pub const HASH_MISMATCH: &str = "night_hash_mismatch_total";
/// 当前 WebSocket 连接数（在线人数）。
pub const WS_CONNECTIONS: &str = "ws_connections";
/// 进行中的夜晚数。
pub const NIGHTS_RUNNING: &str = "nights_running";
/// 结算失败次数，标签：path（finish | batch | expired）。
pub const SETTLE_FAILURES: &str = "settle_failures_total";
/// GM 写操作次数，标签：action。
pub const GM_ACTIONS: &str = "gm_actions_total";
/// 存档写回版本号冲突次数。
pub const SAVE_CONFLICTS: &str = "save_conflicts_total";

/// 结算路径标签名。
pub const LABEL_PATH: &str = "path";
/// GM 操作标签名。
pub const LABEL_ACTION: &str = "action";

/// 结算路径标签值：手动结算。
pub const SETTLE_PATH_FINISH: &str = "finish";
/// 结算路径标签值：批量结算。
pub const SETTLE_PATH_BATCH: &str = "batch";
/// 结算路径标签值：过期结算。
pub const SETTLE_PATH_EXPIRED: &str = "expired";

/// 描述并预注册运维指标（确保零值在首次触发前即可被采集）。
pub fn register_metrics() {
    metrics::describe_counter!(HASH_MISMATCH, "夜晚结算时客户端哈希与服务器不一致的次数");
    metrics::describe_gauge!(WS_CONNECTIONS, "当前 WebSocket 连接数");
    metrics::describe_gauge!(NIGHTS_RUNNING, "进行中的夜晚数");
    metrics::describe_counter!(SETTLE_FAILURES, "结算失败次数");
    metrics::describe_counter!(GM_ACTIONS, "GM 操作次数");
    metrics::describe_counter!(SAVE_CONFLICTS, "存档版本冲突次数");

    metrics::gauge!(WS_CONNECTIONS).increment(0.0);
    metrics::gauge!(NIGHTS_RUNNING).increment(0.0);
    metrics::counter!(SAVE_CONFLICTS).increment(0);
    for path in [SETTLE_PATH_FINISH, SETTLE_PATH_BATCH, SETTLE_PATH_EXPIRED] {
        metrics::counter!(SETTLE_FAILURES, LABEL_PATH => path).increment(0);
    }
}

/// 安装全局指标收集器并在 `addr` 上开 HTTP 监听。需要在 tokio 运行时内调用。
pub fn install(addr: SocketAddr) -> Result<(), BuildError> {
    PrometheusBuilder::new().with_http_listener(addr).install()?;
    register_metrics();
    Ok(())
}

/// 记一次哈希不一致（DS-28 结算时调用）。
pub fn record_hash_mismatch() {
    metrics::counter!(HASH_MISMATCH).increment(1);
}

/// WebSocket 连接注册时 +1。
pub fn inc_ws_connections() {
    metrics::gauge!(WS_CONNECTIONS).increment(1.0);
}

/// WebSocket 连接注销时 -1。
pub fn dec_ws_connections() {
    metrics::gauge!(WS_CONNECTIONS).decrement(1.0);
}

/// 设置进行中的夜晚数。
pub fn set_nights_running(count: i64) {
    metrics::gauge!(NIGHTS_RUNNING).set(count as f64);
}

/// 记一次结算失败（服务器内部错误或 sim 报错）。
pub fn record_settle_failure(path: &'static str) {
    metrics::counter!(SETTLE_FAILURES, LABEL_PATH => path).increment(1);
}

/// 记一次真正执行的 GM 写操作。
pub fn record_gm_action(action: &str) {
    metrics::counter!(GM_ACTIONS, LABEL_ACTION => action.to_owned()).increment(1);
}

/// 记一次存档写回版本号冲突。
pub fn record_save_conflict() {
    metrics::counter!(SAVE_CONFLICTS).increment(1);
}
