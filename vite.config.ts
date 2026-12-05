import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

function srcPath(sub: string) {
  return decodeURIComponent(new URL(`./src/${sub}`, import.meta.url).pathname).replace(
    /^\/([A-Za-z]:)/,
    "$1",
  );
}

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@app": srcPath("app"),
      "@pages": srcPath("pages"),
      "@features": srcPath("features"),
      "@entities": srcPath("entities"),
      "@shared": srcPath("shared"),
    },
  },
  test: {
    environment: "node",
    include: ["src/**/*.test.ts"],
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_"],
});
