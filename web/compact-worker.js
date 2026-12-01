"use strict";
import { openWorkerDb } from "./log-scan.js";

// compact-events.js lädt den Rust-Kern mit top-level await. Statisch importiert hing bis dahin
// kein Listener, und der einzige Auftrag des Hauptthreads ging verloren (Zeitlimit, dann doch
// im Hauptthread). Deshalb erst bei Bedarf laden.
const compactReady = import("./compact-events.js");

// Lokale Log-Kompaktierung abseits des UI-Threads. Lesen, Sortieren und Löschen des
// kompletten Event-Logs blockierten die App sonst bei großen Logs über eine Sekunde.
// Der Worker öffnet dieselbe IndexedDB in derselben Version; IndexedDB serialisiert die
// readwrite-Transaktion gegen Schreibzugriffe des Hauptthreads, das Ergebnis ist also
// genauso atomar wie vorher. Antwortet erst nach tx.oncomplete.
self.onmessage = async ({ data }) => {
	let d = null;
	try {
		d = await openWorkerDb(data.name, data.version);
		const { compactEventStore } = await compactReady;
		const result = await compactEventStore(d, data.minDrop, data.blobKeep || null);
		self.postMessage(result);
	} catch (e) {
		self.postMessage({ error: String(e?.message || e) });
	} finally {
		d?.close();
	}
};
