/** Rust 引擎的 WASM 入口。先运行 `npm run wasm` 生成 src/wasm/。 */
export async function loadEngine() {
  const mod = await import('../wasm/daijia.js')
  await mod.default()
  const hash = mod.install_default_config()
  return { ticksPerNight: mod.night_ticks(), configHash: hash }
}
