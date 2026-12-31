import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { linked, permits, render } from "./third-party-licenses.mjs";

test("only expressions that force the GPL or AGPL are refused", () => {
  for (const expression of [
    "MIT",
    "MIT/Apache-2.0",
    "MIT OR GPL-3.0-only",
    "LGPL-2.1-or-later",
    "(MIT OR Apache-2.0) AND Unicode-3.0",
    "Apache-2.0 WITH LLVM-exception",
  ]) {
    assert.ok(permits(expression), expression);
  }
  for (const expression of [
    "GPL-2.0-only",
    "AGPL-3.0-or-later",
    "MIT AND GPL-3.0",
    "(GPL-2.0 OR AGPL-3.0) AND MIT",
    "GPL-2.0 WITH Classpath-exception-2.0",
  ]) {
    assert.ok(!permits(expression), expression);
  }
});

test("only normal dependencies of the shipped programs are listed", () => {
  const item = (name, kind = "lib") => ({ id: name, name, version: "1.0.0", targets: [{ kind: [kind] }] });
  const node = (id, ...deps) => ({ id, deps: deps.map(([pkg, kind]) => ({ pkg, dep_kinds: [{ kind }] })) });
  const metadata = {
    workspace_members: ["animemoria-ui", "animemoria-core", "tool"],
    packages: [
      item("animemoria-ui"),
      item("animemoria-core"),
      item("tool"),
      item("shared"),
      item("direct"),
      item("testing"),
      item("building"),
      item("derive", "proc-macro"),
      item("parser"),
      item("unrelated"),
    ],
    resolve: {
      nodes: [
        node(
          "animemoria-ui",
          ["animemoria-core", null],
          ["direct", null],
          ["testing", "dev"],
          ["building", "build"],
          ["derive", null],
        ),
        node("animemoria-core", ["shared", null]),
        node("tool", ["unrelated", null]),
        node("shared"),
        node("direct", ["shared", null]),
        node("testing"),
        node("building"),
        node("derive", ["parser", null]),
        node("parser"),
        node("unrelated"),
      ],
    },
  };
  assert.deepEqual(
    linked(metadata).map(({ name }) => name),
    ["direct", "shared"],
  );
});

test("license files are copied and a GPL crate stops the list", () => {
  const directory = mkdtempSync(join(tmpdir(), "animemoria-licenses-"));
  try {
    writeFileSync(join(directory, "LICENSE-MIT"), "permission text\n");
    const item = {
      name: "sample",
      version: "2.0.0",
      license: "MIT",
      license_file: null,
      repository: null,
      authors: [],
      manifest_path: join(directory, "Cargo.toml"),
    };
    const listed = render([item]);
    assert.match(listed.split("\n")[0], /LICENSE-MIT and LICENSE-APACHE/);
    assert.match(listed, /sample 2\.0\.0\nLicense: MIT\n/);
    assert.match(listed, /--- LICENSE-MIT ---\npermission text/);
    assert.ok(!listed.includes(directory));
    assert.throws(() => render([{ ...item, license: "GPL-3.0-only" }]), /sample 2\.0\.0/);
    writeFileSync(join(directory, "COPYING"), "GNU GENERAL PUBLIC LICENSE\n");
    assert.throws(() => render([{ ...item, license: null }]), /sample 2\.0\.0/);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
});
