import { defineConfig } from "vite";

// One HTML entry per window: panel (index), history, settings.
// Inputs are root-relative, so no node:path or __dirname (no Node types needed).
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    outDir: "dist",
    rollupOptions: {
      input: {
        index: "index.html",
        history: "history.html",
        settings: "settings.html",
      },
    },
  },
});
