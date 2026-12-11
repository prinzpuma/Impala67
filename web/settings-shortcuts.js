// Tastenkürzel-Übersicht (Einstellungen → App & Speicher). Eigene Datei, weil es sie nur in der PWA gibt
// (Tastatur am Rechner); tools/ui-abgleich.mjs zählt ihre Texte darum nicht als native Lücke.
import { U } from "./util.js";

const e = (value) => U.esc(String(value ?? ""));

export function shortcutsHtml() {
	const sections = [
		["Navigation & Ansicht", [
			["Suche & Befehlsmenü", ["Strg", "K"]],
			["Treffer im neuen Tab öffnen", ["⇧", "↵"]],
			["Seitenleiste ein-/ausklappen", ["Strg", "B"]],
			["Direkt zu offenem Tab wechseln", ["Strg", "1–9"]],
			["Neuen Tab öffnen", ["Alt", "T"]],
			["Im Verlauf zurück / vor", ["Alt", "← / →"]],
			["Geteilte Ansicht (Split-View)", ["Alt", "S"]],
			["Seite in rechter Spalte öffnen", ["Alt", "Klick"]],
			["Spracheingabe für KI-Coach", ["Alt", "Leertaste"]],
			["Menüs, Suche oder Dialog schließen", ["Esc"]],
		]],
		["Editor", [
			["Block-Menü an der Schreibmarke", ["/"]],
			["Fett / Kursiv / Unterstrichen", ["Strg", "B / I / U"]],
			["Inline-Code", ["Strg", "E"]],
			["Durchgestrichen", ["Strg", "⇧", "S"]],
			["Rückgängig / Wiederholen", ["Strg", "Z / Y"]],
			["Block bzw. ganze Seite markieren", ["Strg", "A"]],
		]],
		["Karteikarten", [
			["Antwort zeigen / als „Gut“ bewerten", ["Leertaste", "↵"]],
			["Bewerten (Nochmal · Schwer · Gut · Einfach)", ["1–4"]],
		]],
	];
	return sections.map(([head, list]) =>
		'<div class="settings-sc-block"><h4 class="settings-sc-head">' + e(head) + "</h4>" +
		list.map(([label, keys]) =>
			'<div class="settings-sc-row"><span>' + e(label) + '</span><span class="settings-sc-keys">' +
			keys.map((k) => "<kbd>" + e(k) + "</kbd>").join("") + "</span></div>"
		).join("") + "</div>"
	).join("");
}
