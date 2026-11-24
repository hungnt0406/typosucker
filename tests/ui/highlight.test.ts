import { describe, expect, it } from "vitest";
import { segments } from "../../src/panel/highlight";
import type { Mistake } from "../../src/types";

function mistake(start: number, end: number, wrong: string, located = true): Mistake {
  return { start, end, wrong, fix: "x", category: "c", explanations: {}, located };
}

describe("segments", () => {
  it("splits ASCII text with two mistakes into 5 segments in order", () => {
    const text = "She go to schol yesterday";
    const out = segments(text, [mistake(4, 6, "go"), mistake(10, 15, "schol")]);
    expect(out).toEqual([
      { text: "She ", mistakeIndex: null },
      { text: "go", mistakeIndex: 0 },
      { text: " to ", mistakeIndex: null },
      { text: "schol", mistakeIndex: 1 },
      { text: " yesterday", mistakeIndex: null },
    ]);
  });

  it("counts characters, not UTF-16 units: Vietnamese", () => {
    const text = "Tôi đi học hôm qua";
    // "hôm" starts at character 11 (the combining-free "ô" is one char).
    const start = Array.from(text).indexOf("h", 8);
    const out = segments(text, [mistake(start, start + 3, "hôm")]);
    expect(out.find((s) => s.mistakeIndex === 0)!.text).toBe("hôm");
    expect(out.map((s) => s.text).join("")).toBe(text);
  });

  it("counts characters, not UTF-16 units: Japanese and an emoji before the mistake", () => {
    const text = "😀 私は学校に行く";
    const chars = Array.from(text);
    const start = chars.indexOf("学");
    const out = segments(text, [mistake(start, start + 2, "学校")]);
    expect(out).toEqual([
      { text: "😀 私は", mistakeIndex: null },
      { text: "学校", mistakeIndex: 0 },
      { text: "に行く", mistakeIndex: null },
    ]);
  });

  it("ignores a mistake that is not located", () => {
    expect(segments("She go", [mistake(0, 0, "zzz", false)])).toEqual([{ text: "She go", mistakeIndex: null }]);
  });

  it("keeps the first of two overlapping mistakes", () => {
    const out = segments("abcdef", [mistake(1, 4, "bcd"), mistake(3, 5, "de")]);
    expect(out).toEqual([
      { text: "a", mistakeIndex: null },
      { text: "bcd", mistakeIndex: 0 },
      { text: "ef", mistakeIndex: null },
    ]);
  });

  it("returns one segment when there are no mistakes", () => {
    expect(segments("Fine text", [])).toEqual([{ text: "Fine text", mistakeIndex: null }]);
  });

  it("never throws on offsets past the end of the text", () => {
    const out = segments("abc", [mistake(2, 9, "c?")]);
    expect(out.map((s) => s.text).join("")).toBe("abc");
  });
});
