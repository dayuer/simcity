import { ApiError, type GameApi } from "../core/api/client";
import type { City, MeResp } from "../core/api/gen";

export interface LoginHandlers {
  onAuthenticated: (me: MeResp) => void;
  onOfflineFallback?: () => void;
}

export interface SettingsHandlers {
  onClose: () => void;
  onLoggedOut: () => void;
}

export interface LoginUiEnv {
  document?: Document;
  copyText?: (text: string) => Promise<void>;
}

function el<K extends keyof HTMLElementTagNameMap>(
  doc: Document,
  tag: K,
  cls: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = doc.createElement(tag);
  if (cls) node.className = cls;
  if (text !== undefined) node.textContent = text;
  return node;
}

async function copyWithFallback(doc: Document, text: string, customCopy?: (t: string) => Promise<void>): Promise<boolean> {
  if (customCopy) {
    await customCopy(text);
    return true;
  }
  if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // 某些 WebView 禁止 clipboard API，走选中复制兜底
    }
  }
  const ta = doc.createElement("textarea");
  ta.value = text;
  ta.setAttribute("readonly", "true");
  ta.style.cssText = "position:fixed;opacity:0;left:-9999px;";
  doc.body.append(ta);
  ta.select();
  let ok = false;
  try {
    ok = doc.execCommand("copy");
  } catch {
    ok = false;
  }
  ta.remove();
  return ok;
}

export function isUnauthorizedError(err: unknown): boolean {
  return err instanceof ApiError && err.status === 401;
}

/**
 * 启动鉴权：尝试调 `/api/me`。
 * - 有有效会话：直接回调 `onAuthenticated(me)`；
 * - 401 无会话：在 `root` 渲染登录页（开新公司 / 恢复码找回）；
 * - 若无后端（如纯静态离线模式且传入 `onOfflineFallback`），可回退离线。
 */
export async function startSessionOrLogin(
  root: HTMLElement,
  api: GameApi,
  handlers: LoginHandlers,
  env: LoginUiEnv = {},
): Promise<"authenticated" | "login" | "offline"> {
  try {
    const me = await api.me();
    handlers.onAuthenticated(me);
    return "authenticated";
  } catch (err) {
    if (isUnauthorizedError(err)) {
      await renderLoginScreen(root, api, handlers.onAuthenticated, env);
      return "login";
    }
    if (handlers.onOfflineFallback) {
      handlers.onOfflineFallback();
      return "offline";
    }
    await renderLoginScreen(root, api, handlers.onAuthenticated, env);
    return "login";
  }
}

