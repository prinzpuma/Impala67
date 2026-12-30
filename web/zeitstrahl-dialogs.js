"use strict";

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { UI } from "./ui.js";
import { icon } from "./icons.js";
import { ZS_STORE, ZS_CORE } from "./zeitstrahl-store.js";
import { fmtYear } from "./zeitstrahl-graph.js";

// zeitstrahl-dialogs.js — Dialoge des KI-Zeitstrahls: Zeitstrahl anlegen/bearbeiten (mit
// Material-Auswahl und Gerüst-Auftrag an die KI) und Lektion anlegen/bearbeiten/löschen.
// Alles schreibt über ZS_CORE.applyEdit (Kern prüft Eltern, Zyklen, Felder).

const esc = (s) => U.esc(String(s ?? ""));

/** Schickt einen Auftrag an die Seiten-KI (Chat-Leiste öffnet sich). */
export async function sendAi(text) {
	if (S.aiBusy) { U.toast?.("Eine KI-Antwort läuft bereits.", "error"); return false; }
	document.body.classList.remove("panel-collapsed");
	const { CHAT_FULLSCREEN } = await import("./chat-fullscreen.js");
	await CHAT_FULLSCREEN.sendChatMessage(text, "side");
	return true;
}

// Ein Dialog im #overlay (UI.dialog) mit EINEM Schließweg (Vertrag aus U.confirm / popovers.js):
// Kreuz, „Abbrechen“, Escape und Hintergrund laufen alle über o._close.
function openDialog(opts) {
	const box = UI.openDialog(U.el("overlay"), Object.assign({ size: "", focus: false }, opts, { cls: "zs-dialog " + (opts.cls || "") }));
	if (!box) return null;
	const o = box.parentElement;
	const onKey = (e) => {
		if (!box.isConnected) return close();
		if (e.key === "Escape") { e.preventDefault(); close(); }
	};
	const close = () => {
		document.removeEventListener("keydown", onKey, true);
		if (o._close === close) delete o._close;
		if (box.isConnected) { o.hidden = true; o.innerHTML = ""; }
	};
	o._close = close;
	document.addEventListener("keydown", onKey, true);
	return { box, close };
}

const segHtml = (name, value, items) => `<div class="zs-seg" role="radiogroup">${items.map(([v, ic, label, hint]) =>
	`<label class="zs-seg-opt"><input type="radio" name="${name}" value="${v}"${v === value ? " checked" : ""}>` +
	`<span>${icon(ic)}<b>${esc(label)}</b><small>${esc(hint)}</small></span></label>`).join("")}</div>`;

// ---------- Material-Auswahl (Seiten und Hefte des aktuellen Bereichs) ----------
function materialRows(parentId, depth, selected) {
	const kids = STATE.childrenOf?.(parentId || null) || [];
	return kids.filter((pg) => !STATE.isPageArchived?.(pg)).map((pg) => {
		const sub = depth < 2 ? materialRows(pg.id, depth + 1, selected) : "";
		const kind = pg.kind === "heft" ? "notebook" : sub ? "folder" : "note";
		const checked = selected?.has(pg.id) ? " checked" : "";
		const row = `<label class="zs-mat-row" data-depth="${depth}" data-title="${esc(String(pg.title || "").toLowerCase())}">` +
			`<input type="checkbox" value="${esc(pg.id)}"${checked}>${icon(kind)}<span>${esc(pg.title || "Ohne Titel")}</span></label>`;
		return row + sub;
	}).join("");
}

function wireMaterial(box) {
	const list = box.querySelector(".zs-mat-list");
	const count = box.querySelector(".zs-mat-count");
	const update = () => { count.textContent = `${list.querySelectorAll("input:checked").length} gewählt`; };
	list.addEventListener("change", (e) => {
		// Ordner wählt seine Unterseiten mit.
		const row = e.target.closest(".zs-mat-row");
		const d = Number(row?.dataset.depth || 0);
		for (let n = row?.nextElementSibling; n && Number(n.dataset.depth || 0) > d; n = n.nextElementSibling) {
			n.querySelector("input").checked = e.target.checked;
		}
		update();
	});
	box.querySelector(".zs-mat-filter").addEventListener("input", (e) => {
		const q = e.target.value.trim().toLowerCase();
		for (const r of list.children) r.hidden = !!q && !r.dataset.title.includes(q);
	});
	update();
}

