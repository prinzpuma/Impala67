// Gemeinsames der Ansichten-Skripte: Schritte nacheinander ausführen, Fehler sammeln statt abbrechen.
import fs from "node:fs";

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** `views`: [Name, async () => {}] – nach jedem Schritt ein Bild. Scheitert einer, kommt trotzdem eines dazu. */
export async function runViews(views, { shot, reset, only }) {
	const failed = [];
	for (const [name, open] of views) {
		if (only && !only.some((part) => name.includes(part))) continue;
		try {
			await reset?.();
			await open();
			await shot(name);
			console.log(`✓ ${name}`);
		} catch (e) {
			failed.push(name);
			console.log(`✗ ${name}: ${e.message}`);
			await shot(`${name}-FEHLER`).catch(() => {});
		}
	}
	console.log(failed.length ? `Nicht erreicht: ${failed.join(", ")}` : "Alle Ansichten erreicht.");
	return failed;
}

/** `--name wert` aus der Befehlszeile. */
export function option(name, fallback) {
	const i = process.argv.indexOf(`--${name}`);
	return i > 0 ? process.argv[i + 1] : fallback;
}

export const outDir = (fallback) => {
	const dir = option("ziel", fallback);
	fs.mkdirSync(dir, { recursive: true });
	return dir;
};
export const only = () => option("nur", "").split(",").filter(Boolean);
