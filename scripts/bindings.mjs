// The UI's types for what the desktop shell sends are generated from the shell's Rust types (ts-rs).
//
//   node scripts/bindings.mjs          write them to src/lib/bindings
//   node scripts/bindings.mjs --check  fail if src/lib/bindings is not what the Rust types say (for CI)
//
// The check generates into a temporary folder and compares, so it needs no git and changes nothing.
import { spawnSync } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const target = join(root, "src", "lib", "bindings");
const check = process.argv.includes("--check");
const out = check ? mkdtempSync(join(tmpdir(), "firevoice-bindings-")) : target;

function generate(dir) {
  if (!check) rmSync(dir, { recursive: true, force: true }); // a type removed in Rust disappears here too
  const r = spawnSync("cargo", ["test", "--quiet", "--workspace", "export_bindings"], {
    cwd: join(root, "src-tauri"),
    env: { ...process.env, TS_RS_EXPORT_DIR: dir },
    stdio: ["ignore", "inherit", "inherit"],
  });
  if (r.status !== 0) {
    console.error("cargo test export_bindings failed");
    process.exit(r.status ?? 1);
  }
}

const list = (dir) => {
  try {
    return readdirSync(dir).filter((f) => f.endsWith(".ts")).sort();
  } catch {
    return [];
  }
};

generate(out);
if (!check) {
  console.log(`wrote ${list(target).length} types to src/lib/bindings`);
  process.exit(0);
}

// line endings aside: git may check these files out with CRLF on Windows
const text = (p) => readFileSync(p, "utf8").replace(/\r\n/g, "\n");

const want = list(out);
const have = list(target);
const problems = [
  ...want.filter((f) => !have.includes(f)).map((f) => `missing: ${f}`),
  ...have.filter((f) => !want.includes(f)).map((f) => `no longer in Rust: ${f}`),
  ...want.filter((f) => have.includes(f) && text(join(out, f)) !== text(join(target, f))).map((f) => `out of date: ${f}`),
];
rmSync(out, { recursive: true, force: true });
if (problems.length) {
  console.error(`src/lib/bindings does not match the Rust types:\n  ${problems.join("\n  ")}\nRun: node scripts/bindings.mjs`);
  process.exit(1);
}
console.log(`src/lib/bindings matches the Rust types (${want.length} types)`);