function chosenPages(box) {
	return [...box.querySelectorAll(".zs-mat-list input:checked")].map((x) => STATE.findPage?.(x.value)).filter(Boolean);
}

function briefMaterialText(tl, pagesOverride) {
	const pages = pagesOverride?.length
		? pagesOverride
		: (tl?.brief?.material_pages || []).map((id) => STATE.findPage?.(id)).filter(Boolean);
	if (!pages.length) return "";
	return `Verknüpftes Material (lies es mit read_pages, IDs in Klammern):\n${pages.slice(0, 60).map((p) => `- ${p.title} (${p.id})`).join("\n")}`;
}

function briefMetaLines(tl) {
	const b = tl?.brief || {};
	return [
		b.goal ? `Lernziel: ${b.goal}` : "",
		b.level ? `Vorwissen: ${b.level}` : "",
		b.style ? `Gewünschter Stil: ${b.style}` : "",
		b.notes ? `Absprachen: ${b.notes}` : "",
	].filter(Boolean);
}

// ---------- Gerüst-Auftrag ----------
export function skeletonPrompt(tl, { pages = [], wiki, focus = "" } = {}) {
	const history = tl.kind !== "path";
	const useWiki = wiki !== undefined ? !!wiki : tl.brief?.wiki !== false;
	const mat = briefMaterialText(tl, pages) || "Such dir das passende Material selbst (search, read_pages).";
	return [
		`Baue bitte das Gerüst für meinen KI-Zeitstrahl „${tl.title}“${tl.subject ? ` (Fach: ${tl.subject})` : ""}.`,
		mat,
		...briefMetaLines(tl),
		history && useWiki ? "Nutze Wikipedia (wikipedia) für die historische Reihenfolge der Entdeckungen." : "",
		history && useWiki
			? "WICHTIG: Verwende für alle Inhalte ausschließlich deine eigenen Notizen (search, read_pages) oder Wikipedia (wikipedia) — kein allgemeines Vorwissen und keine erfundenen Fakten."
			: "WICHTIG: Verwende für alle Inhalte ausschließlich deine eigenen Notizen (search, read_pages) — kein allgemeines Vorwissen, kein Wikipedia und keine erfundenen Fakten.",
		focus ? `Mein Schwerpunkt: ${focus}` : "",
		tl.exam ? `Klausur am ${tl.exam}: alle Wege sollen auf den Klausurstoff zulaufen.` : "",
		history
			? "Der Zeitstrahl ist eine Linie mit exakten Jahreszahlen: Jede Lektion ist ein echtes historisches Ereignis (Entdeckung, Erfindung, Veröffentlichung – mit Person im Titel, z. B. „1947: Bardeen, Brattain und Shockley bauen den Transistor“), das Jahr belegst du mit wikipedia. Keine erfundenen Jahre, nicht einfach die Kapitel des Skripts durchnummerieren; den Klausurstoff ordnest du dem passenden Ereignis zu. Die Reihenfolge erzählt eine durchgehende Geschichte: Jede Lektion löst ein Problem, das die vorige offen gelassen hat."
			: "Die Reihenfolge erzählt eine durchgehende Geschichte: Jede Lektion löst ein Problem, das die vorige offen gelassen hat.",
		`Lege mit edit_timeline (title „${tl.title}“) 8–20 Lektionen an, NUR als Gerüst: title, ${history ? "year (echtes Jahr), era (Epoche), " : ""}summary (Leitfrage der Lektion als ein Satz, z. B. „Wie verstärkt man ohne heiße Röhre?“) und parents (nur echte fachliche Voraussetzungen${history ? ", nie mit späterem Jahr" : ""}).`,
		"Noch KEINE body, quiz, images oder worksheet – ich prüfe das Gerüst zuerst und lasse die Lektionen dann ausarbeiten. Fasse am Ende kurz zusammen, wie der Zeitstrahl aufgebaut ist.",
	].filter(Boolean).join("\n\n");
}

