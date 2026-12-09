import type { DistrictResp, ReportView, TurfView } from "../core/district/types";
import { MW, TS, type CityData } from "../../../../platform/web/src/city/city";
import { mapToScreen } from "./viewport";
import type { ZoneSlot } from "./zones";

/** 地图上的商圈标记（rw-spec §3：白天设重点 / 夜里点名调人的入口都在地图上）。 */
export interface ZoneMarker extends ZoneSlot {
  /** 白天：当前是重点商圈。 */
  focused?: boolean;
  /** 夜里：点名冷却剩余分钟（0 = 可点名）。 */
  cdLeftMin?: number;
  /** 夜里：商圈溢价倍数（>1 时画「×1.2」角标）。 */
  surge?: number;
}

export interface AccidentMarker {
  /** 事发格子。 */
  tile: number;
  heavy: boolean;
  claim: number;
}

export interface MapMarkerInput {
  city: CityData | null;
  unlocked: boolean;
  districtData: DistrictResp | null;
  myPlayerId: number | null;
  stolenReports: ReportView[];
  hasIncident: boolean;
  /** 商圈标记（传空数组则不画）。 */
  zones?: ZoneMarker[];
  /** 今晚已发生的事故（W4/DS-216/218）：事发格子上插一个红色的「!」。 */
  accidents?: AccidentMarker[];
  onSelectTurf: (turf: TurfView) => void;
  onSelectIncident: () => void;
  onSelectZone?: (z: ZoneMarker) => void;
}

interface PlacedMarker {
  el: HTMLElement;
  mapX: number;
  mapY: number;
  /** 有尺寸的是一块区域（左上角 + 宽高），没有的是一个点（中心）。 */
  mapW?: number;
  mapH?: number;
}

export class MapMarkersLayer {
  private placed: PlacedMarker[] = [];

