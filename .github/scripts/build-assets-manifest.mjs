// Baut web/assets.json: den SHA-256-Hash jeder App-Datei aus APP_FILES, gemessen
// am echten Deploy-Stand (nach set-version.mjs). Der Service Worker nutzt das
// Manifest beim Installieren: Dateien mit gleichem Hash kommen aus dem Cache der
// Vorversion statt neu geladen zu werden — ein Update lädt nur noch Geändertes.
// Läuft in deploy-pwa.yml; lokal gibt es die Datei bewusst nicht (dann lädt der
// Service Worker wie bisher alles).
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { fileURLToPath } from "node:url";

export function parseAppFiles(workerSource) {
	const block = workerSource.match(/const APP_FILES = \[([\s\S]*?)\];/);
	if (!block) throw new Error("APP_FILES fehlt in service-worker.js");
	// Kommentarzeilen ignorieren, damit keine Beispielpfade aus Text mitgezählt werden.
	const list = block[1].split("\n").filter((line) => !line.trim().startsWith("//")).join("\n");
	const files = [...list.matchAll(/["'](\.\/[^"']*)["']/g)].map((m) => m[1]);
	if (!files.length) throw new Error("APP_FILES ist leer");
	return files;
}

export function buildAssetsManifest(webDir) {
	const root = path.resolve(webDir);
	const workerPath = path.join(root, "service-worker.js");
	if (!fs.existsSync(workerPath)) throw new Error("service-worker.js fehlt in " + root);
	const files = parseAppFiles(fs.readFileSync(workerPath, "utf8"));

	const versionPath = path.join(root, "version.json");
	if (!fs.existsSync(versionPath)) throw new Error("version.json fehlt in " + root);
	const version = JSON.parse(fs.readFileSync(versionPath, "utf8")).version;
	if (!version) throw new Error("version.json hat keine Version");

	const hashes = {};
	for (const entry of files) {
		// "./" steht für die Startseite; der Server liefert dafür index.html aus.
		const rel = entry === "./" ? "index.html" : entry.replace(/^\.\//, "");
		const abs = path.join(root, rel);
		if (!fs.existsSync(abs) || !fs.statSync(abs).isFile()) {
			throw new Error("App-Datei fehlt im Build: " + entry);
		}
		hashes[entry] = crypto.createHash("sha256").update(fs.readFileSync(abs)).digest("hex");
	}

	const manifest = { version, files: hashes };
	fs.writeFileSync(path.join(root, "assets.json"), JSON.stringify(manifest, null, 1) + "\n");
	return manifest;
}

// Nur beim direkten Aufruf schreiben (Test importiert die Funktion).
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const manifest = buildAssetsManifest(process.argv[2] || "web");
	console.log(`assets.json geschrieben: ${Object.keys(manifest.files).length} Dateien, Version ${manifest.version}.`);
}
