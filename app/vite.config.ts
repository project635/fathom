import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Tauri serves the built files; in dev it points at this server.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  // fs.allow: the Terminal cheat sheet reads ../crates/fathom-core/src/offline/cheatsheet.json.
  server: { port: 1420, strictPort: true, fs: { allow: [".."] } },
  build: {
    // WebKitGTK in Debian 13 handles modern JS fine.
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
  },
});
