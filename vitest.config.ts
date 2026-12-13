import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    environment: "jsdom",
    include: ["tests/ui/**/*.test.ts"],
    // The panel test loads panel.css to check what the cascade really shows; the theme test reads every
    // stylesheet with ?raw, and Vitest gives an empty string for a CSS file it does not process.
    css: { include: [/\.css/] },
  },
});
