// 画布界面的配色和字体：从 index.html 的 :root 变量提炼，两边保持一致。

export const COLOR = {
  ink: "#0c0d18",
  panel: "#151a2c",
  panelHud: "#1a1f38",
  panel2: "#1e2440",
  line: "#333b63",
  text: "#ece8f7",
  dim: "#8c92b8",
  amber: "#ffb02e",
  amberDark: "#b8720c",
  amberLight: "#ffd77f",
  teal: "#43d3c8",
  red: "#ff5d6c",
  green: "#7be08a",
  onAmber: "#2a1700",
  edge: "#05060c",
  disabled: "#4a4e66",
  disabledDark: "#313447",
  onDisabled: "#22243a",
  secondary: "#232a4a",
  secondaryDark: "#14182c",
  secondaryLight: "#3c4675",
} as const;

/** 字体族。小游戏里 wx.loadFont 返回的族名可能和网页的不一样，加载后用 useLoadedFont 把它排到最前面。 */
/** 直接落在地图背景上的小标题和说明文字的底色（半透明深色，保证看得清）。 */
export const LABEL_BG = "rgba(12,13,24,0.78)";

export const FONT: { disp: string; num: string; body: string } = {
  disp: '"ZCOOL QingKe HuangYou","PingFang SC","Hiragino Sans GB","Microsoft YaHei",sans-serif',
  num: '"Press Start 2P",Menlo,monospace',
  body: '"PingFang SC","Hiragino Sans GB","Microsoft YaHei",sans-serif',
};

/** wx.loadFont 返回的族名和默认写法不同时，把它加到对应字体族的最前面（相同或没加载成功就不动）。 */
export function useLoadedFont(which: "disp" | "num", family: string | null | undefined): void {
  if (!family || FONT[which].startsWith(`"${family}"`)) return;
  FONT[which] = `"${family}",${FONT[which]}`;
}

/** 设计宽度：界面按 375 逻辑像素宽排版，渲染时再乘设备比例。 */
export const DESIGN_W = 375;
