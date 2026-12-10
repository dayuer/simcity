import { describe, expect, it } from "vitest";
import { GameApi } from "../../../games/daijia/web/core/api/client";

const memStore = () => {
  const m = new Map<string, string>();
  return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
};

describe("GameApi Bearer", () => {
  it("有 token 带 Authorization，没有就不带", async () => {
    const seen: (Record<string, string> | undefined)[] = [];
    let token: string | null = null;
    const api = new GameApi({
      fetch: async (_u, init) => {
        seen.push(init?.headers as Record<string, string>);
        return new Response("{}", { status: 200 });
      },
      store: memStore(),
      simVersion: 1,
      getToken: () => token,
    });
    await api.request("GET", "/api/me");
    token = "T";
    await api.request("GET", "/api/me");
    expect(seen[0]?.authorization).toBeUndefined();
    expect(seen[1]?.authorization).toBe("Bearer T");
  });
});
