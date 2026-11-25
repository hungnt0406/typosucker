import { describe, expect, it } from "vitest";
import tauriConf from "../../src-tauri/tauri.conf.json";
import capability from "../../src-tauri/capabilities/default.json";
import pkg from "../../package.json";

describe("packaging", () => {
  it("lists the macOS and Linux bundle targets (FR-001)", () => {
    expect(tauriConf.bundle.targets).toEqual(["app", "dmg", "appimage", "deb"]);
  });

  it("ships every icon the bundle lists", () => {
    expect(tauriConf.bundle.icon).toEqual(
      expect.arrayContaining(["icons/icon.icns", "icons/icon.ico", "icons/128x128.png"]),
    );
  });

  it("makes the panel resizable with a minimum size", () => {
    const windows: Array<{ label: string; [k: string]: unknown }> = tauriConf.app.windows;
    const panel = windows.find((w) => w.label === "panel");
    expect(panel).toMatchObject({ resizable: true, minWidth: 400, minHeight: 300, width: 640, height: 720, decorations: false });
    expect(windows.find((w) => w.label === "history")?.minWidth).toBeUndefined();
  });

  it("allows the panel to be dragged", () => {
    expect(capability.permissions).toContain("core:window:allow-start-dragging");
  });

  it("npm run build makes the full app bundle, npm run build:ui stays the web build", () => {
    expect(pkg.scripts.build).toBe("cargo tauri build");
    expect(pkg.scripts["build:ui"]).toBe("vite build");
  });
});
