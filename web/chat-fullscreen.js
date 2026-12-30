"use strict";

import { S, STATE } from "./state.js";
import { BUS } from "./event-bus.js";
import { CHATS } from "./chats.js";
import { AI } from "./ai.js";
import { U } from "./util.js";
import { PDFS } from "./pdfs.js";
import { RENDER } from "./render.js";
import { POPOVERS } from "./popovers.js";
import { VOICE } from "./voice.js";
import { icon } from "./icons.js";
import { CORE } from "./rust-core.js";

// chat-fullscreen.js — Steuerung für BEIDE Chat-Flächen (Seitenpanel + Chat-Tab).
// Der Dateiname bleibt, weil main.js, app.js und der Service-Worker darauf zeigen.
//
// Aufräumrunde (31. Juli 2026):
//  • EIN Nachschlagen statt "S.chat.find(...) || S.sideChat.find(...)" an fünf Stellen:
//    find(mid) liefert Fläche, Liste, Index und Nachricht.
//  • EIN Zeichenpfad: paint(isSide)/repaint() statt gemischter Prüfungen auf S.view,
//    S.aiActiveChatType und zusätzlichem render() hinterher.
//  • EIN Laufzustand: setBusy() setzt/räumt aiBusy, Draft, Status und Senden-Knopf.
//  • refineMessage: Position wird gegen die AKTUELLE Liste geklemmt, die Nachricht bleibt
//    vollständig erhalten (Änderungskarten, Undo-Daten, Anhänge), Abbruch ist kein Fehler.
//  • Anhänge lassen sich einzeln entfernen — vorher leerte jeder Knopf alle drei.
//  • Chat-Löschen läuft über CHATS.remove statt über eine gekürzte Liste.

// WURZEL des Startabsturzes „Cannot access 'RENDER' before initialization“: render.js hängt in
// einem Import-Ring (render → settings → app → render), und app.js lädt diese Datei. Sie wurde
// dadurch ausgewertet, BEVOR render.js seine Exporte gesetzt hatte — ein Alias zur Auswertungs-
// zeit knallt dann sofort. Direkte Zugriffe wirken erst beim Aufruf und sind damit unabhängig
// von der Ladereihenfolge. Kein Alias hier wieder einführen.

// ---------- Flächen & Zeichnen ----------
const listOf = (isSide) => (isSide ? S.sideChat : S.chat);
const paint = (isSide) => (isSide ? RENDER.renderChat() : RENDER.renderMainChatLog());
const repaint = () => { RENDER.renderChat(); if (S.view === "chat" || S.aiActiveChatType === "full") RENDER.renderMainChatLog(); };
const saveChat = (isSide, list, id) => list
	? CHATS.persist(list, isSide ? "sideChatId" : "currentChatId", id)
	: (isSide ? saveSideChat() : saveCurrentChat());
const currentId = (isSide) => isSide ? S.sideChatId : S.currentChatId;
// Eine geänderte Nachricht speichern. Ist die Liste zum Bearbeiten gekürzt, nur im gespeicherten Chat ersetzen:
// Sonst schriebe sie die Kürzung fest, und alles nach der bearbeiteten Nachricht wäre weg.
function saveMessage(isSide, list, id, msg) {
	if (!editing.has(list)) { saveChat(isSide, list, id); return; }
	const full = [...(CHATS.get(id)?.messages || [])];
	const at = full.findIndex((m) => m.mid === msg.mid);
	if (at < 0) return;
	full[at] = msg;
	saveChat(isSide, full, id);
}
// Nur der Chat zählt, nicht die Fläche: Ein laufender Panel-Chat kann inzwischen als Tab offen sein.
const isActiveRun = (isSide, id = currentId(isSide)) => S.aiBusy && !!id && S.aiActiveChatId === id;

