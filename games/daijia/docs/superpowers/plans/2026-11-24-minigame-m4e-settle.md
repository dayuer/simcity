# M4-E：收工结算页 + 强制更新 + 字体 + 体验版包（小游戏）

**Goal:** 收工后显示结算页（账本、司机、江城晚报、说明），点「继续」回白天；有新版本时强制更新；用游戏字体；产出带登录的体验版包。服务器重放哈希核对已在 M4-D 做了（收工随请求交 `state_hash`）。

**Architecture:** `settleView`（纯函数）从 `summary/settle.ts`（DOM 文件）搬到 `core/summary/settleView.ts`，网页版从原路径继续引用。结算页是一棵 `UiNode`（`screens/settle.ts`），可滚动，列表上下用不透明遮罩。强制更新和字体放小游戏入口（`apps/minigame/platform.ts`），构建时把字体文件拷进包。

**不做:** 周报页、分享卡（M6）、破产后重开（服务器侧）、体验版上传到微信后台（只出包，上传由你决定）。

## Tasks
1. `core/summary/settleView.ts`：搬出 `settleView` / `SettleView`；`summary/settle.ts` 重新导出。
2. `screens/settle.ts`：结算页（标题 + 副标题、今晚净收入、账本行、司机、江城晚报、说明、继续按钮）。测试 `tests/screens-settle.test.ts`。
3. `entry.ts`：收工后显示结算页，点「继续」回白天。
4. 强制更新：`wx.getUpdateManager()`，有新版本时弹窗并重启。
5. 字体：`wx.loadFont` 加载两个 woff；构建把 `apps/web/public/fonts` 拷进包；包体检查。
6. 验证：tsc、全量测试、小游戏构建 + 校验；构建带登录的体验版包。
