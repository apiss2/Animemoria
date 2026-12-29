import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const HOST = "dev.animemoria.probe";
const REGISTRY = {
  chrome: `HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\${HOST}`,
  edge: `HKCU\\Software\\Microsoft\\Edge\\NativeMessagingHosts\\${HOST}`,
};

const [browser, executable, hostBinary, workDirectory, scale] = process.argv.slice(2);
if (!REGISTRY[browser] || !scale) {
  throw new Error("usage: drive.mjs <chrome|edge> <browser exe> <host exe> <work dir> <scale factor>");
}
const work = resolve(workDirectory);
mkdirSync(work, { recursive: true });

const child = spawn(
  executable,
  [
    "--remote-debugging-pipe",
    "--enable-unsafe-extension-debugging",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-features=CalculateNativeWinOcclusion",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    `--user-data-dir=${join(work, `${browser}-profile`)}`,
    `--force-device-scale-factor=${scale}`,
    "about:blank",
  ],
  { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
);
const [, , , input, output] = child.stdio;

const pending = new Map();
let buffered = "";
let lastId = 0;
output.setEncoding("utf8");
output.on("data", (chunk) => {
  const parts = (buffered + chunk).split("\0");
  buffered = parts.pop();
  for (const message of parts.map((part) => JSON.parse(part))) {
    const waiting = pending.get(message.id);
    if (!waiting) continue;
    pending.delete(message.id);
    if (message.error) waiting.reject(new Error(message.error.message));
    else waiting.resolve(message.result);
  }
});

function send(method, params = {}, sessionId) {
  const id = ++lastId;
  input.write(`${JSON.stringify({ id, method, params, sessionId })}\0`);
  return new Promise((done, reject) => pending.set(id, { resolve: done, reject }));
}

const manifest = join(work, `${browser}-${HOST}.json`);
try {
  const { id } = await send("Extensions.loadUnpacked", {
    path: resolve(import.meta.dirname, "extension"),
  });
  writeFileSync(
    manifest,
    JSON.stringify({
      name: HOST,
      description: "Animemoria probe",
      path: resolve(hostBinary),
      type: "stdio",
      allowed_origins: [`chrome-extension://${id}/`],
    }),
  );
  execFileSync("reg", ["add", REGISTRY[browser], "/ve", "/d", manifest, "/f"]);
  const { targetId } = await send("Target.createTarget", {
    url: `chrome-extension://${id}/probe.html`,
    newWindow: true,
  });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  let outcome = null;
  while (!outcome) {
    await new Promise((done) => setTimeout(done, 2000));
    const { result } = await send(
      "Runtime.evaluate",
      { expression: "JSON.stringify(globalThis.outcome ?? null)", returnByValue: true },
      sessionId,
    );
    outcome = JSON.parse(result.value ?? "null");
  }
  if (outcome.error) throw new Error(outcome.error);
  writeFileSync(join(work, `${browser}-${scale}.json`), JSON.stringify(outcome.results));
  console.log(`${outcome.results.length} patterns written`);
} finally {
  try {
    execFileSync("reg", ["delete", REGISTRY[browser], "/f"]);
  } catch (error) {
    console.error(`registry cleanup failed: ${error.message}`);
  }
  await send("Browser.close").catch((error) => console.error(error.message));
}