/** 渲染独立 H5 登录页：「开新公司」（选城 → 匿名建号 → 全屏展示恢复码）与「用恢复码找回」。 */
export async function renderLoginScreen(
  root: HTMLElement,
  api: GameApi,
  onAuthenticated: (me: MeResp) => void,
  env: LoginUiEnv = {},
): Promise<void> {
  const doc = env.document ?? root.ownerDocument ?? globalThis.document;
  root.replaceChildren();

  const header = el(doc, "div", "login-head");
  header.append(
    el(doc, "h2", "", "夜鹰代驾"),
    el(doc, "p", "sub", "独立 H5 版 · 无需手机号，开局生成专属恢复码"),
  );
  root.append(header);

  const errBox = el(doc, "p", "login-error");
  errBox.style.cssText = "color:#ff5d6c;font-size:calc(12px + var(--fs-up));min-height:16px;margin:0;";
  root.append(errBox);

  // 1. 开新公司卡片
  const newBox = el(doc, "div", "fc hol");
  newBox.append(el(doc, "b", "", "开一家新公司"));

  let cities: City[] = [{ code: "jiangcheng", name: "江城" }];
  try {
    const loaded = await api.cities();
    if (loaded.length > 0) cities = loaded;
  } catch {
    // 城市列表拉取失败时保留默认江城兜底
  }

  let selectedCity = cities[0].code;
  if (cities.length === 1) {
    newBox.append(el(doc, "span", "sub", `首发城市：${cities[0].name}`));
  } else {
    const sel = doc.createElement("select");
    sel.className = "login-city";
    sel.style.cssText =
      "width:100%;padding:8px;background:#0c0d18;color:#ece8f7;border:2px solid #333b63;font-size:calc(14px + var(--fs-up));";
    for (const c of cities) {
      const opt = doc.createElement("option");
      opt.value = c.code;
      opt.textContent = c.name;
      sel.append(opt);
    }
    sel.addEventListener("change", () => {
      selectedCity = sel.value;
    });
    newBox.append(sel);
  }

  const createBtn = el(doc, "button", "btn login-create", "开新公司");
  createBtn.type = "button";
  newBox.append(createBtn);
  root.append(newBox);

  // 2. 恢复码找回卡片
  const recBox = el(doc, "div", "fc");
  recBox.append(
    el(doc, "b", "", "用恢复码找回存档"),
    el(doc, "span", "sub", "在旧设备「设置」里抄下的恢复码，输入即可接回原公司。"),
  );
  const codeInput = doc.createElement("input");
  codeInput.type = "text";
  codeInput.className = "login-code-input";
  codeInput.placeholder = "输入恢复码";
  codeInput.autocomplete = "off";
  codeInput.style.cssText =
    "width:100%;box-sizing:border-box;padding:8px 10px;background:#0c0d18;color:#ece8f7;" +
    "border:2px solid #333b63;font-size:calc(14px + var(--fs-up));font-family:monospace;text-transform:uppercase;";
  const recoverBtn = el(doc, "button", "ghost login-recover", "用恢复码找回");
  recoverBtn.type = "button";
  recBox.append(codeInput, recoverBtn);
  root.append(recBox);

  let busy = false;
  const setBusy = (v: boolean) => {
    busy = v;
    createBtn.disabled = v;
    recoverBtn.disabled = v;
  };

  createBtn.addEventListener("click", async () => {
    if (busy) return;
    errBox.textContent = "";
    setBusy(true);
    try {
      const { recoveryCode } = await api.anon(selectedCity);
      showRecoveryFullscreen(doc, recoveryCode, async () => {
        const me = await api.me();
        onAuthenticated(me);
      }, env);
    } catch (e) {
      errBox.textContent = e instanceof ApiError ? `建号失败（${e.code}）` : "网络异常，请稍后再试";
      setBusy(false);
    }
  });

  recoverBtn.addEventListener("click", async () => {
    if (busy) return;
    const code = codeInput.value.trim();
    if (!code) {
      errBox.textContent = "请输入恢复码";
      return;
    }
    errBox.textContent = "";
    setBusy(true);
    try {
      await api.recover(code);
      const me = await api.me();
      onAuthenticated(me);
    } catch (e) {
      errBox.textContent =
        e instanceof ApiError && (e.status === 401 || e.status === 400)
          ? "恢复码无效或已失效，请检查后重试"
          : "网络异常，请稍后再试";
      setBusy(false);
    }
  });
}

