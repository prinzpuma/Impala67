// Holt die Bilder aus einem Protokoll von „Ansichten“ zurück.
// Aufruf: gh api repos/<repo>/actions/jobs/<id>/logs > lauf.log && node tools/ansichten/aus-log.mjs lauf.log <ordner>
import fs from "node:fs";
import path from "node:path";

const [log, dir] = process.argv.slice(2);
fs.mkdirSync(dir, { recursive: true });
let name = null;
let parts = [];
for (const line of fs.readFileSync(log, "utf8").split(/\r?\n/)) {
	const text = line.replace(/^\S+Z /, "");
	if (text.startsWith("@@BILD ")) { name = path.basename(text.slice(7)); parts = []; }
	else if (text === "@@ENDE" && name) { fs.writeFileSync(path.join(dir, name), Buffer.from(parts.join(""), "base64")); console.log(name); name = null; }
	else if (name && text.startsWith("@@ ")) parts.push(text.slice(3));
}
