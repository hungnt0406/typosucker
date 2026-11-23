import { resolve } from "node:path";
import { defineConfig } from "vite";

// One HTML entry per window: panel (index), history, settings.
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    outDir: "dist",
    rollupOptions: {
      input: {
        index: resolve(__dirname, "index.html"),
        history: resolve(__dirname, "history.html"),
        settings: resolve(__dirname, "settings.html"),
      },
    },
  },
});
