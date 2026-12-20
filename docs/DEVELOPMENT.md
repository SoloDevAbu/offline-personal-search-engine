# Development

From the root use pnpm dev for Vite or pnpm desktop:dev for Tauri (port 5173). Use cargo test for independent core and storage tests. pnpm lint, pnpm format:check and pnpm typecheck check source quality. Use cargo fmt and pnpm exec prettier --write . before review. pnpm build produces dist. pnpm build:desktop creates the optimized local binary without installers. Rebuild before manual testing after a probe because Cargo shares the executable path. See [testing](TESTING.md).
