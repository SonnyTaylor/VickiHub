import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath, URL } from "node:url";

// Tauri serves `dist/` (see tauri.conf.json -> build.frontendDist) and runs the
// dev server at 1420 when the window is started with `cargo tauri dev`.
export default defineConfig({
  // Tauri serves the built files from the app's own protocol: relative paths.
  base: "./",
  plugins: [react()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true, target: "chrome110" },
});
