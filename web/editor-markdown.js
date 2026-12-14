"use strict";

// Markdown (pg.content) ↔ Editor-Blöcke im Rust-Kern (core/impala-markdown). Die Blockobjekte
// haben dieselbe Form wie bisher ({ id, type, text, … }).
import { U } from "./util.js";
import { CORE } from "./rust-core.js";

export const FENCE = "``" + "`";
export const LISTY = { bullet: 1, number: 1, todo: 1 };
// Blocktypen mit EINEM editierbaren Rich-Text-Feld (block.text)
export const TEXTY = { p: 1, h1: 1, h2: 1, h3: 1, bullet: 1, number: 1, todo: 1, quote: 1 };

export const parse = (md, uidGenerator) => CORE.mdParse(String(md || ""), typeof uidGenerator === "function" ? uidGenerator : U.uid);
export const serialize = (blocks = []) => CORE.mdSerialize(blocks);
// Fremdänderung: unveränderte Blöcke behalten ihre IDs (Fokus/Caret im bearbeiteten Feld bleiben).
export const keepIds = (old, next) => CORE.mdKeepIds(old, next);
export const serializeBlock = (b) => CORE.mdSerializeBlock(b);
export const mimeFromName = (name) => CORE.mdMimeFromName(String(name || ""));
// Klartext eines Blocks (z. B. Vorderseite einer Karte aus einem Block).
export const plainTextOf = (b) => CORE.mdPlainText(b);

export const shortcutType = (line) => CORE.mdShortcutType(String(line || ""));
// „Umwandeln in“ ohne Inhaltsverlust (Tabelle → Text, Code → Toggle …), neue Kind-Blöcke mit U.uid.
export const turnIntoBlock = (block, targetType) => CORE.mdTurnInto(block, targetType, U.uid);
export const continuationBlock = (block, newId) => CORE.mdContinuationBlock(block, newId);
export const indentBlock = (block, delta) => CORE.mdIndentBlock(block, delta);
export const listNumbers = (blocks) => CORE.mdListNumbers(blocks);
export const editorTrigger = (beforeCaret) => CORE.mdEditorTrigger(String(beforeCaret || ""));
export const slashCommands = (query) => CORE.mdSlashCommands(String(query || ""));
export const wrapMarkers =(text, start, end, before, after) => CORE.mdWrapMarkers(String(text || ""), start, end, before, after);
