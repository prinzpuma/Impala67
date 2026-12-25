// Bedienung einer App im laufenden Emulator über adb und den Baum von uiautomator (Text oder contentDescription),
// also genau wie mit dem Finger. Gemeinsam für tools/ansichten (Bilder) und tools/leistung (Messung).
import { execFileSync } from "node:child_process";
import { sleep } from "./gemeinsam.mjs";

export const PKG = "org.impala67.app";
export const adb = (...args) => execFileSync("adb", args, { encoding: "utf8", maxBuffer: 256 << 20, stdio: ["ignore", "pipe", "pipe"] });
export const sh = (cmd) => adb("shell", cmd);

export function tree() {
	for (let i = 0; i < 4; i++) {
		try {
			sh("uiautomator dump /sdcard/ui.xml");
			const xml = sh("cat /sdcard/ui.xml");
			const nodes = [...xml.matchAll(/<node ([^>]*?)\/?>/g)].map((m) => {
				const at = (k) => (m[1].match(new RegExp(` ?${k}="([^"]*)"`)) || [])[1] || "";
				const [x1, y1, x2, y2] = (at("bounds").match(/\d+/g) || [0, 0, 0, 0]).map(Number);
				const text = (s) => s.replaceAll("&quot;", '"').replaceAll("&amp;", "&").replaceAll("&#10;", "\n");
				return { text: text(at("text")), desc: text(at("content-desc")), x1, y1, x2, y2 };
			});
			if (nodes.length > 3) return nodes;
		} catch { /* Oberfläche noch in Bewegung: gleich noch einmal */ }
	}
	throw new Error("Kein Bedienbaum");
}
export const matches = (n, label) => n.text === label || n.desc === label;
export const starts = (n, label) => n.text.startsWith(label) || n.desc.startsWith(label);
export async function tap(label, { last = false, wait = 900 } = {}) {
	const nodes = tree().filter((n) => n.x2 > n.x1 && n.y2 > n.y1);
	let hits = nodes.filter((n) => matches(n, label));
	if (!hits.length) hits = nodes.filter((n) => starts(n, label));
	if (!hits.length) {
		const seen = [...new Set(nodes.map((n) => n.desc || n.text).filter(Boolean))].join(" | ");
		throw new Error(`„${label}“ nicht gefunden. Sichtbar: ${seen.slice(0, 1500)}`);
	}
	const n = last ? hits.at(-1) : hits[0];
	sh(`input tap ${(n.x1 + n.x2) >> 1} ${(n.y1 + n.y2) >> 1}`);
	await sleep(wait);
}
export const sees = (label) => tree().some((n) => matches(n, label) || starts(n, label));
