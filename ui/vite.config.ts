import { resolve } from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  optimizeDeps: {
    exclude: ["@cicada/wallet"],
  },
  server: {
    fs: {
      allow: [resolve(import.meta.dirname, "..")],
    },
  },
  build: {
    target: "es2022",
  },
});
