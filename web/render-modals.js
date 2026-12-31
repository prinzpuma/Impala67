"use strict";
// render-modals.js — Papierkorb, Medien-Hydration (Cover/Bilder) und Overlays
// (Vorlagen-, Verlaufs-, Icon- und Cover-Auswahl). Aus render.js ausgelagert.
import { DB } from "./db.js";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { LIBRARY } from "./library.js";
import { icon, lead, pageIcon, resolvePageIcon, formatPageIcon, pickerIcons, iconColors } from "./icons.js";
import { UI } from "./ui.js";
import { coverSearchHtml, bindCoverSearch } from "./cover-search.js";

const esc = (s) => U.esc(s);
const pageIconHtml = (pg, fb = "note") => pageIcon(pg, fb, "i-lead");

const DATETIME_OPTS = { day: "2-digit", month: "2-digit", year: "2-digit", hour: "2-digit", minute: "2-digit" };
export const EXTRA_COVERS = ["aurora", "karo", "linien", "punkte"];
export const ICON_COLOR_LABELS = {
	"": "Standard", accent: "Akzent", blue: "Blau", violet: "Violett",
	green: "Grün", orange: "Orange", red: "Rot", teal: "Türkis",
};

function openOverlay(html) {
	const o = U.takeOverlay();
	if (!o) return null;
	if (o.hidden) {
		o.hidden = false;
		o.innerHTML = html;
	} else {
		U.morph(o, html);
	}
	return o;
}

const trashRow = (kind, id, title, hint) =>
	`<div class="trash-row"><span class="trash-title">${title}</span><span class="hint">${hint}</span><span class="trash-actions">` +
	`<button class="btn-sm" data-${kind}restore="${id}">${lead("undo")}Wiederherstellen</button>` +
	`<button class="icon-btn danger" data-${kind}purge="${id}" title="Endgültig löschen" aria-label="Endgültig löschen">${icon("trash")}</button></span></div>`;

export function renderTrash(main) {
	const pages = STATE.trashedPages();
	const decks = STATE.trashedDeckRoots?.() || [];
	const cards = STATE.orphanTrashedCards?.() || [];
	// Ist die gewählte Gruppe leer geworden, wieder alles zeigen.
	const filter = ({ pages, decks, cards })[S.trashFilter]?.length ? S.trashFilter : "all";
	const total = pages.length + decks.length + cards.length;
	let html = '<div class="library trash"><div class="trash-page"><header class="trash-head"><div><h1>' + lead("trash") + 'Papierkorb</h1><p class="hint">Seiten, Stapel und Karten — wiederherstellbar, bis du sie endgültig löschst.</p></div>' +
		(total ? '<button class="danger" data-trashclear="1">Papierkorb leeren</button>' : "") + "</header>";
	if (!total) {
		U.morph(main, html + '<p class="empty">Der Papierkorb ist leer.</p></div></div>');
		return;
	}

	html += '<div class="menu-chips trash-filter">' +
		`<button class="menu-chip${filter === "all" ? " active" : ""}" data-trashfilter="all">Alle (${total})</button>` +
		(pages.length ? `<button class="menu-chip${filter === "pages" ? " active" : ""}" data-trashfilter="pages">Seiten (${pages.length})</button>` : "") +
		(decks.length ? `<button class="menu-chip${filter === "decks" ? " active" : ""}" data-trashfilter="decks">Stapel (${decks.length})</button>` : "") +
		(cards.length ? `<button class="menu-chip${filter === "cards" ? " active" : ""}" data-trashfilter="cards">Karten (${cards.length})</button>` : "") +
		"</div>";

	const section = (label, rows) => `<section class="trash-sec"><h2>${label}</h2><div class="card trash-list">${rows}</div></section>`;
	if ((filter === "all" || filter === "pages") && pages.length) {
		html += section("Seiten", pages.map((pg) => trashRow("page", pg.id, pageIconHtml(pg) + esc(pg.title), "gelöscht " + U.fmtDate(pg.trashedAt || pg.updated))).join(""));
	}
	if ((filter === "all" || filter === "decks") && decks.length) {
		const trashedCards = Object.values(S.cards).filter((c) => c.trashed);
		html += section("Stapel", decks.map((name) => {
			let n = 0;
			for (const c of trashedCards) if (STATE.deckInTree(c.deck || "Standard", name)) n++;
			return trashRow("deck", esc(name), lead("cards") + esc(name) + (n ? ` · ${n} Karte(n)` : ""), "gelöscht " + U.fmtDate((S.decks[name] || {}).trashedAt || ""));
		}).join(""));
	}
	if ((filter === "all" || filter === "cards") && cards.length) {
		html += section("Karten", cards.map((c) => {
			const front = (c.front || "").replace(/\s+/g, " ").trim();
			return trashRow("card", c.id, lead("cards") + esc((front.length > 60 ? front.slice(0, 60) + "…" : front) || "(leere Vorderseite)"), esc(c.deck || "Standard") + " · gelöscht " + U.fmtDate(c.trashedAt || ""));
		}).join(""));
	}
	U.morph(main, html + "</div></div>");
}

