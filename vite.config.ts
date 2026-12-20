import { defineConfig } from "vitest/config";
export default defineConfig({
  // The production desktop has one entry chunk and no modulepreload links.
  build: { modulePreload: { polyfill: false } },
  server: { strictPort: true },
  test: { environment: "jsdom", include: ["src/**/*.test.tsx"] },
});
