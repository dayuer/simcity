// 代驾司机的电动折叠车像素精灵（9×11）和配色。从 gfx/pixel 拆出。

/** 我方司机小人的放大倍数（在原 1.25 倍基础上放大 19%）。 */
export const DRIVER_SCALE = 1.4875;

/** 电动车骑手精灵（9×11）按脚底中心对齐时的左上角；倍数为 1 时等于 (x-4, y-9)。 */
export function scooterOrigin(x: number, y: number, k: number): { x: number; y: number } {
  // 按实际画出的尺寸（逐格取整后）对齐，放大后脚底线不变
  const w = Math.round(9 * k);
  const h = Math.round(11 * k);
  return {
    x: Math.round(Math.round(x) + 0.5 - w / 2),
    y: Math.round(y) + 2 - h,
  };
}

/** 电动折叠车骑手（司机的样子）。 */
export const SCOOT = [
  "...hhh...", "..hhhhh..", "..hvvvh..", "...sss...", "..jjjjj..", ".jjjyjjkk", "..jjjjj.k", "..pp.pp.k", ".kkkkkkkk", "ww.....ww", "ww.....ww",
];
export const SCOOT_P: Record<string, string> = {
  h: "#ffb02e", v: "#1c2236", s: "#f1c39b", j: "#e0860f", y: "#fff2b0", p: "#2b2f45", k: "#c9ccd6", w: "#0f1016",
};
export const SCOOT_P_REST: Record<string, string> = { ...SCOOT_P, h: "#9b8cff", j: "#6f62c9" };
export const SCOOT_P_RIVALS: Record<string, string>[] = [
  { ...SCOOT_P, h: "#43d3c8", j: "#238a83" },
  { ...SCOOT_P, h: "#ff5d6c", j: "#a92f3b" },
  { ...SCOOT_P, h: "#7be08a", j: "#3d8d4a" },
  { ...SCOOT_P, h: "#5ad1ff", j: "#2c7fa8" },
];
