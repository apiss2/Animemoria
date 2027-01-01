import { spawnSync } from "node:child_process";

const { status, error } = spawnSync(
  "cargo",
  ["llvm-cov", "--workspace", "--locked", "--lcov", "--output-path", "target/lcov.info"],
  { stdio: "inherit", env: { ...process.env, RAYON_NUM_THREADS: "1" } },
);

if (error) throw error;
process.exit(status ?? 1);
