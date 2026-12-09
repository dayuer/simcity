//! 剧本注册表（规格 §5.2）：game id → 剧本的服务端实现。编译期写死的列表，
//! 新剧本在这里登记。底座（`base/`）不认识这里的任何名字。

pub mod daijia;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::base::error::{ApiError, Code};
use crate::base::game_server::GameServer;

/// game id → 剧本服务端实现的只读注册表。
pub struct Registry(BTreeMap<&'static str, Arc<dyn GameServer>>);

impl Registry {
    /// 只装一个剧本的注册表（测试注入自定义引擎用）。
    pub fn single(srv: Arc<dyn GameServer>) -> Self {
        let mut m: BTreeMap<&'static str, Arc<dyn GameServer>> = BTreeMap::new();
        m.insert(srv.engine().id(), srv);
        Registry(m)
    }

    /// 按剧本 id 查；查不到是 404 unknown_game（路径里的 {game} 不认识）。
    pub fn get(&self, id: &str) -> Result<&Arc<dyn GameServer>, ApiError> {
        self.0
            .get(id)
            .ok_or_else(|| ApiError::new(Code::UnknownGame))
    }

    /// 按注册顺序的第一个剧本。接口路径还没有 `{game}` 段（计划任务 5 才换），
    /// 底座流程从这里拿「当前剧本」。
    pub fn first(&self) -> Option<&Arc<dyn GameServer>> {
        self.0.values().next()
    }

    pub fn all(&self) -> impl Iterator<Item = &Arc<dyn GameServer>> {
        self.0.values()
    }
}

/// 编译期写死的剧本列表：现在只有代驾。
pub fn registry() -> Registry {
    Registry::single(Arc::new(daijia::DaijiaServer::new(
        Arc::new(crate::base::engine::GameImpl::<::daijia::Daijia>::new()),
    )))
}