// Cover/Bilder nach dem Rendern nachladen; Object-URLs kommen aus DB.blobUrl (ein Cache für
// die ganze App, siehe db.js).
export async function hydrateCoverEl(el) {
	if (el.dataset.coverHydrated) return;
	el.dataset.coverHydrated = "1";
	// data-owned: Das Hintergrundbild steht im style-Attribut, das im Markup fehlt — ohne
	// Schutz entfernte U.morph es beim nächsten Render (weißes Cover).
	el.dataset.owned = "1";
	const u = await DB.blobUrl(el.dataset.coverimg, "image/jpeg");
	if (u) el.style.backgroundImage = `url('${u}')`;
	else delete el.dataset.coverHydrated; // Datei fehlt noch: später erneut versuchen
}

export function hydrateCovers(root) {
	for (const el of (root || document).querySelectorAll("[data-coverimg]")) hydrateCoverEl(el);
}

export async function hydrateImageEl(img) {
	const src = img.getAttribute("src");
	const u = await DB.blobUrl(src, "image/png");
	// Verweis in data-hydrated merken: U.morph setzt src sonst bei jedem Render auf „img:…“
	// zurück, und das Bild lud jedes Mal neu (Flackern).
	if (u && img.getAttribute("src") === src) {
		img.dataset.hydrated = src;
		img.src = u;
	}
}

export function hydrateImages(root) {
	for (const img of (root || document).querySelectorAll('img[src^="img:"]')) hydrateImageEl(img);
}

export function openTemplatePicker() {
	const tpls = STATE.activePages().filter((p) => p.isTemplate);
	openOverlay(UI.dialog({
		title: "Neu anlegen",
		body: '<div class="choice-grid">' +
			'<button type="button" class="choice" data-tplblank="1"><span class="newpage-visual is-notion" aria-hidden="true"><i></i><i></i><i></i></span><b>Notion-Seite</b><small>Blöcke · Markdown · Verlinkungen</small></button>' +
			'<button type="button" class="choice" data-tplheft="1"><span class="newpage-visual is-heft" aria-hidden="true"><span></span></span><b>GoodNotes-Heft</b><small>Papier · Stift · Seiten</small></button>' +
			"</div>" +
			(tpls.length ? '<p class="hint">Oder aus einer Vorlage:</p><div class="modal-list">' +
				tpls.map((p) => `<button type="button" class="menu-item" data-tpluse="${p.id}">${pageIcon(p, "template", "i-lead")}<span class="menu-item-label">${esc(p.title)}</span></button>`).join("") + "</div>" : ""),
		actions: [{ label: "Abbrechen", close: true }],
	}));
}

