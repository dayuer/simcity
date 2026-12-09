export interface AudioSettings {
  muted: boolean;
  music: number;
  sfx: number;
  voice: number;
}

export const DEFAULT_SETTINGS: AudioSettings = { muted: false, music: 0.5, sfx: 0.8, voice: 0.9 };

const KEY = "yeying.audio.v1";

function vol(v: unknown, fallback: number): number {
  return typeof v === "number" && Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : fallback;
}

export function loadSettings(): AudioSettings {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return { ...DEFAULT_SETTINGS };
    const p = JSON.parse(raw) as Record<string, unknown>;
    return {
      muted: typeof p.muted === "boolean" ? p.muted : DEFAULT_SETTINGS.muted,
      music: vol(p.music, DEFAULT_SETTINGS.music),
      sfx: vol(p.sfx, DEFAULT_SETTINGS.sfx),
      voice: vol(p.voice, DEFAULT_SETTINGS.voice),
    };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

export function saveSettings(s: AudioSettings): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(s));
  } catch {
    /* 存不了就算了：本次会话仍然生效 */
  }
}
