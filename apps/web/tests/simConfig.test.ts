// installGameplayConfig：拉 /api/daijia/config、装两份配置、比对合成哈希（计划 1b 任务 6）。
import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { installGameplayConfig, type ConfigurableSim, type GameplayConfigResp } from "../../../games/daijia/web/core/simConfig";
import * as wasm from "../../../games/daijia/web/wasm/node/daijia.js";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..", "..");
const cityText = readFileSync(join(root, "platform", "config", "city.jsonc"), "utf8");
const gameText = readFileSync(join(root, "games", "daijia", "config", "daijia.jsonc"), "utf8");

/** 去掉 // 行注释（仓库里的两份配置的字符串值里没有 //，这里够用）。 */
function stripComments(src: string): string {
  return src
    .split("\n")
    .map((line) => {
      const i = line.indexOf("//");
      return i === -1 ? line : line.slice(0, i);
    })
    .join("\n");
}

/** 用仓库里两份配置拼一个和服务器形状一样的响应体（config 是合并默认值后的严格 JSON）。 */
function respBody(): GameplayConfigResp {
  return {
    simVersion: wasm.sim_version(),
    hash: wasm.config_hash(),
    city: { hash: "", config: JSON.parse(stripComments(cityText)) },
    game: { hash: "", config: JSON.parse(stripComments(gameText)) },
  };
}

function fakeSim(): ConfigurableSim & { installed: [string, string][] } {
  const installed: [string, string][] = [];
  return {
    installed,
    install_config(city: string, game: string) {
      installed.push([city, game]);
      return wasm.install_config(city, game);
    },
    config_hash: () => wasm.config_hash(),
    sim_version: () => wasm.sim_version(),
  };
}

describe("installGameplayConfig", () => {
  it("从 /api/daijia/config 拉两份配置装进去，哈希一致就返回合成哈希", async () => {
    const sim = fakeSim();
    const seenUrls: string[] = [];
    const fetchImpl = async (url: string) => {
      seenUrls.push(url);
      return new Response(JSON.stringify(respBody()));
    };
    const hash = await installGameplayConfig(sim, fetchImpl);
    expect(seenUrls).toEqual(["/api/daijia/config"]);
    expect(sim.installed).toHaveLength(1);
    // 装进去的就是响应体里的两份 config（JSON 序列化后逐字相等）
    expect(sim.installed[0]![0]).toBe(JSON.stringify(respBody().city.config));
    expect(sim.installed[0]![1]).toBe(JSON.stringify(respBody().game.config));
    expect(hash).toBe(wasm.config_hash());
  });

  it("哈希对不上直接拒绝开局", async () => {
    const sim = fakeSim();
    const bad = { ...respBody(), hash: "0000000000000000" };
    const fetchImpl = async () => new Response(JSON.stringify(bad));
    await expect(installGameplayConfig(sim, fetchImpl)).rejects.toThrow("游戏配置校验失败");
    // 拒绝之前两份配置还是装进去了（wasm 侧会报错拦住后续调用，页面提示刷新）
    expect(sim.installed).toHaveLength(1);
  });

  it("simVersion 不一致提示刷新", async () => {
    const sim = fakeSim();
    const bad = { ...respBody(), simVersion: wasm.sim_version() + 1 };
    const fetchImpl = async () => new Response(JSON.stringify(bad));
    await expect(installGameplayConfig(sim, fetchImpl)).rejects.toThrow("不一致，请刷新页面");
    expect(sim.installed).toHaveLength(0);
  });

  it("缺字段或非 JSON 都是格式错误", async () => {
    const sim = fakeSim();
    const noCity = { simVersion: wasm.sim_version(), hash: wasm.config_hash(), game: { hash: "", config: {} } };
    await expect(
      installGameplayConfig(sim, async () => new Response(JSON.stringify(noCity))),
    ).rejects.toThrow("格式不对");
    await expect(installGameplayConfig(sim, async () => new Response("不是 json"))).rejects.toThrow(
      "格式不对（不是 JSON）",
    );
  });
});
