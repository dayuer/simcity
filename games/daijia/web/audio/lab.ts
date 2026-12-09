import { audio } from "./index";
import type { SfxId } from "./types";

const app = document.getElementById("app")!;

function section(title: string): HTMLElement {
  const h = document.createElement("h2");
  h.textContent = title;
  const box = document.createElement("div");
  app.append(h, box);
  return box;
}

function button(box: HTMLElement, label: string, onClick: () => void): void {
  const b = document.createElement("button");
  b.textContent = label;
  b.addEventListener("click", () => {
    audio.unlock();
    onClick();
  });
  box.append(b);
}

const GROUPS: [string, SfxId[]][] = [
  ["夜里", ["orderNew", "orderNewVip", "orderNewLong", "orderDone", "orderLost", "decision", "decisionTick", "alarm", "warn", "callZone", "dueEnd"]],
  ["白天和界面", ["uiTap", "purchase", "deny", "stolen", "cashWarn"]],
  ["结算", ["settleLine", "settleRoll", "settleLand", "fanfare", "record"]],
];

for (const [title, ids] of GROUPS) {
  const box = section(title);
  // 试听页不节流：用 preview，方便反复听
  for (const id of ids) button(box, id, () => audio.preview(id));
}

const done = section("进账音的亮度（orderDone level）");
for (const lv of [0, 0.5, 1]) button(done, `level ${lv}`, () => audio.preview("orderDone", { level: lv }));

const wx = section("天气环境声");
for (const w of ["rain", "storm", "snow"]) button(wx, w, () => audio.setWeather(w));
button(wx, "停止", () => audio.setWeather(null));

const settle = section("结算整段");
button(settle, "6 行", () => audio.playSettle(6));

// ── 音乐 ──
const music = section("音乐");
for (const [id, label] of [["day", "白天"], ["night", "夜里"], ["settle", "结算"]] as const) {
  button(music, label, () => audio.music(id));
}
button(music, "停止音乐", () => audio.stopMusic());
button(music, "章节开场短乐句", () => audio.stinger("chapter"));

const heatRow = document.createElement("div");
heatRow.style.margin = "8px 0";
const heatLabel = document.createElement("span");
const heat = document.createElement("input");
heat.type = "range";
heat.min = "0";
heat.max = "1";
heat.step = "0.01";
heat.value = "0";
heat.style.width = "260px";
const showHeat = () => (heatLabel.textContent = `热度 ${Number(heat.value).toFixed(2)}（夜里：≥0.35 加鼓，≥0.7 加主旋律）　`);
heat.addEventListener("input", () => {
  audio.unlock();
  audio.setHeat(Number(heat.value));
  showHeat();
});
showHeat();
heatRow.append(heatLabel, heat);
music.append(heatRow);

const fastLabel = document.createElement("label");
const fast = document.createElement("input");
fast.type = "checkbox";
fast.addEventListener("change", () => {
  audio.unlock();
  audio.setSkipping(fast.checked);
});
fastLabel.append(fast, " 4X 加速（主旋律强制关）");
music.append(fastLabel);

const duckLabel = document.createElement("label");
duckLabel.style.marginLeft = "16px";
const duck = document.createElement("input");
duck.type = "checkbox";
duck.addEventListener("change", () => {
  audio.unlock();
  audio.duckMusic(duck.checked);
});
duckLabel.append(duck, " 压低 6dB（语音用）");
music.append(duckLabel);

const levels = document.createElement("pre");
levels.style.cssText = "background:#eee;padding:8px;margin-top:8px;font-size:12px";
music.append(levels);
setInterval(() => {
  const ids = ["bass", "pad", "kick", "hat", "snare", "lead", "arp"];
  const rows = ids
    .map((id) => [id, audio.musicLayer(id)] as const)
    .filter(([, v]) => v !== undefined)
    .map(([id, v]) => `${id.padEnd(6)} ${v!.toFixed(2)}`);
  levels.textContent = `当前曲子：${audio.currentTrack() ?? "无"}　压低：${audio.musicDuckLevel()?.toFixed(2) ?? "-"}\n${rows.join("\n")}`;
}, 200);

// ── 语音 ──
const voice = section("语音（拟声）");
const SAMPLE = "老板，有个客人迟到了很久，司机想问问你要不要先安抚一下他。";
for (const [sp, label] of [
  ["xiaozhou", "小周"],
  ["xiaozhou_urgent", "小周（紧急）"],
  ["driver_a", "司机 A"],
  ["driver_b", "司机 B"],
  ["driver_c", "司机 C"],
  ["customer", "客人"],
] as const) {
  button(voice, label, () => audio.babble(sp, SAMPLE));
}
button(voice, "小周 ？上扬", () => audio.babble("xiaozhou", "你们先到哪个商圈去接人好呢？"));
button(voice, "小周 ！加重", () => audio.babble("xiaozhou", "快来看看这个单子吧！"));
button(voice, "短句（1 个音节）", () => audio.babble("xiaozhou", "好的"));
button(voice, "长句（14 个音节封顶）", () => audio.babble("xiaozhou", "字".repeat(100)));

const lines = section("语音（真人语音，占位）");
const note = document.createElement("p");
note.textContent = "这些是 Apple 系统语音生成的占位语音，正式环境默认不放；这里是开发页，所以会放。随机取版：同一句多点几次能听到不同版本。";
lines.append(note);
const lineBox = document.createElement("div");
lines.append(lineBox);
button(lines, "受伤：小周接司机", () => audio.say("hurt_zhou", { then: "hurt_driver" }));
void fetch("/audio/voice-lines.json")
  .then((r) => r.json() as Promise<{ lines: { id: string }[] }>)
  .then((doc) => {
    for (const l of doc.lines) button(lineBox, l.id, () => audio.say(l.id));
  })
  .catch(() => {
    lineBox.textContent = "（台词表没加载到）";
  });
