"use strict";

import { U } from "./util.js";
import { S, STATE } from "./state.js";
import { icon, lead } from "./icons.js";
import { BUS } from "./event-bus.js";
import { CORE } from "./rust-core.js";

// Schulnoten: persistiert jede Änderung im Event-Log (gradeAdd/gradeDelete),
// damit sie mit dem bestehenden Drive-Sync zwischen Geräten repliziert wird.
export const SCHULNOTEN = (() => {
	const localDate = () => U.dayKey();

	async function addGrade({ subject, grade, weight, date, comment }) {
		// Prüfung, Hinweistexte und Komma/Punkt im Kern, gleich für alle Versionen.
		const input = JSON.parse(CORE.parseGradeInput(String(subject || ""), String(grade ?? ""), String(weight ?? "")));
		if (input.error) throw new Error(input.error);
		await STATE.dispatch("gradeAdd", {
			id: U.uid(),
			subject: String(subject).trim(),
			grade: input.grade,
			weight: input.weight,
			date: date || localDate(),
			comment: String(comment || "").trim(),
		});
	}

	async function deleteGrade(id) {
		await STATE.dispatch("gradeDelete", { id });
	}

	function exportMarkdown() {
		return STATE.exportGradesMarkdown(localDate());
	}

	// Farbe der Note über die Klassen .grade-t1 … .grade-t5 (css/lernen.css)
	const gradeClass = ({ tier }) => "grade-t" + tier;

	function render(container) {
		if (!container) return;
		const { count, average, subjects } = STATE.gradeOverview();
		let html = '<section class="noten-wrap">' +
			'<header class="section-head"><h2>' + lead("graduation") + 'Schulnoten</h2>' +
			'<span class="hint">' + (average ? 'Gesamtschnitt: <b>' + average.text + '</b>' : count) + '</span>' +
			'<button type="button" class="mini" data-noten-export="1">↓ Markdown</button></header>' +
			'<form class="noten-form" id="notenForm">' +
			'<input name="subject" placeholder="Fach" autocomplete="off" required>' +
			'<input name="grade" type="number" min="1" max="6" step="any" placeholder="Note" required>' +
			'<input name="weight" type="number" min="0.25" max="20" step="0.25" value="1" aria-label="Gewichtung">' +
			'<input name="date" type="date" value="' + localDate() + '" aria-label="Datum">' +
			'<input name="comment" placeholder="Kommentar (optional)">' +
			'<button class="mini" type="submit">＋ Eintragen</button></form>';

		if (!subjects.length) {
			html += '<p class="hint noten-empty">Trag die erste Note ein — der gewichtete Schnitt erscheint sofort.</p>';
		} else {
			for (const { subject, average: avg, grades } of subjects.sort((a, b) => U.cmpDe(a.subject, b.subject))) {
				html += '<article class="noten-subject"><header><b>' + U.esc(subject) + '</b><span class="' + gradeClass(avg) + '">Ø ' + avg.text + '</span></header>' +
					'<table class="noten-table"><thead><tr><th>Note</th><th>Gew.</th><th>Datum</th><th>Kommentar</th><th></th></tr></thead><tbody>';
				for (const entry of grades) {
					html += '<tr><td class="' + gradeClass(entry.grade) + '"><b>' + entry.grade.text + '</b></td><td>' + entry.weight + '</td><td>' + U.esc(entry.date) + '</td><td>' + U.esc(entry.comment || '') + '</td>' +
						'<td><button type="button" class="mini danger" data-noten-delete="' + entry.id + '" title="Note löschen">' + icon("trash") + '</button></td></tr>';
				}
				html += '</tbody></table></article>';
			}
		}
		// Neuzeichnen im Hintergrund (Sync, Lernzeit) darf eine halb getippte Note nicht löschen.
		const old = container.querySelector("#notenForm");
		const typed = old && !old.dataset.sent ? [...old.elements].map((el) => el.value) : [];
		const caret = document.activeElement?.selectionStart; // null bei Zahl und Datum
		const focused = typed.length ? [...old.elements].indexOf(document.activeElement) : -1;
		container.innerHTML = html + '</section>';

		const form = container.querySelector("#notenForm");
		typed.forEach((value, i) => { if (form.elements[i].name) form.elements[i].value = value; });
		if (focused >= 0) {
			form.elements[focused].focus();
			if (caret != null) form.elements[focused].setSelectionRange(caret, caret);
		}
		form.addEventListener("submit", async (event) => {
			event.preventDefault();
			const data = new FormData(form);
			form.dataset.sent = "1"; // eingetragen: Das Formular beginnt wieder leer
			try {
				await addGrade({
					subject: data.get("subject"), grade: data.get("grade"), weight: data.get("weight"),
					date: data.get("date"), comment: data.get("comment"),
				});
				U.toast("Note eingetragen.", "success");
			} catch (error) {
				delete form.dataset.sent;
				U.toast(error.message || "Note konnte nicht gespeichert werden.", "error");
			}
		});

		// `onclick` statt addEventListener: render() kann nach einem State-Update
		// mehrfach laufen, ohne zusätzliche Listener am Hauptbereich anzuhäufen.
		container.onclick = async (event) => {
			const remove = event.target.closest("[data-noten-delete]");
			if (remove) {
				await deleteGrade(remove.dataset.notenDelete);
				U.toast("Note gelöscht.", "success");
				return;
			}
			if (event.target.closest("[data-noten-export]")) {
				// Gemeinsamer Download-Helfer: Er gibt die URL erst nach 5 s frei. Das sofortige
				// Freigeben hier (Timeout 0) ließ den Download in Safari teils ins Leere laufen.
				U.downloadBlob("schulnoten.md", new Blob([exportMarkdown()], { type: "text/markdown;charset=utf-8" }));
			}
		};
	}


	document.addEventListener("click", (event) => {
		if (!event.target.closest || !event.target.closest("[data-noten-open]")) return;
		event.preventDefault();
		BUS.emit("tabs:open-view", "noten");
	});

	return { render };
})();
