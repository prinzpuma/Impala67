"use strict";
// cover-search.js — Bildsuche im Cover-Dialog (Seiten- und Heft-Cover): freie Bilder aus Wikipedia
// und Wikimedia Commons. Suche und Auswahl der Treffer laufen im Kern (impala_ai::bilder); hier nur
// Anzeige und das Herunterladen des gewählten Bildes, das wie ein eigenes Bild lokal als Blob landet
// (danach offline verfügbar und synchronisiert wie jedes Cover).
import { CORE } from "./rust-core.js";
import { DB } from "./db.js";
import { U } from "./util.js";
import { lead } from "./icons.js";

const esc = (s) => U.esc(s);

// Treffer der Kern-Bildsuche ({ images } oder { error }).
async function searchImages(query) {
	const { AI } = await import("./ai.js");
	try { return await CORE.coverImageSearch(AI.http, { query }); } catch (err) { return { error: String(err?.message || err) }; }
}

// Gewähltes Bild herunterladen und als Cover-Blob speichern → Blob-ID.
async function saveCoverImage(img) {
	const res = await fetch(img.full, { referrerPolicy: "no-referrer" });
	if (!res.ok) throw new Error("Status " + res.status);
	const type = res.headers.get("content-type") || "image/jpeg";
	// Etwa die Anmeldeseite eines WLANs: kommt mit Status 200, ist aber kein Bild.
	if (!type.startsWith("image/")) throw new Error("Statt des Bildes kam etwas anderes zurück.");
	const blobId = "cover:" + U.uid();
	await DB.putBlob(blobId, await res.arrayBuffer(), { name: img.file, type });
	return blobId;
}

// KI-Werkzeug set_cover mit image (tools.js): besten Treffer zum Motiv speichern. Bewusst ohne
// Formatwahl – das Cover schneidet zu, und ein passendes Format zog sonst weniger treffende Bilder vor.
export async function coverImageFor(query) {
	const out = await searchImages(query);
	let error = out?.error || "Keine Bilder gefunden.";
	// Lädt der beste Treffer nicht, tut es auch der nächste (wie bilder::best im Kern).
	for (const img of (out?.images || []).slice(0, 3)) {
		try { return { blobId: await saveCoverImage(img), image: { file: img.file, source: img.source, credit: img.credit || undefined } }; }
		catch (e) { error = String(e?.message || e); }
	}
	return { error };
}

export function coverSearchHtml() {
	return '<div class="cover-search">' +
		'<form class="cover-search-bar" role="search">' +
		'<input type="search" class="cover-search-input" placeholder="Bild suchen, z. B. Eiffelturm" aria-label="Bild suchen" enterkeyhint="search" autocomplete="off">' +
		'<button type="submit" class="btn-sm">' + lead("search") + "Suchen</button></form>" +
		'<div class="cover-results" data-owned="1" aria-live="polite"></div>' +
		'<p class="hint cover-search-note">Freie Bilder aus Wikipedia und Wikimedia Commons – Klick setzt das Bild als Cover.</p></div>';
}

// Verdrahtet die Suche in `root` und startet sie gleich mit dem Seitentitel. onPick(blobId) läuft,
// sobald das gewählte Bild gespeichert ist.
export function bindCoverSearch(root, { title = "", onPick }) {
	const box = root?.querySelector(".cover-search");
	if (!box) return;
	// Das Overlay wird wiederverwendet: alte Verdrahtung lösen, damit kein Klick doppelt zählt.
	box._abort?.abort();
	const ctl = new AbortController();
	box._abort = ctl;
	const input = box.querySelector(".cover-search-input");
	const results = box.querySelector(".cover-results");
	let images = [];
	let run = 0;

	async function search(q) {
		q = q.trim();
		if (!q) return;
		const mine = ++run;
		results.innerHTML = '<p class="hint">Suche Bilder …</p>';
		const out = await searchImages(q);
		if (mine !== run || ctl.signal.aborted) return;
		images = out?.images || [];
		results.innerHTML = images.length
			? images.map((img, i) => {
				const tip = [img.file, img.source, img.credit].filter(Boolean).join(" · ");
				return `<button type="button" class="cover-result" data-coverresult="${i}" title="${esc(tip)}" aria-label="${esc(tip)}"><img src="${esc(img.thumb)}" alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer"></button>`;
			}).join("")
			: `<p class="hint">${esc(out?.error || "Keine Bilder gefunden.")}</p>`;
	}

	async function pick(btn) {
		const img = images[Number(btn.dataset.coverresult)];
		if (!img || results.classList.contains("is-busy")) return;
		results.classList.add("is-busy");
		btn.classList.add("is-loading");
		try {
			await onPick(await saveCoverImage(img));
		} catch (err) {
			U.toast("Bild konnte nicht geladen werden: " + (err?.message || err), "error");
		} finally {
			results.classList.remove("is-busy");
			btn.classList.remove("is-loading");
		}
	}

	box.addEventListener("submit", (e) => { e.preventDefault(); search(input.value); }, { signal: ctl.signal });
	results.addEventListener("click", (e) => {
		const btn = e.target.closest("[data-coverresult]");
		if (btn) pick(btn);
	}, { signal: ctl.signal });
	input.value = CORE.coverSearchStart(String(title || ""));
	search(input.value);
}