// Nachricht per mid finden — egal in welcher Fläche sie liegt.
function find(mid) {
	if (!mid) return null;
	for (const isSide of [false, true]) {
		const list = listOf(isSide);
		const idx = list.findIndex((x) => x.mid === mid);
		if (idx !== -1) return { isSide, list, idx, msg: list[idx] };
	}
	return null;
}

// Streaming-Renderings auf einen Frame zusammenfassen — je Fläche getrennt, sonst schluckte
// ein laufender Vollbild-Stream die Klicks im Seitenpanel (und umgekehrt).
const paintQueued = new Set();
function schedulePaint(isSide) {
	if (paintQueued.has(isSide)) return;
	paintQueued.add(isSide);
	requestAnimationFrame(() => { paintQueued.delete(isSide); paint(isSide); });
}

// Offene Chats folgen dem gespeicherten Stand (anderes Gerät, zweiter Tab, andere Fläche). Vorher blieb die alte
// Fassung stehen, und schon das Wechseln des Chats schrieb sie über die neuere bzw. belebte einen gelöschten Chat.
function followStored() {
	let changed = false;
	for (const isSide of [false, true]) {
		const id = currentId(isSide);
		if (!id || (S.aiBusy && S.aiActiveChatId === id)) continue;
		if (S.chatSessions?.[id]?.deleted) {
			forgetChat(id);
			changed = true;
			continue;
		}
		const list = CHATS.newer(id, listOf(isSide));
		if (!list) continue;
		if (isSide) S.sideChat = list; else S.chat = list;
		changed = true;
	}
	return changed;
}
STATE.onRemoteApplied((types) => {
	if ((types.has("chatUpsert") || types.has("chatDelete")) && followStored()) RENDER.render();
});

// Zum Bearbeiten gekürzte Listen: Erst das Absenden macht die Kürzung gültig. Vorher schrieb schon das Wechseln
// des Chats den gekürzten Stand fest, und alles nach der bearbeiteten Nachricht war weg.
const { editing } = CHATS;
// Beim Umformulieren fehlt die alte Antwort in der Liste, bis die neue da ist: Auch das ist kein Stand zum Speichern.
let refining = null;
const savable = (list) => list !== refining && !editing.has(list);
export function saveCurrentChat() { if (savable(S.chat)) CHATS.persist(S.chat, "currentChatId"); }
export function saveSideChat() { if (savable(S.sideChat)) CHATS.persist(S.sideChat, "sideChatId"); }

// Der Chat einer Fläche wird verlassen: Sein Anhang geht nicht mit in den nächsten, und ein begonnenes Bearbeiten
// ist abgebrochen – der volle Verlauf steht wieder da, und der alte Text hängt sich nirgends unten an.
export function leaveChat(isSide) {
	if (S.pendingAttachmentTarget === (isSide ? "side" : "full")) handleRemoveAttachment();
	if (!editing.has(listOf(isSide))) return;
	const full = CHATS.messages(currentId(isSide));
	if (isSide) S.sideChat = full; else S.chat = full;
	const inp = U.el(isSide ? "chatInput" : "mainChatInput");
	if (!inp) return;
	inp.value = "";
	inp.dispatchEvent(new Event("input", { bubbles: true }));
}
BUS.on("chat:leave", leaveChat);

/** Esc im Eingabefeld: Bearbeiten abbrechen. */
export function cancelEdit(isSide) {
	if (!editing.has(listOf(isSide))) return false;
	leaveChat(isSide);
	RENDER.render();
	return true;
}

// Senden-Knopf ⇄ ⏹-Abbrechen spiegeln (app.js hält ihn beim Tippen über syncComposer aktuell)
function updateSubmitButtons() {
	for (const isSide of [true, false]) {
		const btn = U.el(isSide ? "chatSubmit" : "mainChatSubmit");
		if (!btn) continue;
		const busy = isActiveRun(isSide);
		const inp = U.el(isSide ? "chatInput" : "mainChatInput");
		btn.disabled = busy ? false : !inp?.value.trim();
		btn.innerHTML = icon(busy ? "stop" : "arrow-up");
		btn.title = busy ? "Antwort abbrechen" : "Senden";
		btn.classList.toggle("busy", busy);
	}
}

