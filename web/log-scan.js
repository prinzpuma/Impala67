"use strict";
// Gezielte Auszüge aus dem GANZEN Event-Log (Seitenverlauf, Basis der Konfliktprüfung,
// Blob-Verweise in alten Fassungen). Läuft bevorzugt im Worker (log-scan-worker.js): Der ganze
// Log (62k Events, Hunderte MB mit Heftbildern) wurde sonst im UI-Thread ausgepackt – beim
// Nutzer 3,8 s, mit Hängern bis 625 ms, nur um am Ende eine Handvoll Events zu behalten.
import { blobAliveChecker } from "./sync-core.js";

const SCAN_CHUNK = 2000;

// Hauptthread und Worker öffnen dieselbe Datenbank; anlegen/migrieren bleibt Sache des Hauptthreads.
export function openWorkerDb(name, version) {
	return new Promise((resolve, reject) => {
		const req = indexedDB.open(name, version);
		req.onupgradeneeded = () => { req.transaction.abort(); };
		req.onsuccess = () => {
			const d = req.result;
			d.onversionchange = () => d.close();
			resolve(d);
		};
		req.onerror = () => reject(req.error);
		req.onblocked = () => reject(new Error("IndexedDB blockiert."));
	});
}

// job.kind:
//  pageEvents – alle Events, deren payload.id oder payload.pageId in job.ids steht (dieselbe Auswahl
//               wie reconstruct_page im Kern und der Seitenverlauf)
//  blobRefs   – welche von job.keys eine alte Fassung (pageCreate/pageUpdate) noch referenziert
function createScan(job) {
	if (job?.kind === "pageEvents") {
		const ids = new Set((job.ids || []).map(String)), out = [];
		return {
			add(events) {
				for (const ev of events) {
					const p = ev?.payload;
					if (p && (ids.has(p.id) || ids.has(p.pageId))) out.push(ev);
				}
			},
			done: () => !ids.size,
			result: () => out,
		};
	}
	if (job?.kind === "blobRefs") {
		const pending = new Set((job.keys || []).map(String)), found = [];
		return {
			// Je Häppchen geprüft ergibt dasselbe wie über alle Fassungen auf einmal: blobAliveChecker
			// trennt die Texte mit \0, ein Treffer reicht also nie über zwei Fassungen.
			add(events) {
				const versions = events
					.map((ev) => (ev?.type === "pageCreate" ? ev.payload : ev?.type === "pageUpdate" ? ev.payload?.patch : null))
					.filter((fields) => fields && typeof fields === "object");
				if (!versions.length) return;
				const alive = blobAliveChecker(versions);
				for (const key of pending) if (alive(key)) { found.push(key); pending.delete(key); }
			},
			done: () => !pending.size,
			result: () => found,
		};
	}
	if (job?.kind === "heftBlobs") {
		const entries = [];
		let maxSeq = Number(job?.afterSeq) || 0;
		return {
			add(events) {
				for (const ev of events) {
					const seq = Number(ev?.seq) || 0;
					if (seq > maxSeq) maxSeq = seq;
					if (ev?.type === "heftBlob" && ev.payload?.hash) {
						entries.push([seq, String(ev.payload.hash), String(ev.t || ""), typeof ev.payload.data === "string" ? ev.payload.data.length : -1]);
					}
				}
			},
			done: () => false,
			result: () => ({ maxSeq, entries }),
		};
	}
	throw new Error("Unbekannter Log-Auszug: " + job?.kind);
}

// In Häppchen statt getAll(): Der Speicher hält nie den ganzen Log, und blobRefs hört auf,
// sobald alle Schlüssel gefunden sind. Der Log ist append-only; was während des Lesens
// dazukommt, ist je nach Zeitpunkt dabei oder nicht – wie bei jedem anderen Lesezugriff.
export async function scanEventStore(d, job) {
	const scan = createScan(job);
	let after = Number(job?.afterSeq) || 0;
	while (!scan.done()) {
		const part = await new Promise((resolve, reject) => {
			const req = d.transaction("events").objectStore("events").getAll(IDBKeyRange.lowerBound(after, true), SCAN_CHUNK);
			req.onsuccess = () => resolve(req.result || []);
			req.onerror = () => reject(req.error);
		});
		if (!part.length) break;
		scan.add(part);
		after = Number(part[part.length - 1].seq) || 0;
		if (part.length < SCAN_CHUNK) break;
	}
	return scan.result();
}
