// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { DialogQueue, renderDispatcherDialog, type DialogItem } from "../../../games/daijia/web/hud/dialogQueue";

const item = (id: string, kind: DialogItem["kind"] = "incident"): DialogItem => ({
  id, kind, text: "t", primaryLabel: "ok", onPrimary: () => {},
});

describe("DialogQueue.onShow", () => {
  it("sync 里新出现的条目触发一次，重复 sync 不再触发", () => {
    const q = new DialogQueue();
    const seen: string[] = [];
    q.onShow = (it) => seen.push(it.id);
    q.sync([item("a"), item("b")]);
    q.sync([item("a"), item("b")]);
    expect(seen).toEqual(["a", "b"]);
    q.sync([item("a"), item("b"), item("c")]);
    expect(seen).toEqual(["a", "b", "c"]);
  });

  it("enqueue 同样触发，已处理又重新生成的条目不再触发", () => {
    const q = new DialogQueue();
    const onShow = vi.fn();
    q.onShow = onShow;
    q.enqueue(item("x"));
    expect(onShow).toHaveBeenCalledTimes(1);
    q.resolve("primary");
    q.sync([item("x")]);
    expect(onShow).toHaveBeenCalledTimes(1);
  });
});

describe("DialogQueue.onHead（语音只在对话框真正显示出来时出声）", () => {
  it("队列里排在后面的条目不触发，成为当前显示的那个才触发，重复渲染只触发一次", () => {
    const q = new DialogQueue();
    const seen: string[] = [];
    q.onHead = (it) => seen.push(it.id);
    q.sync([item("a"), item("b"), item("c")]);
    expect(seen).toEqual([]); // 只是入队，还没显示
    const root = document.createElement("div");
    renderDispatcherDialog(root, q, () => {});
    renderDispatcherDialog(root, q, () => {});
    expect(seen).toEqual(["a"]);
    q.resolve("primary");
    renderDispatcherDialog(root, q, () => {});
    expect(seen).toEqual(["a", "b"]);
  });

  it("关掉不答再重新打开，不会再次出声", () => {
    const q = new DialogQueue();
    const onHead = vi.fn();
    q.onHead = onHead;
    q.sync([item("a")]);
    const root = document.createElement("div");
    renderDispatcherDialog(root, q, () => {});
    q.dismiss();
    q.reopen();
    renderDispatcherDialog(root, q, () => {});
    expect(onHead).toHaveBeenCalledTimes(1);
  });
});
