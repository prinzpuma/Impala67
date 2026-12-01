"use strict";
// Auszüge aus dem ganzen Event-Log abseits des UI-Threads (Regeln: log-scan.js).
import { openWorkerDb, scanEventStore } from "./log-scan.js";

self.onmessage = async ({ data }) => {
	let d = null;
	try {
		d = await openWorkerDb(data.name, data.version);
		self.postMessage({ result: await scanEventStore(d, data.job) });
	} catch (e) {
		self.postMessage({ error: String(e?.message || e) });
	} finally {
		d?.close();
	}
};
