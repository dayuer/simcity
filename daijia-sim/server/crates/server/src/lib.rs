//! 守护进程的库部分：`main.rs` 只负责启动，测试直接使用这里的模块。
//!
//! 分层（规格 §5.2）：`base/` 只认 JSON 进出的 `Game`/`GameServer` 接口；
//! `games/` 是各剧本的服务端实现；`routes/` 只剩路由表；`app.rs` 是组装点。

pub mod app;
pub mod base;
pub mod games;
pub mod migrations;
pub mod routes;
