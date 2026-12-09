// 一个剧本在首页上的名片。每个剧本在自己目录的 meta.ts 里给出一份，首页只负责列出来。

export interface GameMeta {
  /** 剧本 id，和服务端、wasm、小游戏分包名一致（"daijia" / "waimai" / …）。 */
  id: string;
  /** 首页卡片上的名字。 */
  title: string;
  /** 一句话简介。 */
  blurb: string;
}