BUS.on("chat:submit-buttons", updateSubmitButtons);

function setBusy(isSide, busy, id = currentId(isSide)) {
	S.aiBusy = busy;
	S.aiActiveList = busy ? listOf(isSide) : null;
	S.aiDraft = "";
	S.aiThinkingDraft = "";
	if (busy) {
		S.aiActiveChatType = isSide ? "side" : "full";
		S.aiActiveChatId = id;
		S.aiStatus = "…denkt nach…";
		S.thinkingLiveExpanded = false;
	}
	paint(isSide);
	updateSubmitButtons();
}

// ---------- Antwort umformulieren ----------
const REFINE_PROMPTS = Object.fromEntries(JSON.parse(CORE.refineModes()).map((r) => [r.id, r.prompt]));

export async function refineMessage(mid, mode) {
	if (S.aiBusy) return;
	const hit = find(mid);
	if (!hit || hit.msg.role !== "assistant") return;
	const { isSide, list, idx, msg } = hit;
	const runId = currentId(isSide);
	const history = list.slice(0, idx)
		.filter((m) => m.role === "user" || m.role === "assistant")
		.map((m) => ({ role: m.role, content: m.content || "" }));
	history.push({ role: "assistant", content: msg.content || "" });

	// Alte Antwort verschwindet sofort; die neue wächst wie eine ganz normale Antwort.
	refining = list;
	list.splice(idx, 1);
	setBusy(isSide, true, runId);

	// Nur echtes Modell-Reasoning zeigen — kein Platzhalter, der wie ein Gedankengang aussieht.
	let content = msg.content, reasoning = "", refined = false;
	try {
		content = await AI.refine(history, REFINE_PROMPTS[mode] || REFINE_PROMPTS.same, (text) => {
			S.aiDraft = text;
			schedulePaint(isSide);
		}, (text) => {
			reasoning = text;
			S.aiThinkingDraft = reasoning;
			schedulePaint(isSide);
		});
		refined = true;
	} catch (err) {
		if (err?.name !== "AbortError") U.toast("Anpassen fehlgeschlagen: " + (err?.message || err), "error");
	}
	setBusy(isSide, false);
	// In dieselbe Sitzung einsetzen, auch wenn inzwischen ein anderer Chat sichtbar ist.
	// Alle Felder der Originalnachricht bleiben erhalten (Karten, Undo, Anhänge, mid).
	const target = list;
	const next = { ...msg, content, reasoning: refined ? (reasoning.trim() || null) : msg.reasoning, reasoningExpanded: false };
	target.splice(Math.min(idx, target.length), 0, next);
	refining = null;
	saveMessage(isSide, target, runId, next);
	repaint();
}

