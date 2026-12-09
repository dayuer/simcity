// 弹窗（原型的 openModal/closeModal）：白天的一切都在 #sheet 里发生。

const modal = () => document.getElementById("modal")!;
const sheet = () => document.getElementById("sheet") as HTMLElement;

/** 打开弹窗并清空内容，返回 sheet 节点。 */
export function openSheet(sw = false): HTMLElement {
  const sh = sheet();
  sh.classList.toggle("sw", sw);
  sh.replaceChildren();
  modal().hidden = false;
  return sh;
}

export function closeSheet() {
  modal().hidden = true;
  sheet().classList.remove("sw");
}

/**
 * 原地重画面板时保住滚动位置：面板每次点开关都整块重建，
 * 不记一下会跳回列表开头。记的是 root 和它里面每个 .hud-panel-body 的 scrollTop（按顺序对应）。
 */
export function keepScroll(root: HTMLElement, rerender: () => void) {
  const bodies = () => Array.from(root.querySelectorAll<HTMLElement>(".hud-panel-body"));
  const rootTop = root.scrollTop;
  const bodyTops = bodies().map((b) => b.scrollTop);
  rerender();
  root.scrollTop = rootTop;
  bodies().forEach((b, i) => {
    if (bodyTops[i] !== undefined) b.scrollTop = bodyTops[i];
  });
}

/** 建节点的简写（白天界面全是 textContent，不拼 HTML）。 */
export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  cls = "",
  text?: string,
): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}
