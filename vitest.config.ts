import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    environment: "jsdom",
    include: ["tests/ui/**/*.test.ts"],
    // The panel test loads panel.css to check what the cascade really shows.
    css: { include: [/panel\.css/] },
  },
});
