// core/tools/gen-golden-search.mjs
// Golden-Files für impala-search: Palette (preview, highlight_ranges).
// Die Einstellungssuche ist Rust-only (settings_catalog.rs); settings_search.json ist der eingefrorene JS-Stand.
// Ausführung: node core/tools/gen-golden-search.mjs

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.join(here, "../impala-search/tests/golden");

// 1. Palette Golden
const previewCases = [
	{ input: "  a\n\n b\t", output: "a b" },
	{ input: "x".repeat(200), output: "x".repeat(110) },
	{ input: "   Hello   world!  \nThis is a test.\t\tOk?  ", output: "Hello world! This is a test. Ok?" },
	{ input: "", output: "" },
	{ input: "   ", output: "" },
];

const highlightCases = [
	{ text: "Foto und foto, Fotos", query: "foto", terms: ["fotos"], want: [[0, 4], [9, 13], [15, 19]] },
	{ text: "Größe", query: "grö", terms: [], want: [[0, 4]] }, // "Grö" in "Größe" (Grö is 4 bytes in utf-8)
	{ text: "abc", query: "", terms: [], want: [] },
	{ text: "Karten wiederholen — 3 fällig", query: "karte", terms: ["karten"], want: [[0, 5]] },
	{ text: "Neuer Chat mit KI", query: "chat", terms: [], want: [[6, 10]] },
];

fs.writeFileSync(path.join(outDir, "palette.json"), JSON.stringify({
	previews: previewCases,
	highlights: highlightCases,
}, null, 2) + "\n");

console.log("Golden-Files für die Palette erfolgreich erzeugt.");
