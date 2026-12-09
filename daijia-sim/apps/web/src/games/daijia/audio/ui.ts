import type { AudioEngine } from "./index";

const CSS = `
.audio-settings{display:flex;flex-direction:column;gap:8px;margin:8px 0}
.audio-settings h3{margin:0}
.audio-settings label{display:flex;flex-direction:column;gap:2px;font-size:12px}
.audio-settings input{width:100%}
`;

const SLIDERS: { key: "music" | "sfx" | "voice"; label: string }[] = [
  { key: "music", label: "音乐" },
  { key: "sfx", label: "音效" },
  { key: "voice", label: "语音" },
];

function ensureStyle(doc: Document): void {
  if (doc.getElementById("audio-style")) return;
  const style = doc.createElement("style");
  style.id = "audio-style";
  style.textContent = CSS;
  doc.head.append(style);
}

/** 声音设置区块（静音开关 + 三个音量滑块），放进"公司"面板里。 */
export function renderAudioSettings(root: HTMLElement, engine: AudioEngine): void {
  const doc = root.ownerDocument;
  ensureStyle(doc);
  const box = doc.createElement("div");
  box.className = "audio-settings";

  const h = doc.createElement("h3");
  h.textContent = "声音";

  const mute = doc.createElement("button");
  mute.type = "button";
  mute.className = "px-btn-sec audio-mute-btn";
  const paint = () => {
    mute.textContent = engine.settings.muted ? "🔇 已静音" : "🔊 声音开";
  };
  paint();
  mute.addEventListener("click", () => {
    engine.setSettings({ muted: !engine.settings.muted });
    paint();
  });
  box.append(h, mute);

  for (const s of SLIDERS) {
    const label = doc.createElement("label");
    label.textContent = s.label;
    const input = doc.createElement("input");
    input.type = "range";
    input.min = "0";
    input.max = "1";
    input.step = "0.05";
    input.value = String(engine.settings[s.key]);
    input.addEventListener("input", () => engine.setSettings({ [s.key]: Number(input.value) }));
    label.append(input);
    box.append(label);
  }
  root.append(box);
}

/** 全局：第一次点击解锁音频、点按钮响轻"嗒"、切后台暂停。返回清理函数。 */
export function installAudioUi(doc: Document, engine: AudioEngine): () => void {
  const onPointerDown = () => engine.unlock();
  const onClick = (e: Event) => {
    const t = e.target as Element | null;
    if (!t || !t.closest("button") || t.closest(".audio-settings")) return;
    engine.play("uiTap");
  };
  const onVisibility = () => {
    if (doc.visibilityState === "hidden") engine.suspend();
    else engine.resume();
  };
  doc.addEventListener("pointerdown", onPointerDown, true);
  doc.addEventListener("click", onClick, true);
  doc.addEventListener("visibilitychange", onVisibility);
  return () => {
    doc.removeEventListener("pointerdown", onPointerDown, true);
    doc.removeEventListener("click", onClick, true);
    doc.removeEventListener("visibilitychange", onVisibility);
  };
}
