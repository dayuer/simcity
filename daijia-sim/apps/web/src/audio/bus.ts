import type { AudioSettings } from "./settings";

export interface Bus {
  ctx: AudioContext;
  master: GainNode;
  music: GainNode;
  sfx: GainNode;
  voice: GainNode;
  applySettings(s: AudioSettings): void;
}

export function createBus(ctx: AudioContext, s: AudioSettings): Bus {
  const master = ctx.createGain();
  const music = ctx.createGain();
  const sfx = ctx.createGain();
  const voice = ctx.createGain();
  music.connect(master);
  sfx.connect(master);
  voice.connect(master);
  master.connect(ctx.destination);

  const set = (node: GainNode, v: number) => node.gain.setTargetAtTime(v, ctx.currentTime, 0.02);
  const bus: Bus = {
    ctx, master, music, sfx, voice,
    applySettings(next) {
      set(master, next.muted ? 0 : 1);
      set(music, next.music);
      set(sfx, next.sfx);
      set(voice, next.voice);
    },
  };
  bus.applySettings(s);
  return bus;
}
