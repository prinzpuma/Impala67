"use strict";

import { STATE } from "./state.js";
import { U } from "./util.js";
import { UI } from "./ui.js";
import { icon, lead } from "./icons.js";
import { ZS_STORE, ZS_CORE } from "./zeitstrahl-store.js";

// zeitstrahl-edit.js — Lektions-UX-Bausteine: Bilder-Lightbox, schnelles Skript-Quellen-Overlay
// ohne Kontextverlust und Inline-Bearbeitungsmodus für Text (Markdown) & Quizfragen.

const esc = (s) => U.esc(String(s ?? ""));

// html: fertige Box (UI.dialog oder Lightbox). Ein Schließweg über o._close (Vertrag aus U.confirm).
function overlay(html) {
	const o = U.takeOverlay();
	if (!o) return null;
	o.innerHTML = html;
	o.hidden = false;
	const box = o.firstElementChild;
	const onKey = (e) => { if (!box.isConnected) return close(); if (e.key === "Escape") { e.preventDefault(); close(); } };
	const close = () => {
		document.removeEventListener("keydown", onKey, true);
		if (o._close === close) delete o._close;
		if (box.isConnected) { o.hidden = true; o.innerHTML = ""; }
	};
	o._close = close;
	document.addEventListener("keydown", onKey, true);
	box.addEventListener("click", (e) => { if (e.target.closest("[data-zso-close]") || e.target === box) close(); });
	return { box, close };
}

/** Öffnet ein Bild oder eine SVG-Skizze groß in einer Lightbox. */
export function openLightbox(src, caption = "") {
	if (!src) return;
	const ov = overlay(
		`<div class="zs-lightbox" role="dialog" aria-modal="true" aria-label="${esc(caption || "Bild")}"><div class="zs-lb-inner">` +
		UI.iconButton("x", "Schließen", { cls: "zs-lb-close", attrs: { "data-zso-close": "" } }) +
		`<img class="zs-lb-img" src="${esc(src)}" alt="${esc(caption)}" referrerpolicy="no-referrer">` +
		(caption ? `<p class="zs-lb-cap">${esc(caption)}</p>` : "") +
		`</div></div>`,
	);
	if (!ov) return;
	const img = ov.box.querySelector(".zs-lb-img");
	img?.addEventListener("click", () => img.classList.toggle("is-zoomed"));
}

/** Zeigt eine verknüpfte Skript-/Notizseite als schnelles Lese-Overlay über der Lektion. */
export function openSourcePreview(pageId) {
	const pg = STATE.findPage?.(String(pageId || ""));
	if (!pg) { U.toast?.("Quelle nicht gefunden.", "error"); return; }
	const body = pg.kind === "heft"
		? `<p class="hint">Dies ist ein Handschrift-Heft. Öffne es direkt im Editor, um darin zu blättern oder zu schreiben.</p>`
		: (pg.content ? `<div class="zs-src-md md">${U.md(pg.content)}</div>` : `<p class="hint">Diese Seite ist leer.</p>`);
	const ov = overlay(UI.dialog({
		title: pg.title || "Ohne Titel", icon: pg.kind === "heft" ? "notebook" : "note", size: "lg", cls: "zs-dialog",
		body: `<div class="zs-src-body">${body}</div>`,
		actions: [{ label: "Im Tab öffnen", variant: "quiet", icon: "external", attrs: { "data-src-tab": "1" } }, "spacer", { label: "Schließen", close: true }],
	}));
	if (!ov) return;
	U.renderMath?.(ov.box.querySelector(".zs-src-body"));
	ov.box.querySelector("[data-src-tab]")?.addEventListener("click", () => {
		ov.close();
		import("./tabs.js").then(({ TABS }) => TABS.openPage(pg.id));
	});
}

