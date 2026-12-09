//! 进程内 WebSocket 频道中心（规格 5.4、DS-49）：
//! - 每个片区一个 `broadcast` 频道；
//! - 每个连接一个 `mpsc` 单人通道（剧本的单人推送走它）及关闭信号（登出/重置恢复码）。

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::{broadcast, mpsc, watch};

/// 默认片区广播缓冲区大小。慢连接落后超过该条数时触发 `resync`。
pub const DEFAULT_BROADCAST_CAP: usize = 64;

/// 默认单人消息缓冲区大小。
pub const DIRECT_CHANNEL_CAP: usize = 32;

/// 默认心跳超时：30 秒无心跳断开（规格 5.4）。
pub const DEFAULT_HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(30);

struct ConnEntry {
    player_id: i64,
    group_id: i64,
    token_hash: [u8; 32],
    direct_tx: mpsc::Sender<String>,
    close_tx: watch::Sender<bool>,
}

/// 进程内 WebSocket 广播与连接注册表。
pub struct WsHub {
    broadcast_cap: usize,
    heartbeat_timeout: Duration,
    next_conn_id: AtomicU64,
    groups: RwLock<HashMap<i64, broadcast::Sender<String>>>,
    conns: RwLock<HashMap<u64, ConnEntry>>,
}

/// 单个连接在 Hub 中的句柄，Drop 时自动注销。
pub struct ConnHandle {
    pub conn_id: u64,
    pub group_rx: broadcast::Receiver<String>,
    pub direct_rx: mpsc::Receiver<String>,
    pub close_rx: watch::Receiver<bool>,
}

impl Default for WsHub {
    fn default() -> Self {
        Self::new(DEFAULT_BROADCAST_CAP, DEFAULT_HEARTBEAT_TIMEOUT)
    }
}

impl WsHub {
    pub fn new(broadcast_cap: usize, heartbeat_timeout: Duration) -> Self {
        Self {
            broadcast_cap: broadcast_cap.max(1),
            heartbeat_timeout,
            next_conn_id: AtomicU64::new(1),
            groups: RwLock::new(HashMap::new()),
            conns: RwLock::new(HashMap::new()),
        }
    }

    pub fn heartbeat_timeout(&self) -> Duration {
        self.heartbeat_timeout
    }

    /// 订阅片区频道并注册连接。
    pub fn register(
        &self,
        player_id: i64,
        group_id: i64,
        token_hash: [u8; 32],
    ) -> ConnHandle {
        let group_rx = {
            let mut map = self.groups.write().unwrap_or_else(|e| e.into_inner());
            let tx = map
                .entry(group_id)
                .or_insert_with(|| broadcast::channel(self.broadcast_cap).0);
            tx.subscribe()
        };

        let (direct_tx, direct_rx) = mpsc::channel(DIRECT_CHANNEL_CAP);
        let (close_tx, close_rx) = watch::channel(false);
        let conn_id = self.next_conn_id.fetch_add(1, Ordering::Relaxed);

        let mut conns = self.conns.write().unwrap_or_else(|e| e.into_inner());
        conns.insert(
            conn_id,
            ConnEntry {
                player_id,
                group_id,
                token_hash,
                direct_tx,
                close_tx,
            },
        );
        crate::base::metrics::inc_ws_connections();

        ConnHandle {
            conn_id,
            group_rx,
            direct_rx,
            close_rx,
        }
    }

    /// 连接退出时注销。
    pub fn unregister(&self, conn_id: u64) {
        let removed = {
            let mut conns = self.conns.write().unwrap_or_else(|e| e.into_inner());
            conns.remove(&conn_id).is_some()
        };
        if removed {
            crate::base::metrics::dec_ws_connections();
        }
    }

    /// 向整个片区广播一条 JSON 事件。
    pub fn broadcast_group(&self, group_id: i64, event: &Value) {
        let payload = event.to_string();
        let tx = {
            let map = self.groups.read().unwrap_or_else(|e| e.into_inner());
            map.get(&group_id).cloned()
        };
        if let Some(tx) = tx {
            let _ = tx.send(payload);
        }
    }

    /// 向单个玩家的所有活跃连接推送一条 JSON 事件。
    pub fn send_to_player(&self, player_id: i64, event: &Value) {
        let payload = event.to_string();
        let targets: Vec<mpsc::Sender<String>> = {
            let conns = self.conns.read().unwrap_or_else(|e| e.into_inner());
            conns
                .values()
                .filter(|c| c.player_id == player_id)
                .map(|c| c.direct_tx.clone())
                .collect()
        };
        for tx in targets {
            let _ = tx.try_send(payload.clone());
        }
    }

    /// 登出时关闭该会话对应的所有 WS 连接。
    pub fn close_session(&self, token_hash: &[u8; 32]) {
        let conns = self.conns.read().unwrap_or_else(|e| e.into_inner());
        for c in conns.values() {
            if &c.token_hash == token_hash {
                let _ = c.close_tx.send(true);
            }
        }
    }

    /// 重置恢复码等场景：关闭该玩家除当前会话外的其他 WS 连接（或全部）。
    pub fn close_other_sessions(&self, player_id: i64, keep_token_hash: &[u8; 32]) {
        let conns = self.conns.read().unwrap_or_else(|e| e.into_inner());
        for c in conns.values() {
            if c.player_id == player_id && &c.token_hash != keep_token_hash {
                let _ = c.close_tx.send(true);
            }
        }
    }

    /// 关闭指定玩家的所有 WS 连接。
    pub fn close_player(&self, player_id: i64) {
        let conns = self.conns.read().unwrap_or_else(|e| e.into_inner());
        for c in conns.values() {
            if c.player_id == player_id {
                let _ = c.close_tx.send(true);
            }
        }
    }

    /// 查询某片区当前在线的去重玩家 ID 列表。
    pub fn online_player_ids(&self, group_id: i64) -> Vec<i64> {
        let conns = self.conns.read().unwrap_or_else(|e| e.into_inner());
        let set: HashSet<i64> = conns
            .values()
            .filter(|c| c.group_id == group_id)
            .map(|c| c.player_id)
            .collect();
        let mut ids: Vec<i64> = set.into_iter().collect();
        ids.sort_unstable();
        ids
    }
}
