import { createTwoFilesPatch } from "diff";
import { applyEdits, modify, parse, type ParseError } from "jsonc-parser";
import type { ConfigChangeItem } from "../../api/gameplayConfig";
import type { JsonValue } from "../../gen/serde_json/JsonValue";

export interface ConfigChangeRecord {
  path: string;
  segments: (string | number)[];
  oldValue: JsonValue;
  newValue: JsonValue;
}

function isPlainObject(val: unknown): val is Record<string, unknown> {
  return val !== null && typeof val === "object" && !Array.isArray(val);
}

function formatSegmentPath(segments: (string | number)[]): string {
  let out = "";
  for (const seg of segments) {
    if (typeof seg === "number") {
      out += `[${seg}]`;
    } else {
      out = out ? `${out}.${seg}` : seg;
    }
  }
  return out || "(root)";
}

function toJsonValue(val: unknown): JsonValue {
  if (val === undefined) return null;
  return val as JsonValue;
}

export function parseJsonc(text: string): Record<string, unknown> {
  const errors: ParseError[] = [];
  const parsed: unknown = parse(text, errors, { allowTrailingComma: true });
  if (errors.length > 0 || !isPlainObject(parsed)) {
    throw new Error("玩法配置 JSONC 解析失败，请检查文件格式");
  }
  return parsed;
}

/**
 * 递归对比原值与编辑后值，只输出真正发生变化的叶子路径或数组变更。
 * 未修改的字段（含带尾随零的浮点数格式）不会出现在变更列表中，从而保证原文绝对不动。
 */
export function diffConfigValues(
  original: unknown,
  edited: unknown,
  segments: (string | number)[] = [],
): ConfigChangeRecord[] {
  if (original === edited) {
    return [];
  }
  if (typeof original === "number" && typeof edited === "number" && Number.isNaN(original) && Number.isNaN(edited)) {
    return [];
  }

  if (isPlainObject(original) && isPlainObject(edited)) {
    const out: ConfigChangeRecord[] = [];
    const keys = new Set([...Object.keys(original), ...Object.keys(edited)]);
    for (const key of keys) {
      const hasOrig = Object.prototype.hasOwnProperty.call(original, key);
      const nextVal = edited[key];
      if (nextVal === undefined) {
        // @rjsf/antd 对未触碰或未填写的可选键可能产生 undefined，避免误删原文键
        continue;
      }
      const prevVal = hasOrig ? original[key] : undefined;
      out.push(...diffConfigValues(prevVal, nextVal, [...segments, key]));
    }
    return out;
  }

  if (Array.isArray(original) && Array.isArray(edited)) {
    if (original.length === edited.length) {
      const out: ConfigChangeRecord[] = [];
      for (let i = 0; i < original.length; i++) {
        out.push(...diffConfigValues(original[i], edited[i], [...segments, i]));
      }
      return out;
    }
    return [
      {
        path: formatSegmentPath(segments),
        segments,
        oldValue: toJsonValue(original),
        newValue: toJsonValue(edited),
      },
    ];
  }

  if (edited === undefined) {
    return [];
  }

  return [
    {
      path: formatSegmentPath(segments),
      segments,
      oldValue: toJsonValue(original),
      newValue: toJsonValue(edited),
    },
  ];
}

/**
 * 使用 jsonc-parser 的 modify + applyEdits 对原 JSONC 文本做定点局部改写，
 * 保留所有注释、空行与未修改字段的原始格式。
 */
export function applyJsoncChanges(
  originalText: string,
  originalData: unknown,
  editedData: unknown,
): { text: string; changes: ConfigChangeRecord[] } {
  const changes = diffConfigValues(originalData, editedData);
  let curText = originalText;
  for (const ch of changes) {
    const edits = modify(curText, ch.segments, ch.newValue, {
      formattingOptions: {
        tabSize: 2,
        insertSpaces: true,
        eol: "\n",
      },
    });
    curText = applyEdits(curText, edits);
  }
  return { text: curText, changes };
}

export function toChangeItems(changes: ConfigChangeRecord[]): ConfigChangeItem[] {
  return changes.map((c) => ({
    path: c.path,
    oldValue: c.oldValue,
    newValue: c.newValue,
  }));
}

export function buildUnifiedDiff(
  originalText: string,
  modifiedText: string,
  fileName = "config/gameplay.jsonc",
): string {
  if (originalText === modifiedText) {
    return "";
  }
  return createTwoFilesPatch(fileName, fileName, originalText, modifiedText, "main", "修改后", {
    context: 3,
  });
}
