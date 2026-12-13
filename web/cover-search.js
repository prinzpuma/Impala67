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

// Startbegriff: Seitentitel ohne Kapitelnummern und Klammerzusätze („3.2 Transistoren (Wdh.)“ → „Transistoren“).
function startQuery(title) {
	return String(title || "").replace(/\([^)]*\)/g, " ").replace(/^[\s\d.:)\-–]+/, "").replace(/\s+/g, " ").trim();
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
		const { AI } = await import("./ai.js");
		let out;
		try { out = await CORE.coverImageSearch(AI.http, { query: q }); } catch (err) { out = { error: String(err?.message || err) }; }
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
			const res = await fetch(img.full, { referrerPolicy: "no-referrer" });
			if (!res.ok) throw new Error("Status " + res.status);
			const type = res.headers.get("content-type") || "image/jpeg";
			const blobId = "cover:" + U.uid();
			await DB.putBlob(blobId, await res.arrayBuffer(), { name: img.file, type });
			await onPick(blobId);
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
	input.value = startQuery(title);
	search(input.value);
}
