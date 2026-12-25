import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  build: {
    outDir: "dist",
    sourcemap: false,
    emptyOutDir: true
  },
  server: {
    host: "127.0.0.1",
    port: 5178,
    proxy: {
      "/api": "http://127.0.0.1:7480",
      "/theme.css": "http://127.0.0.1:7480",
      "/mcp": "http://127.0.0.1:7480"
    }
  }
});
