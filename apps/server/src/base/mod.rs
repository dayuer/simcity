//! 服务端底座（规格 §5.2）：只认 JSON 进出的 `GameEngine` / `GameServer` 接口，
//! 不认识任何剧本的业务字段。剧本专有的实现都在 crate 根的 `games` 模块里。
pub mod auth;
pub mod cities;
pub mod cmd;
pub mod clock;
pub mod config;
pub mod db;
pub mod engine;
pub mod error;
pub mod events;
pub mod game_server;
pub mod gm;
pub mod guard;
pub mod jobs;
pub mod metrics;
pub mod name_log;
pub mod names;
pub mod ops_config;
pub mod recovery;
pub mod runs;
pub mod save;
pub mod session;
pub mod static_files;
pub mod ws;
pub mod wx;
