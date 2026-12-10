#!/usr/bin/env node
// Kennzahlen der FFI-Hülle (docs/FFI-ZIELBILD.md) als Beleg für den Umbau.
//   node tools/ffi-bericht.mjs <name>            misst und schreibt docs/ffi-umbau/<name>.json
//   node tools/ffi-bericht.mjs <name> --tests    zusätzlich cargo test + clippy für den Kern
//   node tools/ffi-bericht.mjs --vergleich vorher nachher   Tabelle als Markdown
import { execSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const ROOT = join(import.meta.dirname, "..");
const FFI = join(ROOT, "core", "impala-ffi", "src");
const OUT = join(ROOT, "docs", "ffi-umbau");

function walk(dir, ext, skip = /[\\/](Generated|uniffi|build|target)[\\/]/) {
  const out = [];
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (skip.test(p + "/")) continue;
    if (statSync(p).isDirectory()) out.push(...walk(p, ext, skip));
    else if (p.endsWith(ext)) out.push(p);
  }
  return out;
}

/** Produktionscode einer Rust-Datei: alles vor dem ersten `#[cfg(test)]`; Testdateien zählen ganz als Test. */
function split(file) {
  const text = readFileSync(file, "utf8").replace(/\r\n/g, "\n");
  // Testdateien: `*_tests.rs` und ausgelagerte Testmodule `src/<modul>/tests.rs`.
  if (/(_tests|[\\/]tests)\.rs$/.test(file)) return { prod: "", test: text };
  const cut = text.indexOf("#[cfg(test)]");
  return cut < 0 ? { prod: text, test: "" } : { prod: text.slice(0, cut), test: text.slice(cut) };
}

const lines = (s) => (s ? s.split("\n").length - 1 : 0);
const count = (s, re) => (s.match(re) || []).length;
const camel = (s) => s.replace(/_([a-z0-9])/g, (_, c) => c.toUpperCase());

function messen() {
  const files = walk(FFI, ".rs");
  const perFile = {};
  let prodAll = "";
  let testAll = "";
  for (const f of files) {
    const { prod, test } = split(f);
    perFile[relative(FFI, f).replace(/\\/g, "/")] = lines(prod);
    prodAll += prod;
    testAll += test;
  }
  const exports = [...new Set([...prodAll.matchAll(/^\s*pub fn (\w+)/gm)].map((m) => m[1]))];
  const kt = walk(join(ROOT, "android", "app", "src"), ".kt").map((f) => readFileSync(f, "utf8")).join("\n");
  const sw = walk(join(ROOT, "ios", "Impala67"), ".swift").map((f) => readFileSync(f, "utf8")).join("\n");
  const used = (src, n) => new RegExp(`\\b${camel(n)}\\b`).test(src);
  const ungenutzt = exports.filter((n) => !used(kt, n) && !used(sw, n));
  const appDispatch = count(kt, /\bdispatch\(\s*"/g) + count(sw, /\bdispatch\(kind:/g);
  const gross = Object.entries(perFile).filter(([, n]) => n > 300).sort((a, b) => b[1] - a[1]);
  return {
    datum: new Date().toISOString().slice(0, 10),
    zeilen_produktion: lines(prodAll),
    zeilen_tests: lines(testAll),
    dateien: files.length,
    dateien_ueber_300: gross.length,
    groesste_dateien: Object.fromEntries(gross.slice(0, 10)),
    json_payloads: count(prodAll, /json!\(\s*\{/g),
    unwrap_produktion: count(prodAll, /\.unwrap\(\)|\.expect\(/g),
    too_many_arguments: count(prodAll, /too_many_arguments/g),
    exporte: exports.length,
    exporte_ungenutzt: ungenutzt.length,
    app_dispatch_aufrufe: appDispatch,
    rust_tests: count(prodAll + testAll, /#\[test\]/g),
  };
}

function cargo(cmd) {
  try {
    return { ok: true, out: execSync(cmd, { cwd: join(ROOT, "core"), encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }) };
  } catch (e) {
    return { ok: false, out: `${e.stdout || ""}${e.stderr || ""}` };
  }
}

function testlauf() {
  // Ohne Beispiele: Mehrere Crates haben ein Beispiel `bench`, das unter Windows beim parallelen Linken kollidiert.
  const t = cargo("cargo test --workspace --exclude impala-wasm --lib --tests --no-fail-fast");
  const sum = (re) => [...t.out.matchAll(re)].reduce((a, m) => a + Number(m[1]), 0);
  const c = cargo("cargo clippy --workspace --exclude impala-wasm --all-targets -- -D warnings");
  return {
    tests_bestanden: sum(/(\d+) passed/g),
    tests_fehlgeschlagen: sum(/(\d+) failed/g),
    tests_ok: t.ok,
    clippy_ok: c.ok,
  };
}

function vergleich(a, b) {
  const A = JSON.parse(readFileSync(join(OUT, `${a}.json`), "utf8"));
  const B = JSON.parse(readFileSync(join(OUT, `${b}.json`), "utf8"));
  const rows = [`| Kennzahl | ${a} | ${b} |`, "|---|---|---|"];
  for (const k of Object.keys({ ...A, ...B })) {
    if (typeof (A[k] ?? B[k]) === "object") continue;
    rows.push(`| ${k} | ${A[k] ?? "–"} | ${B[k] ?? "–"} |`);
  }
  console.log(rows.join("\n"));
}

const args = process.argv.slice(2);
if (args[0] === "--vergleich") {
  vergleich(args[1], args[2]);
} else {
  const name = args.find((a) => !a.startsWith("--"));
  if (!name) {
    console.error("Aufruf: node tools/ffi-bericht.mjs <name> [--tests] | --vergleich <a> <b>");
    process.exit(1);
  }
  const data = { ...messen(), ...(args.includes("--tests") ? testlauf() : {}) };
  if (!existsSync(OUT)) mkdirSync(OUT, { recursive: true });
  writeFileSync(join(OUT, `${name}.json`), JSON.stringify(data, null, 2) + "\n");
  console.log(JSON.stringify(data, null, 2));
}
