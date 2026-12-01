// Setzt die Versionsnummer in den PWA-Dateien.
// Wird nur im CI-Workflow ausgeführt und nicht zurück ins Repository committet.

import fs from "node:fs";

const version = process.argv[2];
// Release: MAJOR.MINOR.PATCH. Zwischenstände von main: MAJOR.MINOR.PATCH-dev.N (siehe deploy-pwa.yml).
if (!version || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?$/.test(version)) {
  console.error("Nutzung: node set-version.mjs <version>, z.B. 0.3.0 oder 0.3.1-dev.12");
  process.exit(1);
}

const pkgPath = "./package.json";
if (fs.existsSync(pkgPath)) {
  const pkg = JSON.parse(fs.readFileSync(pkgPath, "utf8"));
  pkg.version = version;
  fs.writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + "\n");
}

const versionPath = "./web/version.json";
const metadata = JSON.parse(fs.readFileSync(versionPath, "utf8"));
metadata.version = version;
metadata.updated = new Date().toISOString().slice(0, 10);
fs.writeFileSync(versionPath, JSON.stringify(metadata, null, 2) + "\n");

const updaterPath = "./web/updater.js";
let updater = fs.readFileSync(updaterPath, "utf8");
if (!/const BUILD_VERSION = "[^"]+"/.test(updater)) {
  console.error("BUILD_VERSION fehlt in web/updater.js");
  process.exit(1);
}
updater = updater.replace(/const BUILD_VERSION = "[^"]+"/, `const BUILD_VERSION = "${version}"`);
fs.writeFileSync(updaterPath, updater);

const workerPath = "./web/service-worker.js";
let worker = fs.readFileSync(workerPath, "utf8");
if (!/const CACHE = "impala67-v[^"]+"/.test(worker)) {
  console.error("CACHE fehlt in web/service-worker.js");
  process.exit(1);
}
worker = worker.replace(/const CACHE = "impala67-v[^"]+"/, `const CACHE = "impala67-v${version}"`);
fs.writeFileSync(workerPath, worker);

// Android-APKs gibt es nur zu Releases; versionCode kennt keine Zwischenstände.
// Schema ab 2.2.115 (vorher major*100000 + minor*1000 + patch, lokale Builds lagen darüber):
// Jeder Release liegt so über allen alten Codes; die letzte Ziffer bleibt für lokale Builds frei.
const gradlePath = "./android/app/build.gradle.kts";
if (fs.existsSync(gradlePath) && /^\d+\.\d+\.\d+$/.test(version)) {
  let gradle = fs.readFileSync(gradlePath, "utf8");
  const [major, minor, patch] = version.split(".").map(Number);
  const versionCode = major * 1000000 + minor * 10000 + patch * 10;
  gradle = gradle.replace(/versionCode\s*=\s*\d+/, `versionCode = ${versionCode}`);
  gradle = gradle.replace(/versionName\s*=\s*"[^"]+"/, `versionName = "${version}"`);
  fs.writeFileSync(gradlePath, gradle);
  console.log(`Android build.gradle gesetzt: versionCode ${versionCode}, versionName "${version}".`);
}

console.log(`PWA-Version ${version} gesetzt.`);
