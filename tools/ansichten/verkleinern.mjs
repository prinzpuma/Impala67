// Macht aus den PNG-Bildern kleine WebP-Dateien. Mit --log stehen sie zusätzlich als Base64 im Protokoll:
// Cloud-Sitzungen erreichen den Speicher der GitHub-Artefakte nicht, das Protokoll schon (lesen: aus-log.mjs).
// Aufruf: node tools/ansichten/verkleinern.mjs <ordner> [--log]   (braucht `npm install --no-save sharp`)
import fs from "node:fs";
import path from "node:path";
import sharp from "sharp";

const dir = process.argv[2];
for (const name of fs.readdirSync(dir).filter((f) => f.endsWith(".png"))) {
	const file = path.join(dir, name);
	const small = await sharp(file).resize({ width: 1600, height: 1600, fit: "inside", withoutEnlargement: true }).webp({ quality: 78 }).toBuffer();
	fs.writeFileSync(file.replace(/\.png$/, ".webp"), small);
	fs.rmSync(file);
	if (!process.argv.includes("--log")) continue;
	const text = small.toString("base64");
	console.log(`@@BILD ${name.replace(/\.png$/, ".webp")}`);
	for (let i = 0; i < text.length; i += 4000) console.log(`@@ ${text.slice(i, i + 4000)}`);
	console.log("@@ENDE");
}
