// Datenbank-Seite (pg.db): Unterseiten als Liste; jede Zeile zeigt ihre Eigenschaften als
// umbrechendes Raster – passt immer in die Textbreite, kein seitliches Scrollen.
// Zell-Änderungen laufen über .db-cell als pageUpdate-Event (app.js, change-Listener).
import { CORE } from "./rust-core.js";
import { STATE } from "./state.js";
import { U } from "./util.js";
import { icon, pageIcon } from "./icons.js";

const esc = U.esc;
// Farben, Feldbreite und Datumstext rechnet der Kern (impala-model db_view.rs), gleich in allen Versionen.
const WIDTH_CLASS = { full: " db-full", double: " db-wide", single: "" };

function showHtml(cell, raw) {
	if (!raw) return '<span class="db-empty">–</span>';
	if (!cell.text) return cell.pills.map((p) => `<span class="db-pill db-tone-${p.tone}">${esc(p.text)}</span>`).join("");
	return esc(cell.text);
}

// Ein Feld: in Ruhe die Anzeige (Chips/Text, bricht um), beim Bearbeiten das darübergelegte
// Eingabefeld (CSS :focus-within) – ein Feld, kein Extra-Zustand. <label>: Klick fokussiert.
function fieldHtml(row, col, listId) {
	const raw = String((row.props || {})[col.name] ?? "");
	const t = col.type || "text";
	// Leere Felder behalten ihren Platz; CSS macht sie erst bei Hover/Fokus der Karte sichtbar.
	const cell = CORE.dbCell(t, raw);
	const cls = "db-prop" + WIDTH_CLASS[cell.width] + (cell.readOnly ? " db-ro" : "") + (raw.trim() ? "" : " db-blank");
	const label = `<span class="db-label">${esc(col.name)}</span>`;
	if (cell.readOnly) return `<div class="${cls}">${label}<div class="db-val"><span class="db-show">${showHtml(cell, raw)}</span></div></div>`;
	// Nur echte ISO-Tage als Datumsfeld; Bereiche/Freitext bleiben Text, sonst gingen sie beim Speichern verloren.
	const type = cell.dateField ? ' type="date"' : t === "number" ? ' inputmode="decimal"' : "";
	return `<label class="${cls}">${label}<span class="db-val"><input class="db-cell"${type} data-dbrow="${row.id}" data-dbcol="${esc(col.name)}" value="${esc(raw)}"` +
		`${listId ? ` list="${listId}"` : ""} autocomplete="off" spellcheck="false"><span class="db-show" aria-hidden="true">${showHtml(cell, raw)}</span></span></label>`;
}

// Vorschlagsliste je Auswahl-Spalte: alle bereits benutzten Werte (für Tippen/Wählen)
function datalist(id, col, rows) {
	if (col.type !== "select" && col.type !== "status") return "";
	const vals = [...new Set(rows.map((r) => String((r.props || {})[col.name] ?? "").trim()).filter(Boolean))];
	return vals.length ? `<datalist id="${id}">${vals.map((s) => `<option value="${esc(s)}">`).join("")}</datalist>` : "";
}

// Spalten für „Als Vorlesungsübersicht“ im ⋯-Menü; die erste Zahlenspalte wird zur Laufnummer.
export const lectureSchema = () => CORE.dbLectureSchema();

export function dbViewHtml(pg) {
	const all = ((pg.db && pg.db.schema) || []).filter((c) => c.type !== "title");
	// Die erste Zahlenspalte (Nr/VL) ist die Laufnummer: kein eigenes Feld, sondern „#1“ vor dem Titel.
	const numCol = all.find((c) => c.type === "number");
	const cols = all.filter((c) => c !== numCol);
	const rows = STATE.childrenOf(pg.id, pg.workspaceId);
	const no = (r) => String((numCol && (r.props || {})[numCol.name]) ?? "").trim();
	const lists = cols.map((c, i) => datalist(`dbl-${pg.id}-${i}`, c, rows));
	const items = rows.map((r) => '<article class="db-item">' +
		`<button class="db-open" data-page="${r.id}" title="Öffnen">${no(r) ? `<span class="db-no">#${esc(no(r))}</span>` : ""}<span class="db-open-ic">${pageIcon(r, "note")}</span><span class="db-open-t">${esc(r.title || "Unbenannt")}</span></button>` +
		(cols.length ? '<div class="db-props">' + cols.map((c, i) => fieldHtml(r, c, lists[i] && `dbl-${pg.id}-${i}`)).join("") + "</div>" : "") +
		"</article>").join("");
	return '<section class="db-view" aria-label="Datenbank">' +
		`<div class="db-bar">${rows.length} ${rows.length === 1 ? "Eintrag" : "Einträge"}</div>` +
		`<div class="db-list">${items}</div>` +
		`<button class="db-add-row" data-dbnewrow="${pg.id}">${icon("plus")}Neue Zeile</button>${lists.join("")}</section>`;
}
