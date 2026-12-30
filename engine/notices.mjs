import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const cargo = (...args) => execFileSync("cargo", args, { cwd: import.meta.dirname, encoding: "utf8", maxBuffer: 1 << 28 });
const bundled = new Set(cargo("tree", "--locked", "-e", "normal", "--target", "all", "--prefix", "none", "--format", "{p}").split("\n").map((line) => line.split(" ").slice(0, 2).join(" ")));
const packages = JSON.parse(cargo("metadata", "--locked", "--format-version", "1")).packages.filter((p) => p.source && bundled.has(`${p.name} v${p.version}`));
const texts = (p) => {
  const folder = dirname(p.manifest_path);
  const kept = join(import.meta.dirname, "licences", p.name);
  if (existsSync(kept)) return [readFileSync(kept, "utf8").trim()];
  return readdirSync(folder).filter((f) => /^(licen[cs]e|copying|notice|unlicense)/i.test(f)).map((f) => readFileSync(join(folder, f), "utf8").replaceAll("\r\n", "\n").trim());
};
const parts = packages.sort((a, b) => a.name.localeCompare(b.name)).map((p) => [`## ${p.name} ${p.version}`, `Licence: ${p.license}. ${p.repository ?? ""}`, ...texts(p).map((t) => "```text\n" + t + "\n```")].join("\n\n"));
writeFileSync(join(import.meta.dirname, "../plugins/twice-told/THIRD-PARTY-NOTICES.md"), ["# Third-party notices", "The bundled executables contain these packages.", ...parts].join("\n\n") + "\n");
for (const p of packages) console.log(p.name, p.version, p.license, texts(p).length);
