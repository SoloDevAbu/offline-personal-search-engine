import { defineConfig } from "vitest/config";
export default defineConfig(({ mode }) => ({
  build: {
    modulePreload: false,
    rollupOptions: {
      input: [
        "index.html",
        "launcher.html",
        ...(mode === "probe" ? ["control.html"] : []),
      ],
    },
  },
  server: { strictPort: true },
  test: { environment: "jsdom", include: ["src/**/*.test.tsx"] },
}));