// ---------- Senden (Seitenpanel und Chat-Tab) ----------
export async function sendChatMessage(text, type) {
	const isSide = (type || "side") !== "full";
	const kind = isSide ? "side" : "full";
	const mine = S.pendingAttachmentTarget === kind;
	const pdf = mine && !!S.pendingPdf, txt = mine && !!S.pendingTextFile, img = mine && !!S.pendingImage;
	if ((!text && !pdf && !txt && !img) || S.aiBusy) return;
	const idKey = isSide ? "sideChatId" : "currentChatId";
	if (!S[idKey]) S[idKey] = U.uid();
	const runId = S[idKey], target = listOf(isSide);
	if (editing.delete(target)) AI.forgetSession(runId);

	setBusy(isSide, true, runId);
	try {
		const fallback = pdf ? "Analysiere das angehängte PDF."
			: txt ? "Fasse die angehängte Datei zusammen."
			: "Beschreibe das angehängte Bild.";
		const answer = await AI.agent(text || fallback, kind, (tool) => {
			S.aiStatus = tool + "…";
			schedulePaint(S.sideChatId === runId);
		}, { id: runId, target });
		// Nur Antworten auf eine Spracheingabe vorlesen — getippte Chats bleiben still.
		if (VOICE.consumeReply()) VOICE.speak(answer);
	} catch (err) {
		// Ein fehlgeschlagener Sprach-Zug darf nicht die nächste Text-Antwort vorlesen.
		VOICE.consumeReply();
		if (err?.name === "AbortError") {
			// ⏹ über den Senden-Knopf: Teilantwort behalten, kein Fehler-Ton.
			target.push({ mid: U.uid(), role: "assistant", content: (err?.draft ? err.draft + "\n\n" : "") + "*(Abgebrochen.)*", reasoning: err?.reasoning || null, reasoningExpanded: false });
		} else {
			// Scheitert eine Anfrage MIT Bild, liegt es meist am nicht vision-fähigen Modell.
			const hint = img ? "\n\nHinweis: Die Nachricht enthielt ein Bild. Das gewählte Modell scheint keine Bilder zu unterstützen. Wähle ein Vision-Modell oder sende die Frage ohne Bild erneut." : "";
			target.push({ mid: U.uid(), role: "assistant", content: (err?.draft ? err.draft + "\n\n" : "") + "**Fehler:** " + (err?.message || err) + hint, reasoning: err?.reasoning || null, reasoningExpanded: false });
		}
	} finally {
		// Immer freigeben: Wirft schon die Fehlerbehandlung, blieb der Chat sonst auf
		// „denkt nach“ stehen und ⏹ hatte keinen Lauf mehr zum Abbrechen.
		setBusy(isSide, false);
		saveChat(isSide, target, runId);
		followStored();
		repaint();
	}
}

// ---------- Nachrichten-Aktionen (Event-Delegation aus app.js) ----------
export function handleReasoningToggle(t) {
	// Nur die eigene Fläche neu malen (rAF-gebündelt): Der alte Doppel-Repaint
	// (Side + Full) blockierte Klicks bis ~280ms, obwohl nur eine Fläche sichtbar ist.
	if (t.id === "btnThinkLive") {
		S.thinkingLiveExpanded = !S.thinkingLiveExpanded;
		// Knopf steckt in beiden Flächen: Nur die eigene neu malen. Ohne bestimmbare
		// Fläche lieber voll neu malen als einen toten Toggle zu zeigen.
		if (t.closest) schedulePaint(!!t.closest("#panel"));
		else repaint();
		return;
	}
	const mid = t.dataset.flowtoggle, hit = find(mid);
	if (!hit) return;
	const open = (S.openFlows ||= new Set());
	if (!open.delete(mid)) open.add(mid);
	schedulePaint(hit.isSide);
}

export function handleDiffCardToggle(t) {
	// Änderungen werden wie in Notion in einer eigenen Seiten-Vorschau geprüft.
	const hit = find(t.dataset.difftoggle);
	if (hit) RENDER.openChangePreview(hit.msg);
}

const undoing = new Set(); // mid der Änderungen, die gerade zurückgenommen werden
export async function handleUndo(t) {
	const hit = find(t.dataset.undo);
	if (!hit || hit.msg.undone || undoing.has(hit.msg.mid)) return;
	const m = hit.msg, id = currentId(hit.isSide);
	undoing.add(m.mid);
	try {
		if (m.undo) await AI.undo(m.undo);
		else if (m.created) await STATE.dispatch("pageDelete", { id: m.pageId });
		else await STATE.dispatch("pageUpdate", { id: m.pageId, patch: { title: m.before?.title, content: m.before?.content } });
	} catch (e) {
		// FIX: schlug das Zurücksetzen fehl, galt die Änderung trotzdem als rückgängig.
		U.toast("Rückgängig machen fehlgeschlagen: " + (e?.message || e), "error");
		return;
	} finally {
		undoing.delete(m.mid);
	}
	m.undone = true;
	// In denselben Chat speichern, auch wenn inzwischen ein anderer offen ist.
	saveMessage(hit.isSide, hit.list, id, m);
	repaint();
}

