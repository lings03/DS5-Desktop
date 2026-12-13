import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { VitePWA } from "vite-plugin-pwa";
import path from "path";
import pkg from "./package.json" with { type: "json" };

export default defineConfig({
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
    __SUPPORTED_FIRMWARE__: JSON.stringify(pkg.supportedFirmware),
  },
  // Cargo writes (and locks) build output there; the dev server has no business watching it.
  server: {
    watch: { ignored: ["**/src-tauri/**"] },
  },
  plugins: [
    react(),
    VitePWA({
      registerType: "prompt",
      includeAssets: ["pwa-icon.svg", "pwa-icon-small.svg", "pwa-192x192.png", "pwa-512x512.png"],
      manifest: {
        name: "DS5 Dongle",
        short_name: "DS5 Dongle",
        description: "Configuration for the DS5Dongle DualSense Bluetooth adapter.",
        theme_color: "#1d1d1f",
        background_color: "#f3f3f4",
        display: "standalone",
        start_url: ".",
        scope: ".",
        icons: [
          {
            src: "pwa-192x192.png",
            sizes: "192x192",
            type: "image/png",
            purpose: "any",
          },
          {
            src: "pwa-512x512.png",
            sizes: "512x512",
            type: "image/png",
            purpose: "any",
          },
          {
            src: "pwa-512x512.png",
            sizes: "512x512",
            type: "image/png",
            purpose: "maskable",
          },
          {
            src: "pwa-icon.svg",
            sizes: "any",
            type: "image/svg+xml",
            purpose: "any",
          },
        ],
      },
      workbox: {
        cleanupOutdatedCaches: true,
        globPatterns: ["**/*.{js,css,html,ico,png,svg,webp,woff2}"],
        navigateFallback: "index.html",
      },
    }),
  ],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },
});
