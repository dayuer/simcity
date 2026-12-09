//! 路由表（规格 §5.2：这一层只剩路由表）。底座流程的 handler 在 [`crate::base`]，
//! 剧本专有 handler 在 [`crate::games::daijia`]；app.rs 把它们挂到路径上。
//!
//! re-export 只是为了让 `crate::routes::X` 的旧引用路径继续成立，测试也从这里引用。

pub use crate::games::daijia::routes::{ad, batch, district, me, name, reports, turf};