export function handleFileDownload(t) {
	const hit = find(t.dataset.filedownload);
	if (hit?.msg.textFile) U.downloadText(hit.msg.textFile.name, hit.msg.textFile.content);
}

export function handleEditUserMessage(t) {
	if (S.aiBusy) { U.toast("Die KI antwortet gerade — bitte kurz warten.", "error"); return; }
	const hit = find(t.dataset.editmsg);
	if (!hit) return;
	const { isSide, list, idx, msg } = hit;
	if (list.slice(idx + 1).some((x) => x.role === "edit" && !x.undone)) {
		U.toast("Diese Nachricht lässt sich erst bearbeiten, wenn die späteren Seitenänderungen rückgängig gemacht wurden — nutze „Rückgängig machen“ bei den Änderungs-Karten weiter unten.", "error");
		return;
	}
	const kept = list.slice(0, idx);
	editing.add(kept);
	if (isSide) S.sideChat = kept; else S.chat = kept;
	RENDER.render();
	restoreAttachment(msg, isSide ? "side" : "full");
	// Ziel-Composer nach dem CHAT wählen, nicht nach der Ansicht.
	const inp = U.el(isSide ? "chatInput" : "mainChatInput");
	if (inp) {
		inp.value = msg.content || "";
		// FIX (Screenshot): Die Höhe des Eingabefelds wird nur beim Tippen nachgezogen. Beim
		// Bearbeiten wurde der Text nur eingesetzt — das Feld blieb einzeilig, die erste Zeile
		// war oben abgeschnitten und lag hinter dem Kontext-Chip. Das „input“-Ereignis lässt
		// app.js Höhe, Senden-Knopf und Zustand genauso nachziehen wie bei echter Eingabe
		// (Direktaufruf wäre ein Import-Ring zu app.js).
		inp.dispatchEvent(new Event("input", { bubbles: true }));
		inp.focus();
		// Cursor ans Ende statt an den Anfang — sonst tippt man vor seinen eigenen Text.
		inp.setSelectionRange(inp.value.length, inp.value.length);
	}
	updateSubmitButtons();
}

export function handleAnswerQuestion(t) {
	const hit = find(t.dataset.answerq);
	if (!hit || hit.msg.answered) return;
	const idx = Number(t.dataset.answeridx);
	const options = Array.isArray(hit.msg.options) ? hit.msg.options : [];
	if (!Number.isInteger(idx) || idx < 0 || idx >= options.length) return;
	// Sofort fixieren — verhindert Doppelklicks und leere Wartezustände.
	hit.msg.answered = true;
	hit.msg.answer = options[idx];
	paint(hit.isSide);
	if (!AI.resolveChoice(hit.msg.mid, options[idx])) {
		saveMessage(hit.isSide, hit.list, currentId(hit.isSide), hit.msg);
		U.toast("Antwort notiert — der vorherige KI-Lauf ist nicht mehr aktiv.", "error");
	}
}

export function handleRefineToggle(t) {
	S.refineOpenMid = S.refineOpenMid === t.dataset.refinetoggle ? null : t.dataset.refinetoggle;
	repaint();
}

export async function handleRefineSelect(t) {
	// Menü SOFORT schließen, bevor auf die KI gewartet wird.
	S.refineOpenMid = null;
	repaint();
	await refineMessage(t.dataset.refine, t.dataset.mode);
}

