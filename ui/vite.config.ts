/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // The help panel bundles docs/user-guide.md, which is outside ui/.
  server: { port: 1420, strictPort: true, fs: { allow: [".."] } },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    target: "es2022",
    sourcemap: true,
    // Two programs share this UI: CardForge (index.html) and CardForge Player (player.html).
    rollupOptions: {
      input: {
        main: "index.html",
        player: "player.html",
      },
    },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    globals: true,
    // The usual 5 s are too few for a long typing flow while GitHub's Windows
    // runner is busy. A test that hangs still fails.
    testTimeout: 15000,
    // The styles read their colors from a style sheet (hub/styles.ts).
    css: { include: [/\?raw/] },
  },
});
