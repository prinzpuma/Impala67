"use strict";
// Dateien: Downloads, ZIP, FileReader, Bildauswahl, Base64 (über U.download/U.zip/U.readAsText/…).

// Gemeinsamer Download-Helfer für download/downloadText/downloadBlob. Ergebnis { success }.
async function save(name, blob) {
	const a = document.createElement("a");
	a.href = URL.createObjectURL(blob);
	a.download = name;
	a.click();
	setTimeout(() => URL.revokeObjectURL(a.href), 5000);
	return { success: true };
}
export const download = (name, text) => save(name, new Blob([text], { type: "application/json" }));
// Generischer Text-Download (z.B. für angehängte lange Texte aus dem Chat)
export const downloadText = (name, text) => save(name, new Blob([text], { type: "text/plain" }));
export const downloadBlob = (name, blob) => save(name, blob);

// Excel, Word und Co. legen zum Text zusätzlich ein Bild davon in die Zwischenablage: gemeint ist der Text.
export function isRichTextPaste(data) {
	const items = [...(data?.items || [])].filter((item) => item.kind === "file");
	return items.length > 0 && items.every((item) => item.type.startsWith("image/")) &&
		!!data.getData("text/html") && !!data.getData("text/plain").trim();
}

// ---- Minimaler ZIP-Writer (Methode "Store", ohne Kompression, ohne Bibliothek) ----
// Für Workspace-Exporte: files = [{ name, text }] → ZIP-Blob.
let crcTable = null;
export function crc32(bytes) {
	let table = crcTable;
	if (!table) {
		table = crcTable = new Int32Array(256);
		for (let n = 0; n < 256; n++) {
			let c = n;
			for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1;
			table[n] = c;
		}
	}
	let crc = -1;
	for (let i = 0; i < bytes.length; i++) crc = (crc >>> 8) ^ table[(crc ^ bytes[i]) & 0xff];
	return (crc ^ -1) >>> 0;
}

export function zip(files) {
	// FIX: defensiv gegen ungültige Eingaben (z.B. undefined) statt hartem Crash.
	const list = Array.isArray(files) ? files : [];
	const enc = new TextEncoder();
	const num = (n, len) => { const a = new Uint8Array(len); for (let i = 0; i < len; i++) a[i] = (n >>> (8 * i)) & 0xff; return a; };
	const chunks = [];
	const central = [];
	let offset = 0;
	for (const f of list) {
		const nameB = enc.encode(f.name);
		const data = typeof f.text === "string" ? enc.encode(f.text) : new Uint8Array(f.text);
		const crc = crc32(data);
		// FIX: Bit 11 (0x0800) im General-Purpose-Flag setzen — Dateinamen sind UTF-8-kodiert.
		// Ohne das Flag interpretieren Entpacker die Namen als CP437: Umlaute (Seiten-/
		// Stapel-Namen wie "Prüfung.md") kamen als Zeichensalat an.
		chunks.push(num(0x04034b50, 4), num(20, 2), num(0x0800, 2), num(0, 2), num(0, 2), num(0, 2),
			num(crc, 4), num(data.length, 4), num(data.length, 4), num(nameB.length, 2), num(0, 2), nameB, data);
		central.push({ nameB, size: data.length, crc, offset });
		offset += 30 + nameB.length + data.length;
	}
	let cdSize = 0;
	for (const c of central) {
		chunks.push(num(0x02014b50, 4), num(20, 2), num(20, 2), num(0x0800, 2), num(0, 2), num(0, 2), num(0, 2),
			num(c.crc, 4), num(c.size, 4), num(c.size, 4), num(c.nameB.length, 2), num(0, 2), num(0, 2),
			num(0, 2), num(0, 2), num(0, 4), num(c.offset, 4), c.nameB);
		cdSize += 46 + c.nameB.length;
	}
	chunks.push(num(0x06054b50, 4), num(0, 2), num(0, 2), num(central.length, 2), num(central.length, 2),
		num(cdSize, 4), num(offset, 4), num(0, 2));
	return new Blob(chunks, { type: "application/zip" });
}

// FileReader-Helfer (Promise statt Callback); lehnen mit r.error ab statt mit dem rohen ProgressEvent.
function readWith(file, method) {
	return new Promise((resolve, reject) => {
		const r = new FileReader();
		r.onload = () => resolve(r.result);
		r.onerror = () => reject(r.error);
		r[method](file);
	});
}
export const readAsText = (f) => readWith(f, "readAsText");
export const readAsBuffer = (f) => readWith(f, "readAsArrayBuffer");

// Bild-Dateiauswahl-Dialog (Editor-Cover und Bibliotheks-Cover). Liefert die
// gewählte Datei oder null, wenn der Dialog ohne Auswahl geschlossen wird.
export const pickImageFile = () => new Promise((resolve) => {
	const inp = document.createElement("input");
	inp.type = "file";
	inp.accept = "image/*";
	inp.onchange = () => resolve((inp.files && inp.files[0]) || null);
	inp.click();
});

// ArrayBuffer ⇄ Base64 (für Export/Import der PDFs)
export function bufToB64(buf) {
	const bytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
	let bin = "";
	for (let i = 0; i < bytes.length; i += 0x8000) {
		bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
	}
	return btoa(bin);
}
export function b64ToBuf(b64) {
	const bin = atob(b64);
	const bytes = new Uint8Array(bin.length);
	for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
	return bytes.buffer;
}
