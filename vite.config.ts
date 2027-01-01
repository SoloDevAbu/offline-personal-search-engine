import { defineConfig } from "vitest/config";
export default defineConfig(({ mode, command }) => ({
  esbuild:
    command === "build"
      ? {
          jsx: "transform",
          jsxFactory: "createElement",
          jsxFragment: "Fragment",
          tsconfigRaw: { compilerOptions: { jsx: "react" } },
        }
      : {},
  plugins: [
    {
      name: "react-factory",
      apply: "build",
      enforce: "pre",
      transform(code, id) {
        if (id.endsWith(".tsx"))
          return (
            'import {createElement,Fragment} from "/src/jsx-runtime";' + code
          );
      },
    },
  ],
  build: {
    minify: "terser",
    // Keep public React APIs, DOM properties, IPC and persistence keys intact.
    // Private reconciler records stay inside the production client chunk.
    // Recheck this allow-list when upgrading React DOM.
    terserOptions: {
      mangle: {
        properties: {
          regex:
            /^(memoizedState|stateNode|memoizedProps|pendingProps|subtreeFlags|childLanes|alternate|sibling|lanes|updateQueue|containerInfo|pendingLanes|suspendedLanes|pingedLanes|entangledLanes|expiredLanes|warmLanes|hiddenUpdates|dehydrated|cachePool|baseState|baseQueue|lastRenderedState|lastRenderedReducer|callbackNode|callbackPriority|firstContext|nextEffect|lastEffect|elementType|actualStartTime|retryLane|_visibility|pendingContext|finishedWork|expirationTimes|retryCache|interleaved|treeContext|entanglements|pooledCache|renderingStartTime)$/,
          keep_quoted: true,
        },
      },
      ecma: 2020,
      module: true,
      compress: { passes: 3 },
      format: { comments: /@license/ },
    },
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
