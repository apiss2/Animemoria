import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const server = fileURLToPath(new URL("..", import.meta.url));
const suffix = process.platform === "win32" ? ".exe" : "";
const daemon = join(server, "..", "target", "release", `animemoria-daemon${suffix}`);
const wrangler = join(server, "node_modules", "wrangler", "bin", "wrangler.js");
const environment = { ...process.env, WRANGLER_SEND_METRICS: "false", CI: "true" };

const freePort = () =>
  new Promise((resolve) => {
    const listener = createServer().listen(0, "127.0.0.1", () => {
      const { port } = listener.address();
      listener.close(() => resolve(port));
    });
  });

const stop = async (child) => {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const exited = new Promise((resolve) => child.once("exit", resolve));
  if (process.platform === "win32") execFileSync("taskkill", ["/pid", String(child.pid), "/t", "/f"]);
  else process.kill(-child.pid);
  await exited;
};

const start = (command, args) =>
  spawn(command, args, { cwd: server, env: environment, stdio: "ignore", detached: process.platform !== "win32" });

const eventually = async (check) => {
  for (let attempt = 0; attempt < 120; attempt += 1) {
    if (await check().catch(() => false)) return;
    await sleep(500);
  }
  assert.fail("timed out");
};

test("the client sends to a local server and can erase what it sent", { timeout: 180_000 }, async () => {
  assert.ok(existsSync(daemon), "build the release daemon first");
  const work = mkdtempSync(join(tmpdir(), "animemoria-e2e-"));
  const state = join(work, "server");
  const home = join(work, "home");
  const port = await freePort();
  const endpoint = `http://127.0.0.1:${port}`;
  const run = (...args) =>
    execFileSync(process.execPath, [wrangler, ...args, "--local", "--persist-to", state], {
      cwd: server,
      env: environment,
      encoding: "utf8",
    });
  const rows = (table) =>
    JSON.parse(run("d1", "execute", "animemoria-telemetry", "--json", "--command", `SELECT * FROM ${table}`))[0]
      .results;
  const erase = () => execFileSync(daemon, ["--home", home, "--delete-telemetry"], { encoding: "utf8" });
  const queue = () => new DatabaseSync(join(home, "data", "history.db"));
  const started = [];
  try {
    run("d1", "migrations", "apply", "animemoria-telemetry");
    const local = ["dev", "--port", String(port), "--persist-to", state, "--var", "IP_HASH_SALT:e2e"];
    started.push(start(process.execPath, [wrangler, ...local]));
    await eventually(async () => (await fetch(`${endpoint}/v1/events`)).status === 405);

    mkdirSync(join(home, "config"), { recursive: true });
    writeFileSync(
      join(home, "config", "settings.toml"),
      `telemetry_enabled = true\ntelemetry_endpoint = "${endpoint}"\n`,
    );
    assert.match(erase(), /削除しました/);

    const now = Date.now();
    const sent = {
      work_title: "通し確認",
      episode: "第1話",
      position_bucket: 30,
      service_id: "danime",
      capture_type: "screenshot",
      confidence: 0.95,
      app_version: "0.1.0",
      timestamp_hour: new Date(now - (now % 3_600_000)).toISOString().replace(".000Z", "Z"),
    };
    const database = queue();
    database
      .prepare("INSERT INTO telemetry_queue (payload, created_unix_ms) VALUES (?, ?)")
      .run(JSON.stringify(sent), now);
    database.close();

    const resident = start(daemon, ["--home", home]);
    started.push(resident);
    await eventually(async () => {
      const waiting = queue();
      try {
        return waiting.prepare("SELECT * FROM telemetry_queue").all().length === 0;
      } finally {
        waiting.close();
      }
    });
    await stop(resident);

    const [stored] = rows("raw_events");
    assert.match(stored.anonymous_id, /^[0-9a-f]{64}$/);
    assert.equal(stored.work_title, sent.work_title);
    assert.equal(stored.position_bucket, sent.position_bucket);
    assert.ok(existsSync(join(home, "data", "telemetry.key")));

    assert.match(erase(), /削除しました/);
    assert.deepEqual(rows("raw_events"), []);
    assert.ok(!existsSync(join(home, "data", "telemetry.key")));
  } finally {
    for (const child of started) await stop(child);
    await sleep(1000);
    rmSync(work, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  }
});
