import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url));
const size = (png) => {
  assert.equal(png.toString("latin1", 1, 4), "PNG");
  return [png.readUInt32BE(16), png.readUInt32BE(20), png[25]];
};

test("the Windows icon holds every size as an RGBA picture", () => {
  const icon = read("assets/animemoria.ico");
  const found = Array.from({ length: icon.readUInt16LE(4) }, (_, index) => {
    const entry = 6 + 16 * index;
    const start = icon.readUInt32LE(entry + 12);
    const image = icon.subarray(start, start + icon.readUInt32LE(entry + 8));
    assert.deepEqual(size(image), [icon[entry] || 256, icon[entry + 1] || 256, 6]);
    return icon[entry] || 256;
  });
  assert.deepEqual(found, [16, 24, 32, 48, 64, 128, 256]);
});

test("the macOS icon holds every size", () => {
  const icon = read("assets/AppIcon.icns");
  assert.equal(icon.toString("latin1", 0, 4), "icns");
  assert.equal(icon.readUInt32BE(4), icon.length);
  const found = new Set();
  for (let at = 8; at < icon.length; at += icon.readUInt32BE(at + 4)) {
    const entry = icon.subarray(at + 8, at + icon.readUInt32BE(at + 4));
    if (entry.toString("latin1", 1, 4) === "PNG") found.add(size(entry)[0]);
  }
  for (const wanted of [32, 64, 128, 256, 512, 1024]) assert.ok(found.has(wanted), `${wanted}`);
});

test("the extension declares icons of the stated sizes", () => {
  const { icons } = JSON.parse(read("extension/manifest.json"));
  assert.deepEqual(Object.keys(icons), ["16", "32", "48", "128"]);
  for (const [stated, path] of Object.entries(icons)) {
    assert.deepEqual(size(read(`extension/${path}`)), [Number(stated), Number(stated), 6]);
  }
});
