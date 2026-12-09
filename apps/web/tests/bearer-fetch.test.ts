import { describe, expect, it } from "vitest";
import { bearerFetch } from "../../../platform/web/src/base/bearerFetch";

describe("bearerFetch", () => {
  it("有 token 就带 Authorization 并保留原有头；没有就原样透传", async () => {
    const seen: (RequestInit | undefined)[] = [];
    const inner = async (_u: string, init?: RequestInit) => {
      seen.push(init);
      return new Response("{}");
    };
    let token: string | null = null;
    const f = bearerFetch(inner, () => token);
    await f("/api/daijia/cmd", { method: "POST", headers: { "Content-Type": "application/json" } });
    expect((seen[0]!.headers as Record<string, string>).authorization).toBeUndefined();
    token = "T1";
    await f("/api/daijia/cmd", { method: "POST", headers: { "Content-Type": "application/json" } });
    const h = seen[1]!.headers as Record<string, string>;
    expect(h.authorization).toBe("Bearer T1");
    expect(h["Content-Type"]).toBe("application/json");
    expect(seen[1]!.method).toBe("POST");
  });
});
