/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import pkg from "./package.json" with { type: "json" };

// Tauri expects a fixed port, fail if that port is unavailable.
export default defineConfig(async () => ({
  plugins: [svelte(), tailwindcss()],
  // Surface the package version to the client bundle so the app can
  // print "v1.3.0" without us having to keep two copies in sync.
  define: {
    "import.meta.env.VITE_HOARD_VERSION": JSON.stringify(pkg.version),
    // `HOARD_DEBUG_TOOLS=1 pnpm build` keeps the dev panel (Ctrl+Shift+D) in a
    // built app, for the test copies on our own machines. A literal `false`
    // otherwise, so the panel is dropped from every build made for users.
    "import.meta.env.VITE_HOARD_DEBUG_TOOLS": JSON.stringify(process.env.HOARD_DEBUG_TOOLS === "1"),
  },
  // Tauri ignores everything not in src, make all paths relative so the
  // built bundle works when loaded via the file:// scheme.
  base: "./",
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // Covers for the browser preview (`src/console/dev/mock.ts`): a folder of
    // `<slug>.jpg` served over HTTP somewhere on this machine. Never in the repo.
    proxy: process.env.HOARD_MOCK_COVERS
      ? {
          "/mock-covers": {
            target: process.env.HOARD_MOCK_COVERS,
            changeOrigin: true,
            rewrite: (p: string) => p.replace(/^\/mock-covers/, ""),
          },
        }
      : undefined,
    // `HOARD_DEV_HOST` is the address the *app* will reach this dev server at,
    // for the split setup: Vite here, the Tauri window on another machine over
    // the LAN (or Tailscale), so a UI change is on screen without rebuilding
    // anything or copying the tree. Unset, it binds to localhost as always.
    host: process.env.HOARD_DEV_HOST ? true : false,
    hmr: {
      protocol: "ws",
      // Tauri expects HMR to point back at the dev server, which is this
      // machine's address as seen from wherever the window runs.
      host: process.env.HOARD_DEV_HOST ?? "localhost",
      port: 1421,
    },
    watch: {
      // Don't watch the Rust src or generated files.
      ignored: ["**/src-tauri/**", "**/target/**"],
    },
  },
  // `pnpm test`. The suites cover plain TypeScript (formatters, error mapping),
  // so they run in Node: no DOM to fake, and nothing calls into Tauri. Nothing
  // imports a `*.test.ts`, so none of it reaches the bundle.
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
}));
