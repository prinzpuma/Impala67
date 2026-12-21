// Führt die passenden Prüfungen gleichzeitig aus und zeigt nur Fehler ausführlich.
//   npm run check:changed   nur, was zu den Änderungen gegenüber origin/main passt (auch Uncommittetes)
//   npm run verify          alle JS-Prüfungen, ohne Rust (auch CI)
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const CORE = path.join(ROOT, "core");
const ALLE = process.argv.includes("--alle");

const git = (...args) => execFileSync("git", args, { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).split("\0").filter(Boolean);

function changedFiles() {
	let base = "origin/main";
	try { base = execFileSync("git", ["merge-base", "origin/main", "HEAD"], { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim(); } catch { base = "HEAD"; }
	return [...new Set([...git("diff", "--name-only", "--no-renames", "-z", base), ...git("ls-files", "--others", "--exclude-standard", "-z")])];
}

function run(name, cmd, args, cwd = ROOT) {
	const start = Date.now();
	return new Promise((resolve) => {
		let out = "";
		const child = spawn(cmd, args, { cwd, stdio: ["ignore", "pipe", "pipe"] });
		child.stdout.on("data", (d) => { out += d; });
		child.stderr.on("data", (d) => { out += d; });
		const done = (ok) => {
			console.log(`${ok ? "✔" : "✘"} ${name} (${((Date.now() - start) / 1000).toFixed(1)} s)`);
			if (!ok) console.log(out.trimEnd());
			resolve(ok);
		};
		child.on("error", (e) => { out += e.message; done(false); });
		child.on("close", (code) => done(code === 0));
	});
}

const node = (name, ...args) => () => run(name, process.execPath, args);
const tests = fs.readdirSync(path.join(ROOT, "test")).filter((f) => f.endsWith(".test.mjs")).map((f) => `test/${f}`);
const JS = [
	node("Tests", "--test", ...tests),
	node("Syntax", "test/check-syntax.mjs"),
	node("Offline-Cache", ".github/scripts/check-pwa-cache.mjs"),
	node("Versionen", ".github/scripts/check-version-sync.mjs"),
	node("WASM-Stand", ".github/scripts/check-core-build.mjs"),
	node("Parität", "tools/paritaet.mjs"),
];

const files = ALLE ? [] : changedFiles();
const touches = (...prefixes) => files.some((f) => prefixes.some((p) => f.startsWith(p)));
const jobs = ALLE || touches("web/", "server/", "test/", "core/", "tools/", ".github/scripts/", "package") ? [...JS]
	: touches("android/", "ios/", "docs/funktionen.json") ? [JS.at(-1)] : [];

// Geänderte Crates nacheinander: cargo sperrt core/target ohnehin, und so bleibt der Speicherbedarf klein.
const crates = [...new Set(files.map((f) => f.match(/^core\/(impala-[^/]+)\//)?.[1]).filter(Boolean))]
	.filter((c) => fs.existsSync(path.join(CORE, c, "Cargo.toml")));
if (crates.length) {
	const p = crates.flatMap((c) => ["-p", c]);
	jobs.push(async () => {
		const clippy = await run(`Clippy: ${crates.join(", ")}`, "cargo", ["clippy", ...p, "--all-targets", "--", "-D", "warnings"], CORE);
		return await run(`Rust-Tests: ${crates.join(", ")}`, "cargo", ["test", ...p], CORE) && clippy;
	});
}

if (!jobs.length) console.log("Keine Änderung, für die es eine Prüfung gibt.");
const results = await Promise.all(jobs.map((job) => job()));

if (touches("core/impala-ffi/src/") && !(touches("ios/Bindings/", "ios/Impala67/Core/Generated/") && touches("android/app/src/main/java/uniffi/")))
	console.log("Hinweis: impala-ffi geändert, Bindings nicht. Auch Doc-Kommentare zählen: npm run build:ios-core und npm run build:android-core.");
if (results.includes(false)) process.exitCode = 1;
