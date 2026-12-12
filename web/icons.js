// Zentrale Icons: alle Symbole liegen einmal in icons.svg (Sprite) und werden hier per <use>
// referenziert. Der Browser lädt die Datei nur einmal (Service-Worker-Cache), Farbe und
// Strichstärke kommen per CSS (.i in css/base.css). Keine Inline-SVGs oder Emojis als UI-Icons.
import { escapeHtml as esc } from "./html-escape.js";

const SPRITE = "icons.svg";

// icon("trash") → SVG-String. cls: zusätzliche Klassen; size: feste Pixelgröße (sonst 1em).
export function icon(name, cls = "", size = 0) {
	const dim = size ? ' width="' + size + '" height="' + size + '"' : "";
	return '<svg class="i' + (cls ? " " + cls : "") + '"' + dim + ' aria-hidden="true" focusable="false"><use href="' + SPRITE + "#" + name + '"/></svg>';
}

// Seiten-Icon: ein selbst gewähltes Emoji bleibt Inhalt des Nutzers. Die früher automatisch
// vergebenen Standard-Emojis (Heft, PDF, Notiz, Daily Note) werden als SVG gezeigt.
const DEFAULT_PAGE_EMOJI = { "📓": "notebook", "📄": "file", "📝": "note", "📅": "calendar" };

// Zuordnung häufiger Seiten-/Fach-Emojis zu den passenden SVGs aus icons.svg (für den Seitenbaum).
const EMOJI_TO_ICON = {
	"🔥": "flame",
	"🎓": "graduation",
	"💻": "laptop", "🖥": "laptop", "⌨": "laptop",
	"⚡": "zap",
	"📐": "ruler", "📏": "ruler",
	"🔌": "plug",
	"🧪": "flask", "⚗": "flask",
	"🧱": "atom", "⚛": "atom",
	"🏗": "layers", "⚙": "gear", "🔧": "gear",
	"🧲": "magnet",
	"📚": "library", "📖": "book-open", "📕": "book", "📗": "book", "📘": "book", "📙": "book",
	"🃏": "cards", "🗂": "cards",
	"🎬": "film", "🎥": "film",
	"🛒": "cart",
	"🔗": "link",
	"🔋": "battery-low",
	"👋": "hand",
	"💡": "bulb",
	"🎯": "target",
	"🧠": "brain",
	"⭐": "star", "🌟": "star", "✨": "sparkles",
	"🚀": "rocket",
	"📌": "pin", "📍": "pin",
	"🔒": "lock",
	"☕": "coffee",
	"🌱": "sprout",
	"⛰": "mountain", "🏔": "mountain",
	"🎉": "party",
	"🎨": "palette",
	"🎮": "gamepad",
	"🎧": "headphones",
	"📷": "camera",
	"📊": "chart", "📈": "trending-up",
	"📋": "note", "📝": "note", "📄": "file", "📓": "notebook", "📅": "calendar", "📁": "folder", "📂": "folder",
};

const LEADING_EMOJI_RE = /^((?:[\p{Extended_Pictographic}\u2600-\u27BF][\uFE0E\uFE0F\u200D\p{Emoji_Modifier}]*)+)\s*/u;

function normEmoji(s) {
	return String(s || "").replace(/[\uFE0E\uFE0F]/g, "").trim();
}

export function stripLeadingEmoji(title) {
	const raw = String(title || "");
	const stripped = raw.replace(LEADING_EMOJI_RE, "");
	return stripped || raw;
}

export function treePageIcon(pg, hasKids = false, cls = "row-icon") {
	const own = normEmoji(pg && pg.icon);
	if (own && EMOJI_TO_ICON[own]) return icon(EMOJI_TO_ICON[own], cls);
	const titleMatch = pg && pg.title ? String(pg.title).match(LEADING_EMOJI_RE) : null;
	if (titleMatch) {
		const leadKey = normEmoji(titleMatch[1]);
		if (EMOJI_TO_ICON[leadKey]) return icon(EMOJI_TO_ICON[leadKey], cls);
	}
	const name = (pg && pg.db ? "grid"
		: pg && pg.kind === "heft" ? "notebook"
		: pg && pg.pdfId ? "file"
		: pg && (pg.daily || pg.dailyRoot) ? "calendar"
		: hasKids ? "folder"
		: "note");
	return icon(name, cls);
}

export function pageIcon(pg, fallback = "note", cls = "") {
	const own = pg && pg.icon;
	if (own && !DEFAULT_PAGE_EMOJI[own]) return '<span class="page-emoji' + (cls ? " " + cls : "") + '">' + esc(own) + "</span>";
	const name = DEFAULT_PAGE_EMOJI[own] || (pg && pg.kind === "heft" ? "notebook" : pg && pg.pdfId ? "file" : pg && (pg.daily || pg.dailyRoot) ? "calendar" : fallback);
	return name ? icon(name, cls) : "";
}

// Icon vor einem Text (Knopf, Menüeintrag, Überschrift): mit festem Abstand nach rechts.
export const lead = (name) => icon(name, "i-lead");