// ---------- Modell-Menü ----------
let modelMenuLoadRun = 0;
export async function handleModelMenuToggle(t) {
	const anchor = t.id === "btnModelChipFull" ? "full" : "panel";
	const wasOpen = S.modelMenuOpen && S.modelMenuAnchor === anchor;
	POPOVERS.closeAll("model");
	S.modelMenuAnchor = anchor;
	S.modelMenuOpen = !wasOpen;
	S.modelMenuSection = "root";
	RENDER.renderModelMenu();
	if (!S.modelMenuOpen) return;
	// Bekannte Modelle bleiben sichtbar; parallele Abfragen werden zentral gebündelt.
	const run = ++modelMenuLoadRun;
	S.modelMenuLoading = true;
	RENDER.renderModelMenu();
	try {
		S.availableModels = await AI.listModels();
	} catch (e) {
		if (!S.availableModels.length) U.toast("Modelle konnten nicht geladen werden: " + (e?.message || e), "error");
	}
	if (run !== modelMenuLoadRun) return;
	S.modelMenuLoading = false;
	RENDER.renderModelMenu();
	// Thinking-Stufen werden geprüft, nicht aus Modellnamen geraten.
	AI.detectThinkingCapabilities().then(RENDER.renderModelMenu, RENDER.renderModelMenu);
}

// ---------- Chats löschen (einzeln und mehrere auf einmal) ----------
// Die Auswahl lebt nur zur Laufzeit in S.chatSelection und wird nie gespeichert.
const selection = () => (S.chatSelection instanceof Set ? S.chatSelection : (S.chatSelection = new Set()));

// Alle Spuren eines gelöschten Chats aus der Oberfläche nehmen.
function forgetChat(id) {
	STATE.tabNav("close", "chat:" + id);
	if (S.currentChatId === id) { S.chat = []; S.currentChatId = null; }
	// War es der Seitenpanel-Chat, hätte der nächste saveSideChat() ihn wiederbelebt.
	if (S.sideChatId === id) { S.sideChat = []; S.sideChatId = null; }
	selection().delete(id);
}

// Einen Chat löschen, in dem gerade geantwortet wird, würde den laufenden Lauf ins Leere schreiben.
const chatIsBusy = (ids) => S.aiBusy && ids.includes(S.aiActiveChatId);

export function handleChatSelectToggle(t) {
	const id = t.dataset.chatsel;
	if (!id) return;
	const sel = selection();
	if (sel.has(id)) sel.delete(id); else sel.add(id);
	RENDER.renderSidebar();
}

export function handleChatSelectAll() {
	const sel = selection();
	for (const s of CHATS.load()) sel.add(s.id);
	RENDER.renderSidebar();
}

export function handleChatSelectNone() {
	selection().clear();
	RENDER.renderSidebar();
}

export async function handleDeleteChat(t) {
	const id = t.dataset.chatdel;
	if (!id) return;
	if (chatIsBusy([id])) { U.toast("Die KI antwortet in diesem Chat noch — bitte kurz warten.", "error"); return; }
	const title = CHATS.get(id)?.title || "Chat";
	const ok = await U.confirm('„' + title + '“ wirklich löschen? Das kann nicht rückgängig gemacht werden.', {
		title: "Chat löschen", ok: "Löschen", danger: true,
	});
	if (!ok) return;
	CHATS.remove(id);
	forgetChat(id);
	RENDER.render();
}

export async function handleDeleteSelectedChats() {
	const ids = [...selection()];
	if (!ids.length) return;
	if (chatIsBusy(ids)) { U.toast("Die KI antwortet in einem der Chats noch — bitte kurz warten.", "error"); return; }
	const ok = await U.confirm(ids.length === 1
		? "Den ausgewählten Chat wirklich löschen? Das kann nicht rückgängig gemacht werden."
		: ids.length + " Chats wirklich löschen? Das kann nicht rückgängig gemacht werden.", {
		title: "Chats löschen", ok: "Löschen", danger: true,
	});
	if (!ok) return;
	CHATS.removeMany(ids);
	ids.forEach(forgetChat);
	selection().clear();
	U.toast(ids.length + (ids.length === 1 ? " Chat gelöscht." : " Chats gelöscht."), "success");
	RENDER.render();
}