export function fillPrompt(tl, nodes) {
	const list = nodes.slice(0, 4).map((n) => `„${n.title}“`).join(", ");
	const useWiki = tl?.brief?.wiki !== false;
	const mat = briefMaterialText(tl);
	const meta = briefMetaLines(tl);
	return [
		`Arbeite bitte im Zeitstrahl „${tl.title}“ diese Entwurfs-Lektionen aus: ${list}.`,
		mat,
		...meta,
		"Je Lektion mit edit_timeline: pretest (das Rätsel als Vorhersage-Frage vor dem Lesen), " +
			"body als Story im Aufbau aus der edit_timeline-Beschreibung (Das Rätsel → " + (tl?.kind === "path" ? "" : "Der Weg → Der Durchbruch → ") + "Das Prinzip dahinter → In der Klausur → Offene Frage; jedes Detail erklärt das Konzept, Formeln/Notation aus meinen Skripten), " +
			(useWiki ? "images (Wikipedia-Bilder), sources (Skriptseiten und Wikipedia) " : "sources (Skriptseiten) ") +
			"und quiz (6–8 Fragen, überwiegend Anwendung/Rechnen wie in der Klausur, jede mit kurzer explain-Begründung). Kommt story_todo zurück, die Punkte gleich nachbessern.",
		useWiki
			? "WICHTIG: Verwende für alle Inhalte, Fakten, Formeln, Bilder und Quizfragen ausschließlich meine eigenen Notizen (search, read_pages) oder Wikipedia (wikipedia) — kein allgemeines Vorwissen."
			: "WICHTIG: Verwende für alle Inhalte, Fakten, Formeln und Quizfragen ausschließlich meine eigenen Notizen (search, read_pages) — kein allgemeines Vorwissen und kein Wikipedia.",
		"Titel, Jahr, Strang und Verbindungen bleiben, wie sie sind.",
	].filter(Boolean).join("\n\n");
}

