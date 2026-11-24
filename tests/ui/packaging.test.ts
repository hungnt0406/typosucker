import { describe, expect, it } from "vitest";
import tauriConf from "../../src-tauri/tauri.conf.json";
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

  it("npm run build makes the full app bundle, npm run build:ui stays the web build", () => {
    expect(pkg.scripts.build).toBe("cargo tauri build");
    expect(pkg.scripts["build:ui"]).toBe("vite build");
  });
});
