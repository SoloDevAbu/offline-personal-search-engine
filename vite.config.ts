import { defineConfig } from "vitest/config";
export default defineConfig({
  server: { strictPort: true },
  test: { environment: "jsdom", include: ["src/**/*.test.tsx"] },
});