// ---------- Inline-Editor für Lektionstext & Quizfragen ----------
function quizEditorRow(q, i) {
	const type = q.type || "choice";
	const opts = type === "choice" ? (q.options || []).join("\n") : "";
	const corr = type === "choice" ? (q.correct || [0]).join(", ") : "";
	let fields = "";
	if (type === "choice") {
		fields = `<label>Frage<textarea data-qf="q" rows="2" placeholder="Fragetext …">${esc(q.q || "")}</textarea></label>` +
			`<label>Antworten (eine pro Zeile)<textarea data-qf="options" rows="3">${esc(opts)}</textarea></label>` +
			`<label>Richtige Position(en), ab 0 (z. B. 0 oder 0, 2)<input data-qf="correct" value="${esc(corr)}"></label>`;
	} else if (type === "number") {
		fields = `<label>Frage<textarea data-qf="q" rows="2" placeholder="Rechenaufgabe …">${esc(q.q || "")}</textarea></label>` +
			`<div class="zs-dlg-grid three"><label>Ergebnis<input data-qf="answer" value="${esc(q.answer ?? "")}"></label>` +
			`<label>Toleranz (abs.)<input data-qf="tol" value="${esc(q.tol ?? "")}" placeholder="optional"></label>` +
			`<label>Einheit<input data-qf="unit" value="${esc(q.unit || "")}" placeholder="z. B. V, Ω"></label></div>`;
	} else if (type === "cloze") {
		fields = `<label>Lückentext (Lücken in {{Antwort|Alternative}})<textarea data-qf="text" rows="2">${esc(q.text || "")}</textarea></label>`;
	} else {
		fields = `<label>Frage<textarea data-qf="q" rows="2" placeholder="Offene Verständnisfrage …">${esc(q.q || "")}</textarea></label>` +
			`<label>Musterlösung (für KI-Bewertung)<textarea data-qf="solution" rows="2">${esc(q.solution || "")}</textarea></label>`;
	}
	return `<li class="zs-qe-item" data-qe="${i}" data-qtype="${esc(type)}"${type === "number" && q.tol_rel != null ? ` data-tolrel="${esc(q.tol_rel)}"` : ""}>` +
		`<div class="zs-qe-head"><span class="zs-q-no">${i + 1}</span>` +
		`<select data-qf="type"><option value="choice"${type === "choice" ? " selected" : ""}>Auswahl</option><option value="number"${type === "number" ? " selected" : ""}>Zahl</option><option value="cloze"${type === "cloze" ? " selected" : ""}>Lückentext</option><option value="text"${type === "text" ? " selected" : ""}>Freitext</option></select>` +
		`<button type="button" class="icon-btn" data-qe-del="${i}" aria-label="Frage entfernen">${icon("trash")}</button></div>` +
		fields +
		`<label>Erklärung (optional)<input data-qf="explain" value="${esc(q.explain || "")}" placeholder="Warum ist das richtig?"></label></li>`;
}

export function lessonEditorHtml(node) {
	const qs = node.quiz || [];
	return `<div class="zs-editor" data-zseditor="1">` +
		`<div class="zs-ed-bar"><b>Inhalt bearbeiten</b>` +
		`<div class="zs-actions"><button type="button" class="quiet" data-zsed="cancel">Abbrechen</button>` +
		`<button type="button" class="primary" data-zsed="save">${lead("check")}Änderungen speichern</button></div></div>` +
		`<label class="zs-ed-field"><span>Kurzbeschreibung</span><textarea name="ed-summary" rows="2">${esc(node.summary || "")}</textarea></label>` +
		`<div class="zs-ed-field"><div class="zs-ed-head"><span>Lektionstext (Markdown &amp; LaTeX)</span><button type="button" class="link-btn" data-zsed="preview">Vorschau umschalten</button></div>` +
		`<textarea class="zs-ed-body" name="ed-body" rows="14" placeholder="Story, Kernkonzept, Formeln …">${esc(node.body || "")}</textarea>` +
		`<div class="zs-ed-preview md" hidden></div></div>` +
		`<div class="zs-ed-field"><div class="zs-ed-head"><span>Kontrollfragen (${qs.length})</span>` +
		`<button type="button" class="quiet" data-zsed="addq">${lead("plus")}Frage hinzufügen</button></div>` +
		`<ol class="zs-qe-list">${qs.map(quizEditorRow).join("")}</ol></div></div>`;
}

