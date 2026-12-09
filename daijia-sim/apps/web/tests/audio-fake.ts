/** 假的 AudioContext：只记录"建了多少节点、启动了多少个振荡器"，不出声。 */
function param(initial = 0) {
  return {
    value: initial,
    setValueAtTime: function (v: number) { this.value = v; return this; },
    linearRampToValueAtTime: function (v: number) { this.value = v; return this; },
    exponentialRampToValueAtTime: function (v: number) { this.value = v; return this; },
    setTargetAtTime: function (v: number) { this.value = v; return this; },
    cancelScheduledValues: function () { return this; },
  };
}

export class FakeAudioContext {
  currentTime = 0;
  sampleRate = 48000;
  state: "running" | "suspended" = "suspended";
  destination = { connect() {} };
  oscStarts = 0;
  sourceStarts = 0;
  gains: unknown[] = [];
  resume() { this.state = "running"; return Promise.resolve(); }
  suspend() { this.state = "suspended"; return Promise.resolve(); }
  createGain() {
    const g = { gain: param(1), connect(n: unknown) { return n; }, disconnect() {} };
    this.gains.push(g);
    return g;
  }
  createOscillator() {
    const self = this;
    return {
      type: "square" as OscillatorType,
      frequency: param(440),
      connect(n: unknown) { return n; },
      start() { self.oscStarts += 1; },
      stop() {},
    };
  }
  createBiquadFilter() {
    return { type: "lowpass" as BiquadFilterType, frequency: param(1000), Q: param(1), connect(n: unknown) { return n; } };
  }
  createBuffer(_ch: number, len: number) {
    return { getChannelData: () => new Float32Array(len), length: len };
  }
  /** 所有 createBufferSource 建出来的源（测试用来触发 onended）。 */
  sources: { buffer: unknown; loop: boolean; onended: (() => void) | null }[] = [];
  createBufferSource() {
    const self = this;
    const src = {
      buffer: null as unknown, loop: false, onended: null as (() => void) | null,
      connect(n: unknown) { return n; },
      start() { self.sourceStarts += 1; },
      stop() {},
    };
    this.sources.push(src);
    return src;
  }
}

export function fakeCtxFactory() {
  const ctxs: FakeAudioContext[] = [];
  return {
    ctxs,
    create: () => {
      const c = new FakeAudioContext();
      ctxs.push(c);
      return c as unknown as AudioContext;
    },
  };
}
