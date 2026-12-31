import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { pathToFileURL } from "node:url";

const programs = ["animemoria-daemon", "animemoria-ui", "animemoria-native-host"];
const legalFile = /^(licen[sc]e|copying|notice)/i;
const forbidden = /^A?GPL-/i;

export const permits = (expression) => {
  const tokens = expression.replaceAll("/", " OR ").match(/\(|\)|[^\s()]+/g) ?? [];
  let position = 0;
  const take = (word) => tokens[position] === word && ++position > 0;
  const term = () => {
    if (take("(")) {
      const inner = either();
      take(")");
      return inner;
    }
    const allowed = !forbidden.test(tokens[position++]);
    if (take("WITH")) position += 1;
    return allowed;
  };
  const both = () => {
    let allowed = term();
    while (take("AND")) allowed = term() && allowed;
    return allowed;
  };
  const either = () => {
    let allowed = both();
    while (take("OR")) allowed = both() || allowed;
    return allowed;
  };
  return either();
};

export const linked = (metadata) => {
  const packages = new Map(metadata.packages.map((item) => [item.id, item]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const procedural = (id) => packages.get(id).targets.some((target) => target.kind.includes("proc-macro"));
  const seen = new Set();
  const visit = (id) => {
    if (seen.has(id) || procedural(id)) return;
    seen.add(id);
    for (const dependency of nodes.get(id).deps) {
      if (dependency.dep_kinds.some(({ kind }) => kind === null)) visit(dependency.pkg);
    }
  };
  metadata.workspace_members.filter((id) => programs.includes(packages.get(id).name)).forEach(visit);
  const own = new Set(metadata.workspace_members);
  return [...seen]
    .filter((id) => !own.has(id))
    .map((id) => packages.get(id))
    .sort((left, right) => `${left.name} ${left.version}`.localeCompare(`${right.name} ${right.version}`, "en"));
};

const legalTexts = (item) => {
  const directory = dirname(item.manifest_path);
  const names = readdirSync(directory, { withFileTypes: true })
    .filter((entry) => !entry.isDirectory() && legalFile.test(entry.name))
    .map((entry) => entry.name);
  if (item.license_file && !names.includes(item.license_file)) names.push(item.license_file);
  return names.sort().map((name) => ({ name, text: readFileSync(join(directory, name), "utf8").trimEnd() }));
};

const section = (item, texts) =>
  [
    "=".repeat(72),
    `${item.name} ${item.version}`,
    `License: ${item.license ?? "see the license file"}`,
    item.repository && `Repository: ${item.repository}`,
    item.authors.length > 0 && `Authors: ${item.authors.join(", ")}`,
    ...texts.map(({ name, text }) => `\n--- ${name} ---\n${text}`),
  ]
    .filter(Boolean)
    .join("\n");

const header =
  "For MIT or Apache-2.0 crates without their own license file, see the accompanying LICENSE-MIT and LICENSE-APACHE.";

export const render = (items) => {
  const sections = items.map((item) => {
    const texts = legalTexts(item);
    const terms = item.license ?? texts.map(({ text }) => text).join("\n");
    const allowed = item.license ? permits(terms) : !/GNU (AFFERO )?GENERAL PUBLIC LICENSE/i.test(terms);
    if (!allowed) throw new Error(`${item.name} ${item.version} is only available under the GPL or AGPL`);
    return section(item, texts);
  });
  return `${[header, ...sections].join("\n\n")}\n`;
};

const main = ([target, output]) => {
  if (!target || !output) throw new Error("usage: third-party-licenses.mjs <target> <output>");
  const metadata = execFileSync(
    "cargo",
    ["metadata", "--locked", "--filter-platform", target, "--format-version", "1"],
    { encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  );
  writeFileSync(output, render(linked(JSON.parse(metadata))));
};

if (import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
