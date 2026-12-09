# 品牌图标：全城爆单之超级代驾

`logo.svg` 是源文件（1024×1024，满版不透明，不带圆角）。圆角和圆形裁切交给平台做，图形主体放在中心圆形安全区内，微信头像的圆形裁切也不会切到。

`png/` 是从 SVG 导出的成品，都不带透明通道（iOS 要求）：

| 文件 | 用途 |
|---|---|
| `wechat-144.png` | 微信小程序 / 小游戏图标 |
| `app-1024.png` | App Store / 通用 1024 |
| `ios-180/120/87/80/60/58/40.png` | iOS 主屏、Spotlight、设置 |
| `android-512.png` | Google Play 商店图标 |
| `android-192/144/96/72/48.png` | Android 启动图标 xxxhdpi / xxhdpi / xhdpi / hdpi / mdpi |

改了 SVG 之后，所有 PNG 都要重新导出（用 Chrome 按原尺寸栅格化即可）。