function readQuizFromDom(ed) {
	const out = [];
	for (const li of ed.querySelectorAll(".zs-qe-item")) {
		const type = li.querySelector('[data-qf="type"]')?.value || li.dataset.qtype || "choice";
		const val = (k) => String(li.querySelector(`[data-qf="${k}"]`)?.value ?? "").trim();
		const explain = val("explain");
		if (type === "choice") {
			const options = String(li.querySelector('[data-qf="options"]')?.value ?? "").split("\n").map((s) => s.trim()).filter(Boolean);
			const correct = val("correct").split(/[\s,;]+/).map(Number).filter((n) => Number.isInteger(n) && n >= 0);
			out.push({ type, q: val("q"), options, correct: correct.length ? correct : [0], explain });
		} else if (type === "number") {
			const q = { type, q: val("q"), answer: val("answer"), unit: val("unit"), explain };
			if (val("tol") !== "") q.tol = val("tol");
			else if (li.dataset.tolrel) q.tol_rel = Number(li.dataset.tolrel);
			out.push(q);
		} else if (type === "cloze") {
			out.push({ type, text: val("text"), explain });
		} else {
			out.push({ type: "text", q: val("q"), solution: val("solution"), explain });
		}
	}
	return out;
}

/** Ungespeicherte Änderungen im offenen Lektions-Editor? */
export function lessonEditorDirty(root) {
	const ed = root?.querySelector?.("[data-zseditor]");
	return !!ed?._opened && Object.keys(lessonChanges(ed)).length > 0;
}

const readLesson = (ed) => ({
	summary: ed.querySelector('[name="ed-summary"]')?.value.trim() ?? "",
	body: ed.querySelector('[name="ed-body"]').value,
	quiz: readQuizFromDom(ed),
});

// Nur was seit dem Öffnen geändert wurde: Unberührtes überschreibt weder neue Texte der KI noch setzt es das Quiz zurück.
function lessonChanges(ed) {
	const cur = readLesson(ed), old = ed._opened, patch = {};
	for (const k of Object.keys(cur)) if (JSON.stringify(cur[k]) !== JSON.stringify(old[k])) patch[k] = cur[k];
	return patch;
}

export function wireLessonEditor(root, tl, node, { onDone }) {
	const ed = root.querySelector("[data-zseditor]");
	if (!ed) return;
	ed._opened = readLesson(ed);
	const list = ed.querySelector(".zs-qe-list");
	const bodyTa = ed.querySelector('[name="ed-body"]');
	const preview = ed.querySelector(".zs-ed-preview");

	ed.addEventListener("click", async (e) => {
		const del = e.target.closest("[data-qe-del]");
		if (del) {
			del.closest(".zs-qe-item")?.remove();
			ed.querySelectorAll(".zs-qe-item .zs-q-no").forEach((el, idx) => { el.textContent = String(idx + 1); });
			return;
		}
		const act = e.target.closest("[data-zsed]")?.dataset.zsed;
		if (!act) return;
		if (act === "cancel") { onDone?.(false); return; }
		if (act === "preview") {
			const show = preview.hidden;
			preview.hidden = !show;
			bodyTa.hidden = show;
			if (show) {
				preview.innerHTML = U.md(bodyTa.value || "");
				U.renderMath?.(preview);
			}
			return;
		}
		if (act === "addq") {
			const idx = list.children.length;
			list.insertAdjacentHTML("beforeend", quizEditorRow({ type: "choice", q: "", options: ["Option A", "Option B"], correct: [0] }, idx));
			list.lastElementChild?.querySelector('[data-qf="q"]')?.focus();
			return;
		}
		if (act === "save") {
			const patch = lessonChanges(ed);
			if (!Object.keys(patch).length) { onDone?.(false); return; }
			const cur = ZS_STORE.getSync(tl.id);
			if (!cur?.nodes?.some((n) => n.id === node.id)) { U.toast?.("Diese Lektion wurde inzwischen gelöscht.", "error"); return; }
			const out = ZS_CORE.applyEdit(cur, { title: cur.title, nodes: [{ id: node.id, ...patch }] });
			if (out.error) { U.toast?.(out.error.replace(/^edit_timeline: /, ""), "error"); return; }
			if (!await ZS_STORE.put(out.timeline)) return;
			U.toast?.("Lektion gespeichert.", "success");
			onDone?.(true);
		}
	});

	ed.addEventListener("change", (e) => {
		const sel = e.target.closest('select[data-qf="type"]');
		if (!sel) return;
		const li = sel.closest(".zs-qe-item");
		const idx = [...list.children].indexOf(li);
		const qText = li.querySelector('[data-qf="q"]')?.value || "";
		const explain = li.querySelector('[data-qf="explain"]')?.value || "";
		const tpl = { type: sel.value, q: qText, options: ["Option A", "Option B"], correct: [0], answer: "", text: "", solution: "", explain };
		li.outerHTML = quizEditorRow(tpl, idx);
	});
}
