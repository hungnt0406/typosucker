/// <reference types="vite/client" />
import { describe, expect, it } from "vitest";
import themeCss from "../../src/shared/theme.css?raw";
import resultCss from "../../src/shared/result.css?raw";
import panelCss from "../../src/panel/panel.css?raw";
import settingsCss from "../../src/settings/settings.css?raw";
import historyCss from "../../src/history/history.css?raw";
import panelTs from "../../src/panel/panel.ts?raw";
import settingsTs from "../../src/settings/settings.ts?raw";
import historyTs from "../../src/history/history.ts?raw";

// FR-021: the whole palette. Light first, then dark.
const PALETTE = [
  "#ffffff", "#fafafa", "#f4f4f5", "#e4e4e7", "#18181b", "#52525b", "#a1a1aa", "#475569", "#b42318", "#b4231814", "#15803d", "#47556966",
  "#18181b", "#1f1f23", "#27272a", "#34343a", "#f4f4f5", "#a1a1aa", "#71717a", "#94a3b8", "#f87171", "#f8717120", "#4ade80", "#94a3b866",
];

const files = {
  "theme.css": themeCss,
  "result.css": resultCss,
  "panel.css": panelCss,
  "settings.css": settingsCss,
  "history.css": historyCss,
};

describe("design tokens", () => {
  it.each(Object.entries(files))("%s uses only palette colours", (_name, css) => {
    const hex = css.match(/#[0-9a-f]{3,8}\b/gi) ?? [];
    for (const h of hex) expect(PALETTE, h).toContain(h.toLowerCase());
    expect(css).not.toMatch(/\b(rgba?|hsla?)\(/i);
  });

  it("theme.css defines every token, light and dark", () => {
    for (const t of ["bg", "surface", "surface-2", "border", "text", "text-2", "text-3", "accent", "accent-text", "wrong", "wrong-bg", "fix", "focus"]) {
      expect(themeCss, t).toMatch(new RegExp(`--${t}:\\s*#`));
    }
    for (const h of PALETTE) expect(themeCss.toLowerCase(), h).toContain(h);
    expect(themeCss).toMatch(/@media\s*\(prefers-color-scheme:\s*dark\)/);
    for (const t of ["space-1: 4px", "space-2: 8px", "space-3: 12px", "space-4: 16px", "space-5: 24px", "space-6: 32px", "radius: 6px"]) {
      expect(themeCss, t).toContain(`--${t}`);
    }
  });

  it.each(Object.entries(files))("%s has no shadows or gradients", (_name, css) => {
    expect(css).not.toMatch(/box-shadow|text-shadow|gradient/i);
  });

  it("theme.css has the shared classes", () => {
    for (const c of [".label", ".btn", ".btn.primary", ".tag", ".skeleton", ".spinner"]) expect(themeCss, c).toContain(c);
  });

  it.each([
    ["panel.ts", panelTs],
    ["settings.ts", settingsTs],
    ["history.ts", historyTs],
  ])("%s imports the shared theme", (_name, src) => {
    expect(src).toContain('import "../shared/theme.css"');
  });

  it.each([
    ["panel.ts", panelTs],
    ["history.ts", historyTs],
  ])("%s imports the styles of the rendered result", (_name, src) => {
    expect(src).toContain('import "../shared/result.css"');
  });
});