// Verlauf: Versionsliste (Event-Log) links, Vorschau rechts. Wiederherstellen erzeugt ein NEUES
// Event — der Verlauf bleibt vollständig.
export function renderHistoryModal() {
	const vs = S.histVersions || [];
	const idx = Math.max(0, Math.min(S.histIndex, vs.length - 1));
	const v = vs[idx];
	let items = "";
	for (let i = vs.length - 1, min = Math.max(0, vs.length - 50); i >= min; i--) {
		items += `<button type="button" class="menu-item${i === idx ? " active" : ""}" data-histversion="${i}"><span class="menu-item-label">${new Date(vs[i].t).toLocaleString("de-DE", DATETIME_OPTS)}</span>${i === vs.length - 1 ? '<span class="menu-hint">aktuell</span>' : ""}</button>`;
	}
	const o = openOverlay(UI.dialog({
		title: "Verlauf", icon: "history", size: "lg",
		body: '<div class="hist-split"><div class="hist-list">' + (items || '<p class="hint">Keine Versionen</p>') + "</div>" +
			`<div class="hist-preview"><b class="hist-title">${esc(v ? v.title : "")}</b><div class="md hist-md">${v ? U.md(v.content) : ""}</div></div></div>`,
		actions: [{ label: "Diese Version wiederherstellen", variant: "primary", icon: "undo", id: "btnHistRestore", disabled: !v || idx === vs.length - 1 }],
	}));
	const pv = o?.querySelector(".hist-md");
	if (pv) { U.renderMath(pv); U.highlightCode(pv); hydrateImages(pv); }
}

export function openIconPicker() {
	const pg = S.pages[S.currentPageId];
	if (!pg) return;
	const cur = resolvePageIcon(pg);
	let activeColor = cur.color || "";
	const colors = iconColors();
	const icons = pickerIcons();
	const renderColors = () => '<div class="icon-colors" role="radiogroup" aria-label="Icon-Farbe">' +
		colors.map((c) => `<button type="button" class="icon-color-btn${c ? " ic-col-" + c : ""}${c === activeColor ? " active" : ""}" data-iconcolor="${c}" title="${ICON_COLOR_LABELS[c] || c}" aria-label="${ICON_COLOR_LABELS[c] || c}"></button>`).join("") +
		"</div>";
	const renderGrid = () => '<div class="icon-grid">' +
		icons.map((name) => {
			const val = formatPageIcon(name, activeColor);
			const colCls = activeColor ? " ic-col-" + activeColor : "";
			return `<button type="button" class="icon-opt${colCls}${name === cur.name && pg.icon ? " active" : ""}" data-iconset="${val}" data-iconname="${name}" title="${name}">${icon(name)}</button>`;
		}).join("") +
		"</div>";
	const overlay = openOverlay(UI.dialog({
		title: "Icon wählen",
		body: renderColors() + renderGrid(),
		actions: [{ label: "Entfernen", variant: "quiet", attrs: { "data-iconset": "" } }, "spacer", { label: "Schließen", close: true }],
	}));
	// onclick statt addEventListener: #overlay bleibt bestehen, sonst sammelte sich je Öffnen ein Handler an.
	if (overlay) overlay.onclick = (e) => {
		const btn = e.target.closest("[data-iconcolor]");
		if (!btn) return;
		activeColor = btn.dataset.iconcolor || "";
		overlay.querySelectorAll("[data-iconcolor]").forEach((b) => b.classList.toggle("active", (b.dataset.iconcolor || "") === activeColor));
		overlay.querySelectorAll(".icon-opt[data-iconname]").forEach((opt) => {
			opt.dataset.iconset = formatPageIcon(opt.dataset.iconname, activeColor);
			opt.className = "icon-opt" + (activeColor ? " ic-col-" + activeColor : "") + (opt.dataset.iconname === cur.name && pg.icon ? " active" : "");
		});
	};
}

export function openCoverPicker() {
	const pid = S.currentPageId;
	if (!pid) return;
	const o = openOverlay(UI.dialog({
		title: "Cover wählen", size: "lg",
		body: coverSearchHtml() +
			'<div class="field"><span>Farbe oder Muster</span><div class="cover-grid">' + [...LIBRARY.COVER_PRESETS, ...EXTRA_COVERS].map((c) => `<button type="button" class="cover-swatch cover-${c}" data-coverset="${c}" aria-label="Cover ${c}"></button>`).join("") + "</div></div>",
		actions: [
			{ label: "Entfernen", variant: "quiet", attrs: { "data-coverset": "" } }, "spacer",
			{ label: "Eigenes Bild", icon: "image", id: "btnCoverUpload" }, { label: "Schließen", close: true },
		],
	}));
	bindCoverSearch(o, {
		title: S.pages[pid]?.title,
		onPick: async (blobId) => {
			await STATE.dispatch("pageUpdate", { id: pid, patch: { coverImg: blobId, cover: null } });
			U.closeOverlay();
		},
	});
}