/** 建号或重置后全屏展示恢复码，待玩家抄写/复制并点击确认后才进入游戏。 */
export function showRecoveryFullscreen(
  doc: Document,
  recoveryCode: string,
  onConfirm: () => Promise<void> | void,
  env: LoginUiEnv = {},
): HTMLElement {
  const existing = doc.querySelector(".recovery-fullscreen");
  if (existing) existing.remove();

  const overlay = el(doc, "div", "recovery-fullscreen");
  overlay.setAttribute("role", "dialog");
  overlay.setAttribute("aria-modal", "true");
  overlay.style.cssText =
    "position:fixed;inset:0;z-index:9998;background:#0c0d18;color:#ece8f7;" +
    "display:flex;flex-direction:column;align-items:center;justify-content:center;" +
    "padding:24px;gap:16px;text-align:center;";

  const title = el(doc, "h2", "", "请保存你的恢复码");
  title.style.cssText = "margin:0;color:#ffb02e;font-size:calc(24px + var(--fs-up));";

  const desc = el(
    doc,
    "p",
    "",
    "本游戏不绑手机号。清除缓存或换手机时，只能靠这串恢复码找回公司存档，它只展示这一次。",
  );
  desc.style.cssText = "margin:0;max-width:360px;line-height:1.6;color:#8c92b8;font-size:calc(13px + var(--fs-up));";

  const codeEl = el(doc, "code", "recovery-code-text", recoveryCode);
  codeEl.style.cssText =
    "display:block;padding:14px 20px;background:#151a2c;border:2px solid #ffb02e;" +
    "color:#ffd77f;font-size:calc(20px + var(--fs-up));font-weight:700;letter-spacing:0.08em;user-select:all;";

  const copyStatus = el(doc, "p", "sub");
  copyStatus.style.cssText = "margin:0;min-height:16px;color:#7be08a;font-size:calc(12px + var(--fs-up));";

  const copyBtn = el(doc, "button", "ghost recovery-copy", "复制恢复码");
  copyBtn.type = "button";
  copyBtn.style.cssText = "min-width:200px;padding:10px 16px;";
  copyBtn.addEventListener("click", async () => {
    const ok = await copyWithFallback(doc, recoveryCode, env.copyText);
    copyStatus.textContent = ok ? "已复制到剪贴板" : "请长按上方恢复码手动复制";
  });

  const confirmBtn = el(doc, "button", "btn recovery-confirm", "我已记好，进入游戏");
  confirmBtn.type = "button";
  confirmBtn.style.cssText = "min-width:200px;padding:10px 16px;";
  confirmBtn.addEventListener("click", async () => {
    confirmBtn.disabled = true;
    try {
      await onConfirm();
      overlay.remove();
    } catch {
      confirmBtn.disabled = false;
      copyStatus.style.color = "#ff5d6c";
      copyStatus.textContent = "进入游戏失败，请重试";
    }
  });

  overlay.append(title, desc, codeEl, copyStatus, copyBtn, confirmBtn);
  doc.body.append(overlay);
  return overlay;
}

/** 渲染设置弹窗：提供「重置恢复码」与「退出登录」。 */
export function renderSettingsSheet(
  root: HTMLElement,
  api: GameApi,
  handlers: SettingsHandlers,
  env: LoginUiEnv = {},
): void {
  const doc = env.document ?? root.ownerDocument ?? globalThis.document;
  root.replaceChildren();

  root.append(
    el(doc, "p", "sub", "账号与存档"),
    el(doc, "h2", "", "设置"),
  );

  const errBox = el(doc, "p", "settings-error");
  errBox.style.cssText = "color:#ff5d6c;font-size:calc(12px + var(--fs-up));min-height:16px;margin:0;";
  root.append(errBox);

  const resetCard = el(doc, "div", "fc");
  resetCard.append(
    el(doc, "b", "", "重置恢复码"),
    el(doc, "span", "sub", "生成新恢复码并使旧恢复码与旧设备会话立即失效。"),
  );
  const resetBtn = el(doc, "button", "btn settings-reset", "重置恢复码");
  resetBtn.type = "button";
  resetCard.append(resetBtn);
  root.append(resetCard);

  const actions = el(doc, "div", "choice");
  const logoutBtn = el(doc, "button", "ghost settings-logout", "退出登录");
  logoutBtn.type = "button";
  const closeBtn = el(doc, "button", "ghost settings-close", "返回游戏");
  closeBtn.type = "button";
  actions.append(logoutBtn, closeBtn);
  root.append(actions);

  resetBtn.addEventListener("click", async () => {
    resetBtn.disabled = true;
    errBox.textContent = "";
    try {
      const { recoveryCode } = await api.resetCode();
      showRecoveryFullscreen(doc, recoveryCode, () => {}, env);
    } catch (e) {
      errBox.textContent = e instanceof ApiError ? `重置失败（${e.code}）` : "网络异常，请稍后再试";
    } finally {
      resetBtn.disabled = false;
    }
  });

  logoutBtn.addEventListener("click", async () => {
    logoutBtn.disabled = true;
    errBox.textContent = "";
    try {
      await api.logout();
      handlers.onLoggedOut();
    } catch (e) {
      errBox.textContent = e instanceof ApiError ? `退出失败（${e.code}）` : "网络异常，请稍后再试";
      logoutBtn.disabled = false;
    }
  });

  closeBtn.addEventListener("click", () => handlers.onClose());
}