export async function handleDeleteAllChats() {
	saveCurrentChat();
	const ids = CHATS.load().map((chat) => chat.id);
	if (!ids.length) return 0;
	if (chatIsBusy(ids)) {
		U.toast("Die KI antwortet noch in einem Chat — bitte kurz warten.", "error");
		return 0;
	}
	const ok = await U.confirm(ids.length + (ids.length === 1 ? " Chat" : " Chats") + " wirklich löschen? Die Löschung wird auch mit deinen anderen Geräten synchronisiert und kann nicht rückgängig gemacht werden.", {
		title: "Alle Chats löschen", ok: "Alle löschen", danger: true,
	});
	if (!ok) return 0;
	CHATS.removeMany(ids);
	ids.forEach(forgetChat);
	selection().clear();
	U.toast(ids.length + (ids.length === 1 ? " Chat gelöscht." : " Chats gelöscht."), "success");
	RENDER.render();
	return ids.length;
}

// ---------- Anhänge ----------
const SLOTS = { image: "pendingImage", file: "pendingTextFile", pdf: "pendingPdf" };
const ALL_SLOTS = Object.values(SLOTS);

function paintChips() { RENDER.renderPendingChip("side"); RENDER.renderPendingChip("full"); }

// Ohne bekannte Art wird alles geleert (alter Sammel-Knopf bleibt damit gültig).
export function handleRemoveAttachment(kind) {
	const slots = SLOTS[kind] ? [SLOTS[kind]] : ALL_SLOTS;
	for (const slot of slots) S[slot] = null;
	if (!ALL_SLOTS.some((slot) => S[slot])) S.pendingAttachmentTarget = null;
	paintChips();
}
export const handleRemoveImage = () => handleRemoveAttachment("image");
export const handleRemoveTextFile = () => handleRemoveAttachment("file");
export const handleRemovePdf = () => handleRemoveAttachment("pdf");

// Es hängt immer genau EIN Anhang an der nächsten Nachricht — der Chip zeigt auch nur einen.
function setAttachment(slot, value, target) {
	for (const s of ALL_SLOTS) S[s] = null;
	S[slot] = value;
	S.pendingAttachmentTarget = target;
	paintChips();
}

// Bearbeiten nimmt die Nachricht samt Anhang zurück; ohne ihn ginge die neue Fassung ohne Bild bzw. Datei raus.
function restoreAttachment(msg, target) {
	handleRemoveAttachment(); // ein Anhang aus einer zuvor bearbeiteten Nachricht gehört nicht hierher
	const file = (f) => ({ ...f, size: f.size ?? f.content.length });
	if (msg.image) setAttachment("pendingImage", msg.image, target);
	else if (msg.textFile?.content) setAttachment("pendingTextFile", file(msg.textFile), target);
	else if (msg.pdfFile?.content) setAttachment("pendingPdf", file(msg.pdfFile), target);
}

const targetOf = (id) => (id === "mainChatInput" || id === "btnAttachFull" ? "full" : "side");

const readDataUrl = (file) => new Promise((res, rej) => {
	const r = new FileReader();
	r.onload = () => res(r.result);
	r.onerror = () => rej(r.error || new Error("Datei konnte nicht gelesen werden."));
	r.readAsDataURL(file);
});

// Große Fotos wie in den nativen Apps auf 1600 px verkleinern: Das Bild liegt im Chat, geht durch den Sync
// und an die KI; ein Kamerafoto in voller Größe lehnen viele Modelle ab.
async function readChatImage(file) {
	if (file.size <= 400 * 1024) return readDataUrl(file);
	const { fileToImageData } = await import("./heft-import.js");
	return (await fileToImageData(file, 1600, "image/jpeg", 0.85)).src;
}