export function downloadJson(filename, text) {
	const blob = new Blob([text], { type: "application/json;charset=utf-8" });
	const url = URL.createObjectURL(blob);
	const a = document.createElement("a");
	a.href = url; a.download = filename;
	document.body.appendChild(a); a.click(); a.remove();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

// ---------- Zeitstrahl anlegen / bearbeiten ----------
export function openTimelineDialog(tl, { onOpen } = {}) {
	const isNew = !tl;
	const kind = tl?.kind === "path" ? "path" : "history";
	const brief = tl?.brief || {};
	const selectedPages = new Set(brief.material_pages || []);
	// Der Dialog kann lange offen sein: Änderungen der KI in der Zwischenzeit nicht mit dem alten Stand überschreiben.
	const fresh = () => ZS_STORE.getSync(tl.id) || tl;
	const wikiChecked = brief.wiki !== false;
	const input = (name, value, attrs = "") => `<input name="${name}" value="${esc(value)}" autocomplete="off"${attrs ? " " + attrs : ""}>`;
	const dlg = openDialog({
		title: isNew ? "Neuer Zeitstrahl" : "Zeitstrahl bearbeiten",
		body: `<div class="zs-dlg-grid">` +
			UI.field("Name", input("title", tl?.title || "", 'placeholder="Elektronik 1"')) +
			UI.field("Fach", input("subject", tl?.subject || "", 'placeholder="E-Technik"')) + `</div>` +
			`<div class="field"><span>Aufbau</span>` +
			segHtml("kind", kind, [["history", "timeline", "Geschichte", "Entdeckungen auf einer Zeitachse"], ["path", "trending-up", "Lernpfad", "Kapitel und Voraussetzungen"]]) + `</div>` +
			`<div class="zs-dlg-grid">` +
			UI.field("Klausur am", `<input type="date" name="exam" value="${esc(tl?.exam || "")}">`) +
			UI.field("Schwerpunkt", input("description", tl?.description || "", 'placeholder="Netzwerkanalyse, Operationsverstärker"')) + `</div>` +
			`<div class="zs-dlg-grid">` +
			UI.field("Lernziel", input("goal", brief.goal || "", 'placeholder="z. B. Klausur sicher bestehen / 1,3"')) +
			UI.field("Vorwissen & Stil", input("level", brief.level || "", 'placeholder="z. B. Grundlagen da, viel rechnen"')) + `</div>` +
			`<div class="field"><span class="zs-mat-head">Verknüpftes Material <small class="zs-mat-count"></small></span>` +
			`<input class="zs-mat-filter" placeholder="Seiten und Hefte filtern" aria-label="Seiten und Hefte filtern" autocomplete="off">` +
			`<div class="zs-mat-list">${materialRows(null, 0, selectedPages) || `<p class="hint">Keine Seiten im aktuellen Bereich.</p>`}</div>` +
			UI.check("Wikipedia für Geschichte und Bilder nutzen", { name: "wiki", checked: wikiChecked }) + `</div>`,
		actions: isNew
			? [{ label: "Leer anlegen", attrs: { "data-zsdlg": "empty" } }, { label: "Gerüst bauen lassen", variant: "primary", icon: "sparkles", attrs: { "data-zsdlg": "build" } }]
			: [
				{ label: "Löschen", variant: "danger", icon: "trash", attrs: { "data-zsdlg": "delete" } }, "spacer",
				{ label: "Export", icon: "download", attrs: { "data-zsdlg": "export" } },
				{ label: "Abbrechen", close: true },
				{ label: "Speichern", variant: "primary", attrs: { "data-zsdlg": "save" } },
			],
	});
	if (!dlg) return;
	const { box, close } = dlg;
	wireMaterial(box);
	box.querySelector('[name="title"]').focus();
	const val = (n) => String(box.querySelector(`[name="${n}"]`)?.value || "").trim();
	const fields = () => {
		// Verknüpftes, das die Liste nicht zeigt (anderer Bereich, tiefer Ordner, Archiv), bleibt verknüpft.
		const listed = new Set([...box.querySelectorAll(".zs-mat-list input")].map((x) => x.value));
		const hidden = [...selectedPages].filter((id) => !listed.has(id));
		const pages = chosenPages(box);
		return {
			subject: val("subject"),
			description: val("description"),
			exam: val("exam"),
			kind: box.querySelector('[name="kind"]:checked')?.value || "history",
			brief: {
				material_pages: [...pages.map((p) => p.id), ...hidden],
				goal: val("goal"),
				level: val("level"),
				wiki: !!box.querySelector('[name="wiki"]')?.checked,
			},
		};
	};

	box.addEventListener("click", async (e) => {
		const act = e.target.closest("[data-zsdlg]")?.dataset.zsdlg;
		if (!act) return;
		if (act === "export") {
			downloadJson(`${tl.id || "zeitstrahl"}.json`, ZS_STORE.exportJson(tl.id));
			U.toast?.("Zeitstrahl als JSON exportiert.", "success");
			return;
		}
		if (act === "delete") {
			const ok = await U.confirm(`„${tl.title}“ mit allen Lektionen und deinem Fortschritt löschen? Das lässt sich nicht rückgängig machen.`, { title: "Zeitstrahl löschen", ok: "Löschen", danger: true });
			if (!ok) return;
			await ZS_STORE.remove(tl.id);
			close();
			onOpen?.(null);
			return;
		}
		const title = val("title");
		if (!title) { U.toast?.("Gib dem Zeitstrahl einen Namen.", "error"); box.querySelector('[name="title"]').focus(); return; }
		if (isNew && ZS_STORE.getSync(title)) { U.toast?.(`„${title}“ gibt es schon.`, "error"); return; }
		const f = fields();
		const edit = isNew ? { title, ...f } : { title: tl.title, new_title: title, ...f };
		const taken = !isNew && ZS_STORE.getSync(title);
		if (taken && taken.id !== tl.id) { U.toast?.(`„${title}“ gibt es schon.`, "error"); return; }
		const out = ZS_CORE.applyEdit(isNew ? null : fresh(), edit);
		if (out.error) { U.toast?.(out.error, "error"); return; }
		const pages = chosenPages(box);
		await ZS_STORE.put(out.timeline);
		close();
		onOpen?.(out.timeline.id);
		if (act === "build") await sendAi(skeletonPrompt(out.timeline, { pages, wiki: f.brief.wiki, focus: f.description }));
	});
}

// ---------- Lektion anlegen / bearbeiten ----------
export function openNodeDialog(tl, node, { onSaved, view } = {}) {
	const isNew = !node;
	const history = tl.kind !== "path";
	const strands = [...new Set((tl.nodes || []).map((n) => String(n.strand || "").trim()).filter(Boolean))];
	const others = (view?.nodes || tl.nodes || []).filter((n) => n.id !== node?.id).slice().sort((a, b) => (a.col ?? 0) - (b.col ?? 0));
	const parents = new Set(node?.parents || []);
	const input = (name, value, attrs = "") => `<input name="${name}" value="${esc(value)}" autocomplete="off"${attrs ? " " + attrs : ""}>`;
	const dlg = openDialog({
		title: isNew ? "Neue Lektion" : "Lektion bearbeiten",
		body: UI.field("Titel", input("title", node?.title || "", 'placeholder="Das ohmsche Gesetz"')) +
			`<div class="zs-dlg-grid three">` +
			(history ? UI.field("Jahr", input("year", node?.year != null ? Math.round(node.year) : "", 'inputmode="numeric" placeholder="1827"')) : "") +
			UI.field("Epoche", input("era", node?.era || "", 'placeholder="Frühe Elektrizität"')) +
			UI.field("Strang", input("strand", node?.strand || "", 'list="zsStrands" placeholder="Gleichstrom"')) +
			`<datalist id="zsStrands">${strands.map((s) => `<option value="${esc(s)}">`).join("")}</datalist></div>` +
			UI.field("Kurzbeschreibung", `<textarea name="summary" rows="2" placeholder="Worum es in der Lektion geht">${esc(node?.summary || "")}</textarea>`) +
			(others.length
				? `<div class="field"><span>Baut auf auf</span><div class="zs-mat-list zs-parents">${others.map((n) =>
					`<label class="zs-mat-row"><input type="checkbox" value="${esc(n.id)}"${parents.has(n.id) ? " checked" : ""}><span>${esc(n.title)}</span>` +
					(n.year != null ? `<span class="hint">${esc(fmtYear(n.year))}</span>` : "") + `</label>`).join("")}</div></div>`
				: ""),
		actions: [
			isNew ? null : { label: "Löschen", variant: "danger", icon: "trash", attrs: { "data-zsdlg": "delete" } }, isNew ? null : "spacer",
			{ label: "Abbrechen", close: true },
			{ label: isNew ? "Anlegen" : "Speichern", variant: "primary", attrs: { "data-zsdlg": "save" } },
		],
	});
	if (!dlg) return;
	const { box, close } = dlg;
	box.querySelector('[name="title"]').focus();
	const val = (n) => String(box.querySelector(`[name="${n}"]`)?.value ?? "").trim();

	box.addEventListener("click", async (e) => {
		const act = e.target.closest("[data-zsdlg]")?.dataset.zsdlg;
		if (!act) return;
		let edit;
		if (act === "delete") {
			const started = node.progress?.quiz || node.progress?.done || node.progress?.worksheet?.status && node.progress.worksheet.status !== "open";
			const ok = await U.confirm(`Lektion „${node.title}“ löschen?${started ? " Dein Fortschritt darin geht verloren." : ""}`, { title: "Lektion löschen", ok: "Löschen", danger: true });
			if (!ok) return;
			edit = { title: tl.title, remove_nodes: [node.id] };
		} else {
			const title = val("title");
			if (!title) { U.toast?.("Die Lektion braucht einen Titel.", "error"); return; }
			// Der Kern gleicht ohne ID über den Titel ab und überschriebe die vorhandene Lektion.
			const same = (ZS_STORE.getSync(tl.id) || tl).nodes?.some((n) => n.id !== node?.id && String(n.title).trim().toLowerCase() === title.toLowerCase());
			if (isNew && same) { U.toast?.(`Eine Lektion „${title}“ gibt es schon.`, "error"); return; }
			const patch = {
				title, era: val("era"), strand: val("strand"), summary: val("summary"),
				parents: [...box.querySelectorAll(".zs-parents input:checked")].map((x) => x.value),
			};
			if (history) patch.year = val("year") === "" ? null : val("year");
			if (!isNew) patch.id = node.id;
			edit = { title: tl.title, nodes: [patch] };
		}
		// Der Dialog kann lange offen sein: auf dem aktuellen Stand ändern, nicht auf dem beim Öffnen.
		const out = ZS_CORE.applyEdit(ZS_STORE.getSync(tl.id) || tl, edit);
		if (out.error) { U.toast?.(out.error.replace(/^edit_timeline: /, ""), "error"); return; }
		await ZS_STORE.put(out.timeline);
		close();
		if (out.warnings?.length) U.toast?.(out.warnings[0]);
		onSaved?.(act === "delete" ? null : (out.added[0] || node?.id));
	});
}
