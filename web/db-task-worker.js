"use strict";
// Schwere Arbeiten über das ganze Event-Log abseits des UI-Threads: Log sortiert neu einlesen und
// als Start-Checkpoint ablegen (STATE.reloadSorted), Drive-Snapshot bauen (DB.exportSnapshot).
// Module erst bei Bedarf laden: Sie warten auf den Rust-Kern (siehe compact-worker.js).
self.onmessage = async ({ data }) => {
	try {
		const { DB } = await import("./db.js");
		await DB.open();
		if (data.task === "sortedCheckpoint") {
			const { STATE } = await import("./state.js");
			await STATE.load();
			self.postMessage({ result: await STATE.checkpointNow() });
		} else if (data.task === "snapshot") {
			self.postMessage({ result: await DB.exportAll({ includeBlobs: false, redactSecrets: data.redactSecrets }) });
		} else throw new Error("Unbekannte Aufgabe: " + data.task);
	} catch (e) {
		self.postMessage({ error: String(e?.message || e) });
	}
};
