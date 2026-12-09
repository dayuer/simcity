// 网页版首页：系列名 + 每个剧本一张卡片，点卡片进剧本。
import { GAMES, HOME_SUBTITLE, HOME_TITLE } from "./games";

const CSS = `
#home{position:fixed;inset:0;z-index:50;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:18px;
  padding:24px 16px;box-sizing:border-box;background:var(--ink)}
#home h1{margin:0;font-family:var(--f-disp);font-weight:400;font-size:32px;color:var(--amber);letter-spacing:.04em}
#home .home-sub{margin:0 0 6px;color:var(--dim)}
#home .home-cards{display:flex;flex-direction:column;gap:12px;width:min(360px,100%)}
#home .home-card{display:block;width:100%;text-align:left;padding:14px 16px}
#home .home-card b{display:block;font-family:var(--f-disp);font-weight:400;font-size:22px;color:var(--text)}
#home .home-card span{display:block;margin-top:4px;color:var(--dim)}
`;

/** 在 root 里挂首页；点了某个剧本就把首页拆掉，再调 onPick(id)。 */
export function mountHome(root: HTMLElement, onPick: (id: string) => void): void {
  const style = document.createElement("style");
  style.textContent = CSS;
  const home = document.createElement("div");
  home.id = "home";
  const h1 = document.createElement("h1");
  h1.textContent = HOME_TITLE;
  const sub = document.createElement("p");
  sub.className = "home-sub";
  sub.textContent = HOME_SUBTITLE;
  const cards = document.createElement("div");
  cards.className = "home-cards";
  for (const g of GAMES) {
    const card = document.createElement("button");
    card.className = "px-panel home-card";
    card.dataset.game = g.id;
    const name = document.createElement("b");
    name.textContent = g.title;
    const blurb = document.createElement("span");
    blurb.textContent = g.blurb;
    card.append(name, blurb);
    card.addEventListener("click", () => {
      home.remove();
      style.remove();
      onPick(g.id);
    });
    cards.append(card);
  }
  home.append(h1, sub, cards);
  root.append(style, home);
}
