import { defineConfig } from "vitest/config";
export default defineConfig({
  build: {
    modulePreload: false,
    rollupOptions: { input: ["index.html", "launcher.html"] },
  },
  server: { strictPort: true },
  test: { environment: "jsdom", include: ["src/**/*.test.tsx"] },
});