// FIX: Menü unsichtbar vermessen und je nach Platz über/unter dem Knopf platzieren.
export function handleAttachMenuToggle(t) {
	const m = U.el("attachMenu");
	if (!m) return;
	S.attachTarget = targetOf(t.id);
	POPOVERS.toggleElement(m, t, { prefer: "above", gap: 4 });
}

// So viel PDF-Text geht mit einer Nachricht mit (wie `MAX_CHARS` in den Apps).
const MAX_PDF_CHARS = 120_000;

export async function handleFilePdfChange(e) {
	const file = e.target.files?.[0];
	e.target.value = "";
	if (!file) return;
	try {
		// PDFs sind reine Chat-Anhänge: Text wird lokal extrahiert und erst mit der
		// nächsten Nachricht übergeben. Es entsteht keine Seite und kein Verlaufseintrag.
		const out = await PDFS.extractText(await U.readAsBuffer(file));
		// Gescannte Seiten haben keinen Text: Die KI bekäme ein leeres PDF und riete den Inhalt.
		if (!out.text.replace(/\[Seite \d+\]/g, "").trim()) throw new Error("Es enthält keinen Text (nur Bilder).");
		setAttachment("pendingPdf", { name: file.name, content: out.text.slice(0, MAX_PDF_CHARS), size: file.size, pages: out.numPages }, S.attachTarget || "side");
	} catch (err) {
		U.toast("PDF konnte nicht gelesen werden: " + (err?.message || err), "error");
	}
}

export async function handleFileImgChange(e) {
	const file = e.target.files?.[0];
	e.target.value = "";
	if (!file) return;
	try {
		setAttachment("pendingImage", await readChatImage(file), S.attachTarget || "side");
	} catch (err) {
		U.toast("Bild konnte nicht gelesen werden: " + (err?.message || err), "error");
	}
}

export function handlePaste(e) {
	if (e.target.id !== "chatInput" && e.target.id !== "mainChatInput") return;
	const target = targetOf(e.target.id);
	const items = e.clipboardData ? [...e.clipboardData.items] : [];
	// 🖼️ Bilder aus der Zwischenablage (Screenshot, kopiertes Foto) landen als Anhang.
	const imgItem = !U.isRichTextPaste(e.clipboardData) && items.find((it) => it.kind === "file" && it.type.startsWith("image/"));
	if (imgItem) {
		const file = imgItem.getAsFile();
		if (!file) return;
		e.preventDefault();
		readChatImage(file)
			.then((data) => setAttachment("pendingImage", data, target))
			.catch((err) => U.toast("Bild konnte nicht gelesen werden: " + (err?.message || err), "error"));
		return;
	}
	// Sehr lange Einfügungen werden zum Datei-Anhang statt den Composer zu fluten.
	const text = e.clipboardData ? e.clipboardData.getData("text/plain") || "" : "";
	if (text.length > 600 || text.split("\n").length > 15) {
		e.preventDefault();
		setAttachment("pendingTextFile", { name: "geklebter-text.txt", content: text, size: text.length }, target);
	}
}

export const CHAT_FULLSCREEN = {
	saveCurrentChat,
	saveSideChat,
	refineMessage,
	sendChatMessage,
	updateSubmitButtons,
	handleReasoningToggle,
	handleDiffCardToggle,
	handleUndo,
	handleFileDownload,
	handleModelMenuToggle,
	handleDeleteChat,
	handleDeleteSelectedChats,
	handleDeleteAllChats,
	handleChatSelectToggle,
	handleChatSelectAll,
	handleChatSelectNone,
	handleEditUserMessage,
	handleAnswerQuestion,
	handleRefineToggle,
	handleRefineSelect,
	handleAttachMenuToggle,
	handleRemoveAttachment,
	leaveChat,
	cancelEdit,
	handleRemoveImage,
	handleRemoveTextFile,
	handleRemovePdf,
	handleFilePdfChange,
	handleFileImgChange,
	handlePaste,
};
