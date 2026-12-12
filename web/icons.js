// Zentrale Icons: alle Symbole liegen einmal in icons.svg (Sprite) und werden hier per <use>
// referenziert. Auflösung von Seiten-Icons, Farben und bereinigten Titeln kommt aus dem Rust-Kern
// (core/impala-model/src/icon.rs), damit PWA, Android und iPad zu 100 % identisch arbeiten.
import { CORE } from "./rust-core.js";

const SPRITE = "icons.svg";

// icon("trash") → SVG-String. cls: zusätzliche Klassen; size: feste Pixelgröße (sonst 1em).
export function icon(name, cls = "", size = 0) {
	const dim = size ? ' width="' + size + '" height="' + size + '"' : "";
	return '<svg class="i' + (cls ? " " + cls : "") + '"' + dim + ' aria-hidden="true" focusable="false"><use href="' + SPRITE + "#" + name + '"/></svg>';
}

// Löst Symbolname und optionale Farbe einer Seite über den Rust-Kern auf.
export function resolvePageIcon(pg, hasKids = false) {
	return CORE.resolvePageIcon(
		String(pg?.icon || ""),
		String(pg?.title || ""),
		String(pg?.kind || ""),
		!!pg?.db,
		!!pg?.pdfId,
		!!(pg?.daily || pg?.dailyRoot),
		!!hasKids,
	);
}

// Anzeigetitel ohne führende Emojis (gespeicherter Titel bleibt unverändert).
export function pageTitle(pgOrTitle, fallback = "") {
	const raw = typeof pgOrTitle === "string" ? pgOrTitle : String(pgOrTitle?.title || "");
	const clean = CORE.displayPageTitle(raw).trim();
	return clean || fallback;
}

// Einheitliches Seiten-Icon (SVG + optionale Farbklasse) für Seitenbaum, Tabs, Breadcrumbs,
// Seitenkopf, Suche, Bibliothek und Dialoge.
export function pageIcon(pg, fallback = "note", cls = "", hasKids = false) {
	const resolved = resolvePageIcon(pg, hasKids);
	let name = resolved.name;
	if (!pg?.icon && name === "note" && fallback && fallback !== "note") name = fallback;
	if (!name) return "";
	const colCls = resolved.color ? "ic-col-" + resolved.color : "";
	const fullCls = [cls, colCls].filter(Boolean).join(" ");
	return icon(name, fullCls);
}

export const formatPageIcon = (name, color = "") => CORE.formatPageIcon(String(name || ""), String(color || ""));
export const pickerIcons = () => CORE.pickerIcons();
export const iconColors = () => CORE.iconColors();

// Icon vor einem Text (Knopf, Menüeintrag, Überschrift): mit festem Abstand nach rechts.
export const lead = (name) => icon(name, "i-lead");