  render(root: HTMLElement, input: MapMarkerInput, offsetX: number, offsetY: number, scale: number): void {
    const doc = root.ownerDocument;
    root.replaceChildren();
    this.placed = [];

    const city = input.city;
    if (!city) return;

    const stolenBySlot = new Map<number, ReportView>();
    for (const r of input.stolenReports) {
      if (r.won && !stolenBySlot.has(r.slot)) {
        stolenBySlot.set(r.slot, r);
      }
    }

    // 1. 突发事件黄「?」标记（放在总部驿站位置）
    if (input.hasIncident) {
      const hqTx = city.hq % MW;
      const hqTy = Math.floor(city.hq / MW);
      const mapX = (hqTx + 0.5) * TS;
      const mapY = (hqTy + 0.5) * TS;
      const btn = doc.createElement("button");
      btn.type = "button";
      btn.className = "map-marker marker-incident";
      btn.setAttribute("aria-label", "查看突发事件");
      const badge = doc.createElement("span");
      badge.className = "marker-pin marker-q num";
      badge.textContent = "?";
      btn.append(badge);
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        input.onSelectIncident();
      });
      root.append(btn);
      this.placed.push({ el: btn, mapX, mapY });
    }

    // 1.2 事故标记（W4）：事发的路面上插一个红「!」，伤人的写「伤人」
    if (input.accidents && input.accidents.length > 0) {
      for (const a of input.accidents) {
        const mapX = ((a.tile % MW) + 0.5) * TS;
        const mapY = (Math.floor(a.tile / MW) + 0.5) * TS;
        const el2 = doc.createElement("div");
        el2.className = "map-marker marker-accident";
        if (a.heavy) el2.classList.add("heavy");
        el2.setAttribute("aria-label", a.heavy ? "伤人事故" : "剐蹭事故");
        const pin = doc.createElement("span");
        pin.className = "marker-pin marker-exclaim num";
        pin.textContent = "!";
        const tag = doc.createElement("span");
        tag.className = "marker-tag marker-tag-red";
        tag.textContent = a.heavy ? "伤人" : "事故";
        el2.append(pin, tag);
        root.append(el2);
        this.placed.push({ el: el2, mapX, mapY });
      }
    }

    // 1.5 商圈标记（白天设重点 / 夜里点名调人；点开小面板）
    if (input.zones && input.zones.length > 0 && input.onSelectZone) {
      for (const z of input.zones) {
        // 不画小方块：整栋楼就是一个透明的点按区域；重点商圈描一圈青色边 + 「重点」小签
        const btn = doc.createElement("button");
        btn.type = "button";
        btn.dataset.zoneSlot = String(z.slot);
        btn.className = "zone-hit" + (z.focused ? " focused" : "") + ((z.cdLeftMin ?? 0) > 0 ? " cooling" : "");
        btn.setAttribute("aria-label", z.focused ? `${z.name}（重点商圈，点击管理）` : `${z.name}（点击引导司机）`);
        if (z.focused) {
          const tag = doc.createElement("span");
          tag.className = "zone-tag";
          tag.textContent = "重点";
          btn.append(tag);
        }
        if ((z.surge ?? 1) > 1) {
          const tag = doc.createElement("span");
          tag.className = "zone-tag surge";
          tag.textContent = `×${z.surge!.toFixed(1)}`;
          btn.append(tag);
        }
        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          input.onSelectZone!(z);
        });
        root.append(btn);
        this.placed.push({ el: btn, mapX: z.rect.x, mapY: z.rect.y, mapW: z.rect.w, mapH: z.rect.h });
      }
    }

    // 2. 第 3 章前不画任何地盘旗帜
    if (!input.unlocked || !input.districtData) {
      this.reposition(offsetX, offsetY, scale);
      return;
    }

    for (const turf of input.districtData.turfs) {
      const lot = city.lots[turf.slot];
      if (!lot) continue;
      const mapX = ((lot.x0 + lot.x1 + 1) / 2) * TS;
      const mapY = ((lot.y0 + lot.y1 + 1) / 2) * TS;
      const stolen = stolenBySlot.get(turf.slot);
      const isMine = input.myPlayerId !== null && turf.ownerId === input.myPlayerId;
      const isOther = turf.ownerId !== null && !isMine;

      if (stolen) {
        const btn = doc.createElement("button");
        btn.type = "button";
        btn.className = "map-marker marker-stolen";
        btn.setAttribute("aria-label", `${turf.name}被抢了`);
        const pin = doc.createElement("span");
        pin.className = "marker-pin marker-exclaim num";
        pin.textContent = "!";
        const tag = doc.createElement("span");
        tag.className = "marker-tag marker-tag-red";
        const shortName = turf.name.split("·")[1] ?? turf.name.split("·")[0] ?? turf.name;
        tag.textContent = `${shortName}被${stolen.attackerName}抢了`;
        btn.append(pin, tag);
        btn.addEventListener("click", (e) => {
          e.stopPropagation();
          input.onSelectTurf(turf);
        });
        root.append(btn);
        this.placed.push({ el: btn, mapX, mapY });
        continue;
      }

      if (!isMine && !isOther) continue;

      const btn = doc.createElement("button");
      btn.type = "button";
      btn.className = "map-marker " + (isMine ? "marker-mine" : "marker-other");
      btn.setAttribute("aria-label", `${turf.name} · ${isMine ? "我的地盘" : turf.ownerName ?? "他家"}`);
      const flag = doc.createElement("span");
      flag.className = "marker-flag " + (isMine ? "teal" : "red");
      const label = doc.createElement("span");
      label.className = "marker-tag " + (isMine ? "marker-tag-teal" : "marker-tag-red");
      label.textContent = isMine ? turf.name : turf.ownerName ?? "他家";
      btn.append(flag, label);
      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        input.onSelectTurf(turf);
      });
      root.append(btn);
      this.placed.push({ el: btn, mapX, mapY });
    }

    this.reposition(offsetX, offsetY, scale);
  }

  reposition(offsetX: number, offsetY: number, scale: number, scaleY = scale): void {
    for (const p of this.placed) {
      const pos = mapToScreen(p.mapX, p.mapY, offsetX, offsetY, scale, scaleY);
      p.el.style.left = `${Math.round(pos.x)}px`;
      p.el.style.top = `${Math.round(pos.y)}px`;
      if (p.mapW !== undefined && p.mapH !== undefined) {
        p.el.style.width = `${Math.round(p.mapW * scale)}px`;
        p.el.style.height = `${Math.round(p.mapH * scaleY)}px`;
      }
    }
  }
}
