#!/usr/bin/env node
// Packt Code + Datenkopie für die On-Policy-Aufnahme in Colab (colab_sampling.ipynb) als impala_sampling.tar.gz.
// Inhalt: web/, tools/serve.mjs, training/ (Skripte + Aufgaben, ohne data/), package.json, tool_defs_flat.json,
// seed.json (Datenkopie, privat – das Paket nie committen) und optional resample_ids.txt (nur diese Aufgaben).
// Aufruf: node training/pack_sampling.mjs --seed training/data/seed_<Datum>.json [--ids <Datei mit Komma-Liste>] [--out <Ziel.tar.gz>]
import { execFileSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdtempSync, readdirSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const arg = (k, d) => {
	const i = process.argv.indexOf(`--${k}`);
	return i > 0 ? process.argv[i + 1] : d;
};
const seed = arg("seed");
if (!seed || !existsSync(seed)) throw new Error("--seed <Datenkopie.json> fehlt");
const ids = arg("ids");
const out = resolve(arg("out", join(ROOT, "training", "data", "impala_sampling.tar.gz")));

const dir = mkdtempSync(join(tmpdir(), "impala-sampling-"));
try {
	// Nur Dateien aus Git: lokale Geheimnisse (web/.env, config.local.js) bleiben draußen.
	const tracked = execFileSync("git", ["ls-files", "-z", "web"], { cwd: ROOT, encoding: "utf8" }).split("\0").filter(Boolean);
	for (const f of tracked) if (existsSync(join(ROOT, f))) cpSync(join(ROOT, f), join(dir, f));
	cpSync(join(ROOT, "tools", "serve.mjs"), join(dir, "tools", "serve.mjs"));
	const training = join(ROOT, "training");
	for (const f of readdirSync(training)) {
		const p = join(training, f);
		if (statSync(p).isDirectory() ? /^tasks_v\d+$/.test(f) : /\.(mjs|js|json)$/.test(f))
			cpSync(p, join(dir, "training", f), { recursive: true });
	}
	copyFileSync(join(ROOT, "package.json"), join(dir, "package.json"));
	copyFileSync(join(ROOT, "core", "impala-ai", "src", "tool_defs_flat.json"), join(dir, "tool_defs_flat.json"));
	copyFileSync(seed, join(dir, "seed.json"));
	if (ids) copyFileSync(ids, join(dir, "resample_ids.txt"));
	// Relativer Pfad + cwd: Windows-tar (bsdtar) deutet „C:“ sonst als entfernten Rechner.
	execFileSync("tar", ["-czf", out, "-C", dir, "."], { stdio: "inherit" });
	console.log(`${out} (${(statSync(out).size / 2 ** 20).toFixed(1)} MB)${ids ? " mit resample_ids.txt" : ", alle Aufgaben"}`);
} finally {
	rmSync(dir, { recursive: true, force: true });
}
