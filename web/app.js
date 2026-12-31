"use strict";
import { COLLAPSE } from "./collapse.js";
import { CHATS } from "./chats.js";
import { EDITOR } from "./editor.js";
import { RAG } from "./rag.js";
import { RENDER } from "./render.js";
import { HOME_ARTICLE } from "./home-article.js";
import { RENDER_ANKI } from "./render-anki.js";
import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { SETTINGS } from "./settings.js";
import { BACKUP } from "./backup-status.js";
import { LIBRARY } from "./library.js";
import { TABS } from "./tabs.js";
import { SPLIT } from "./split-view.js";
import { SEARCH } from "./search.js";
import { SHORTCUTS } from "./shortcuts.js";
import { CHAT_FULLSCREEN } from "./chat-fullscreen.js";
import { VOICE } from "./voice.js";
import { POPOVERS } from "./popovers.js";
import { AI } from "./ai.js";
import { icon } from "./icons.js";
import { wireSidebarEvents } from "./app-sidebar-events.js";
import { closestOf, closeTopMenu } from "./app-ui.js";
import { handleChatClick } from "./app-click-chat.js";
import { handleDeckMenuClick, handleAnkiClick } from "./app-click-anki.js";
import { handlePageClick } from "./app-click-pages.js";
import { handleButtonClick } from "./app-click-buttons.js";
import {
	closeOverlay,
	backupFromHome,
	mountFullChatVoiceButton,
	openPromptDialog,
	newPageFlow,
	setAnkiZen,
	openAnki,
	rateAndReviewCard,
	showStudyAnswer,
	startNewChat,
	createPageInNewTab,
	syncComposer,
} from "./app-dialogs.js";

export { closeOverlay };

const $ = (id) => U.el(id);
const dict = (obj) => Object.assign(Object.create(null), obj);
const updateModelBar = (...a) => RENDER.renderModelBar(...a);

function firstKey(obj) {
	for (const k in obj) return k;
	return null;
}

function indexActions(def) {
	const map = Object.create(null);
	let order = 0;
	for (const [k, run] of Object.entries(def)) map[k] = { order: order++, run };
	return map;
}

// Darstellungs-Buttons → SETTINGS.handleAppearanceSelect(gruppe, wert)
const APPEARANCE_BTN = dict({
	btnDensityComfortable: ["density", "comfortable"], btnDensityCompact: ["density", "compact"],
	btnFontS: ["fontsize", "s"], btnFontM: ["fontsize", "m"], btnFontL: ["fontsize", "l"],
	btnTeleOn: ["telemetry", "on"], btnTeleOff: ["telemetry", "off"],
});

// Tabs: eine Auswahl für Position und Stil
const TABS_BTN = dict({ btnTabsKopf: "kopf", btnTabsReiter: "reiter", btnTabsSidebar: "sidebar" });

// Schnellaktionen des Home-Dashboards (data-homeaction)
const HOME_ACTIONS = dict({
	search: () => SEARCH.openPalette(),
	newpage: () => newPageFlow(S.currentWorkspaceId || firstKey(S.workspaces) || "default", null),
	newchat: () => startNewChat(),
	chats: () => { S.sidebarMode = "chats"; RENDER.render(); },
	library: () => TABS.openView("library"),
	cards: () => openAnki("study", null),
	backup: () => SETTINGS.handleBackupNow(),
	"backup-now": (t) => backupFromHome(t),
	"backup-setup": () => SETTINGS.openSettings("sync"),
	"backup-later": () => BACKUP.snooze(),
	conflicts: () => RENDER.openConflictResolver(0),
	"article-read": () => HOME_ARTICLE.markRead(),
	"article-history": () => HOME_ARTICLE.openHistory(),
	"article-retry": () => HOME_ARTICLE.retry(),
});

const copyState = new WeakMap();

function copyToClipboard(text, okMsg, onOk) {
	navigator.clipboard.writeText(text).then(
		() => { onOk?.(); U.toast(okMsg, "success"); },
		() => U.toast("Zwischenablage blockiert.", "error")
	);
}

// Codeblock kopieren (Knopf wird in U.highlightCode eingefügt)
function copyCodeBlock(copyBtn) {
	const code = copyBtn.closest("pre")?.querySelector("code");
	if (!code) return;
	const text = code.innerText.replace(/\s*$/, "\n");
	copyToClipboard(text, "Code kopiert.", () => {
		let state = copyState.get(copyBtn);
		if (state) clearTimeout(state.timer);
		else {
			// Read vor Write, schützt zugleich gegen Doppelklick-Verlust des Original-HTML
			state = { prevHtml: copyBtn.innerHTML, timer: 0 };
			copyState.set(copyBtn, state);
		}
		copyBtn.classList.add("copied");
		copyBtn.innerHTML = icon("check", "i-strong");
		state.timer = setTimeout(() => {
			copyBtn.classList.remove("copied");
			copyBtn.innerHTML = state.prevHtml;
			copyState.delete(copyBtn);
		}, 1600);
	});
}

// data-*-Attribute, die auch bei leerem String ("") auslösen (hasAttribute / != null)
const ALLOW_EMPTY_DATA = new Set(["overlayClose", "conflictopen", "iconset", "coverset", "tabnew"]);

// Klick-Aktionen VOR den Bereichs-Handlern (Chat / Anki / Seiten), in exakter Vorrangreihenfolge
const PRE_DATA_ACTIONS = indexActions({
	overlayClose: () => closeOverlay(),
	accent: (t) => SETTINGS.handleAppearanceSelect("accent", t.dataset.accent),
	darkstyle: (t) => SETTINGS.handleAppearanceSelect("darkstyle", t.dataset.darkstyle),
	removeattachment: () => CHAT_FULLSCREEN.handleRemoveAttachment(),
	removecontext: () => { S.sideContextOff = S.currentPageId; RENDER.renderChat(); },
	chatrename: (t) => {
		const s = CHATS.get(t.dataset.chatrename);
		if (!s) return;
		openPromptDialog("Chat umbenennen", (name) => {
			CHATS.rename(s.id, name);
			RENDER.render();
		}, s.title || "");
	},
	codecopy: (t) => copyCodeBlock(t),
	copymsg: (t) => {
		const mid = t.dataset.copymsg;
		const m = S.chat.find((x) => x.mid === mid) || S.sideChat.find((x) => x.mid === mid);
		if (m) copyToClipboard(m.content || "", "Antwort kopiert.");
	},
	libsmart: (t) => {
		const v = t.dataset.libsmart;
		S.libSmart = v === "all" || S.libSmart === v ? null : v;
		RENDER.renderMain();
	},
	conflictopen: (t) => RENDER.openConflictResolver(t.dataset.conflictopen),
	conflictnav: (t) => RENDER.openConflictResolver((S.conflictResolveIndex || 0) + Number(t.dataset.conflictnav)),
	conflictresolve: (t) => RENDER.resolveConflict(t.dataset.conflictresolve),
	conflictpage: (t) => { closeOverlay(); TABS.openPage(t.dataset.conflictpage); },
	homeaction: (t) => HOME_ACTIONS[t.dataset.homeaction]?.(t),
	collapse: async (t) => {
		const key = t.dataset.collapse;
		await COLLAPSE.toggle(key);
		if (S.view === "library") RENDER.render();
		else if (S.view === "anki" && key.startsWith("deck:")) RENDER.render();
		else RENDER.renderSidebar();
	},
	iconpick: () => { closeTopMenu(); RENDER.openIconPicker(); },
	coverpick: () => { closeTopMenu(); RENDER.openCoverPicker(); },
	coverremove: async () => {
		if (S.currentPageId) await STATE.dispatch("pageUpdate", { id: S.currentPageId, patch: { cover: null, coverImg: null } });
	},
	iconset: async (t) => {
		if (S.currentPageId) await STATE.dispatch("pageUpdate", { id: S.currentPageId, patch: { icon: t.dataset.iconset || null } });
		closeOverlay();
	},
	coverset: async (t) => {
		if (S.currentPageId) await STATE.dispatch("pageUpdate", { id: S.currentPageId, patch: { cover: t.dataset.coverset || null, coverImg: null } });
		closeOverlay();
	},
	crumbws: () => {
		const pg = S.currentPageId ? S.pages[S.currentPageId] : null;
		if (pg) S.currentWorkspaceId = pg.workspaceId || "default";
		TABS.openHomeOverview();
	},
	tabopen: (t) => TABS.openPage(t.dataset.tabopen, { switchTab: true }),
	tabclose: (t) => TABS.closeTab(t.dataset.tabclose),
	tabnew: () => SEARCH.openNewTabMenu(),
});

const VOICE_ORDER = PRE_DATA_ACTIONS.chatrename.order;
const CODECOPY_ORDER = PRE_DATA_ACTIONS.codecopy.order;

const runEditUndoRedo = async (t) => {
	S.topMenu = null;
	RENDER.renderMain();
	await EDITOR.undoRedo(!!t.dataset.editredo);
};

// Klick-Aktionen NACH den Bereichs-Handlern
const POST_DATA_ACTIONS = indexActions({
	newchat: () => startNewChat(),
	sidechat: (t) => {
		CHAT_FULLSCREEN.saveSideChat();
		CHAT_FULLSCREEN.leaveChat(true);
		const s = CHATS.get(t.dataset.sidechat);
		S.chatHistOpen = false;
		S.sideChat = CHATS.messages(s?.id);
		S.sideChatId = s ? s.id : null;
		RENDER.render();
	},
	chat: (t) => { CHAT_FULLSCREEN.saveCurrentChat(); TABS.openPage("chat:" + t.dataset.chat); },
	editundo: runEditUndoRedo,
	editredo: runEditUndoRedo,
	page: (t, e) => {
		if (e.altKey) { SPLIT.open(t.dataset.page); return; }
		TABS.openPage(t.dataset.page, { newTab: !!(e.ctrlKey || e.metaKey) });
	},
});

function findDataAction(table, ds) {
	let best = null;
	for (const key in ds) {
		const entry = table[key];
		if (!entry || (!ds[key] && !ALLOW_EMPTY_DATA.has(key))) continue;
		if (!best || entry.order < best.order) best = entry;
	}
	return best;
}

async function runClickAction(t, e) {
	const ds = t.dataset;
	const id = t.id;
	const pre = findDataAction(PRE_DATA_ACTIONS, ds);

	if (pre && pre.order < VOICE_ORDER) {
		if ((await pre.run(t, e)) !== false) return;
	}
	if (id === "btnVoice") { VOICE.toggle("side"); return; }
	if (id === "btnVoiceFull") { VOICE.toggle("full"); return; }

	if (pre && pre.order <= CODECOPY_ORDER) {
		if ((await pre.run(t, e)) !== false) return;
	}
	const copyBtn = !ds.codecopy && t.closest("[data-codecopy]");
	if (copyBtn) { copyCodeBlock(copyBtn); return; }

	if (pre && pre.order > CODECOPY_ORDER) {
		if ((await pre.run(t, e)) !== false) return;
	}
	if (id === "btnTabNew") { SEARCH.openNewTabMenu(); return; }

	// Bereichs-Handler (liefern falsy, wenn der Klick nicht ihrer ist)
	if (await handleChatClick(t)) return;
	if (await handleAnkiClick(t, e)) return;
	if (ds.zipws) {
		try { await LIBRARY.exportWorkspaceZip(ds.zipws); }
		catch (error) { U.toast("Workspace-Export fehlgeschlagen: " + (error?.message || error), "error"); }
		return;
	}
	if (await handlePageClick(t, e)) return;

	const post = findDataAction(POST_DATA_ACTIONS, ds);
	if (post && (await post.run(t, e)) !== false) return;

	const appearance = APPEARANCE_BTN[id];
	if (appearance) { SETTINGS.handleAppearanceSelect(appearance[0], appearance[1]); return; }
	const tabs = TABS_BTN[id];
	if (tabs) { SETTINGS.handleTabsSelect(tabs); return; }

	handleButtonClick(t);
}

// Einstellungs- und Dateifelder (change) nach Element-ID
const appearanceToggle = (key, on, off) => (e) => SETTINGS.handleAppearanceSelect(key, e.target.checked ? on : off);
async function savePageTitle(field) {
	const pg = S.pages[field.dataset.pageid];
	const title = field.value.replace(/\s*[\r\n]+\s*/g, " ").trim();
	if (!pg || !title || title === pg.title) return;
	await STATE.dispatch("pageUpdate", { id: pg.id, patch: { title } });
	RAG.queuePage(pg.id);
}
const withFile = (fn) => (e) => e.target.files[0] && fn(e);
const CHANGE_BY_ID = dict({
	inpThemeFollowSystem: (e) => SETTINGS.handleSystemThemeToggle(!!e.target.checked),
	inpSyncSecrets: (e) => SETTINGS.handleSyncSecretsToggle(!!e.target.checked),
	inpDriveAutomation: (e) => SETTINGS.handleDriveAutomation(e.target.value),
	inpDriveMode: (e) => SETTINGS.handleDriveMode(e.target.value),
	inpReduceMotion: appearanceToggle("motion", "reduced", "full"),
	inpBreakReminder: appearanceToggle("breakReminder", "1", "0"),
	inpTelemetry: appearanceToggle("telemetry", "on", "off"),
	inpAlwaysTools: (e) => STATE.dispatch("settingsSet", { alwaysSendTools: !!e.target.checked }),
	inpEmbed: async (e) => {
		const [embedProviderId = "", ...modelParts] = e.target.value.split("::");
		await STATE.dispatch("settingsSet", { embedProviderId, embedModel: modelParts.join("::") });
		RAG.reindexStale();
	},
	pageTitle: async (e) => {
		await savePageTitle(e.target);
		// Ein geleerter Titel gilt nicht: wieder den gespeicherten zeigen statt eines leeren Felds.
		const pg = S.pages[e.target.dataset.pageid];
		if (pg && !e.target.value.trim() && e.target !== document.activeElement) {
			e.target.value = pg.title;
			e.target.dispatchEvent(new Event("input"));
		}
	},
	modelSelect: async (e) => {
		await STATE.dispatch("settingsSet", { aiModel: e.target.value });
		AI.detectThinkingCapabilities().then(updateModelBar, updateModelBar);
		SETTINGS.checkAI();
	},
	fileAttachment: withFile(async (e) => {
		const type = e.target.files[0].type;
		if (type === "application/pdf") await CHAT_FULLSCREEN.handleFilePdfChange(e);
		else if (type.startsWith("image/")) CHAT_FULLSCREEN.handleFileImgChange(e);
	}),
	filePdf: withFile((e) => CHAT_FULLSCREEN.handleFilePdfChange(e)),
	fileImg: withFile((e) => CHAT_FULLSCREEN.handleFileImgChange(e)),
	fileImport: withFile((e) => SETTINGS.handleImportChange(e)),
});

const CHAT_FORMS = dict({ chatForm: ["chatInput", "side"], mainChatForm: ["mainChatInput", "full"] });
const CHAT_FORM_BY_INPUT = dict({ chatInput: "chatForm", mainChatInput: "mainChatForm" });
const RESET_DELAYS = [50, 180, 360];

// Alle interaktiven Delegations-Ziele (einmalig beim Modul-Load gebaut)
const CLICKABLE = [
	"[data-page],[data-set],[data-chat],[data-sidechat],[data-newchat],[data-newpage]",
	"[data-collapse],[data-crumbws],[data-tabopen],[data-tabclose],[data-tabnew],[data-undo],[data-difftoggle]",
	"[data-flowtoggle],[data-iconset],[data-coverset],[data-coverpick],[data-coverremove]",
	"[data-iconpick],[data-filedownload],[data-modelset],[data-chatdel],[data-chatsel],[data-chatselall],[data-chatselnone],[data-chatdelsel],[data-editmsg]",
	"[data-answerq],[data-refinetoggle],[data-refine],[data-inserttoggle],[data-insertmark]",
	"[data-ankitab],[data-ankistudy],[data-ankigrade],[data-ankishowback],[data-ankiwaitrefresh],[data-ankideckopen],[data-ankipick],[data-ankilines],[data-ankistats],[data-ankifilter],[data-ankisort],[data-ankimore],[data-ankizen]",
	"[data-ankisuspend],[data-ankiunarchive],[data-ankidel],[data-ankiedit],[data-ankinewcard],[data-cardeditorsave]",
	"[data-zipws]",
	"[data-deckopen],[data-decknew],[data-decksub],[data-deckrename],[data-deckdel],[data-deckarchive],[data-deckunarchive],[data-deckmenu],[data-deckstudyrepeat],[data-deckstudyall]",
	"[data-pagemenu],[data-pageopennew],[data-pagerename],[data-pageduplicate],[data-pagearchive],[data-pageunarchive],[data-pagetrash],[data-pagerestore],[data-pagepurge],[data-cardrestore],[data-cardpurge],[data-deckrestore],[data-deckpurge]",
	"[data-pagetemplate],[data-pagedb],[data-tplblank],[data-tplheft],[data-tpluse],[data-histversion],[data-renamename],[data-deckrenamename]",
	"[data-conflictopen],[data-conflictnav],[data-conflictresolve],[data-conflictpage],button",
].join(",");

function wireEvents() {
	let mainEl = $("main");
	const getMain = () => (mainEl?.isConnected ? mainEl : (mainEl = $("main")));

	// Live-Collection statt querySelectorAll bei jedem Klick
	const ankiNewMenus = document.getElementsByClassName("anki-new");

	// Konsolidierter Klick-Listener (ersetzt 4 separate document-Click-Handler)
	document.addEventListener("click", async (e) => {
		// 1. „＋ Neue Zeile“ in Datenbank-Ansicht (fire-and-forget vor await, damit preventDefault unten synchron bleibt)
		const dbBtn = closestOf(e, "[data-dbnewrow]");
		if (dbBtn) {
			const dbPg = S.pages[dbBtn.dataset.dbnewrow];
			if (dbPg) {
				STATE.dispatch("pageCreate", {
					id: U.uid(),
					title: "Neue Zeile",
					parentId: dbPg.id,
					workspaceId: dbPg.workspaceId || "default",
					props: {},
				});
			}
		}

		// 2. Lokale Seiten-Links & tote #-Anker synchron abfangen (verhindert Scroll-Sprung nach oben)
		const a = closestOf(e, "a");
		if (a) {
			const href = a.getAttribute("href") || "";
			// [[Titel]] in Chat, Karten und Verlauf (U.md): Seite erst beim Klick nachschlagen.
			const rawId = a.dataset.wiki ? STATE.pagesByTitle().get(a.dataset.wiki)?.id || "" : href.replace(/^(#|\/)/, "");
			const id = S.pages[rawId] ? rawId : rawId.replace(/-/g, "");
			if (S.pages[id]) {
				e.preventDefault();
				TABS.openPage(id);
			} else if (href.startsWith("#")) {
				e.preventDefault();
			}
		}

		// 3. Offene <details class="anki-new"> bei Außenklick oder gewählter Menü-Aktion schließen
		if (ankiNewMenus.length && e.target instanceof Element) {
			let inMenu;
			for (let i = 0; i < ankiNewMenus.length; i++) {
				const d = ankiNewMenus[i];
				if (!d.hasAttribute("open")) continue;
				if (!d.contains(e.target) || (inMenu ??= !!e.target.closest(".anki-new-menu"))) {
					d.removeAttribute("open");
				}
			}
		}

		// 4. Stapel-⋯ ZUERST, sonst zerstört closeOutside das Menü im selben Klick
		if (await handleDeckMenuClick(e)) return;

		// 5. Topbar-Menüs (Teilen/⋯) VOR closeOutside
		const topMenuBtn = closestOf(e, "[data-sharemenu],[data-morepagemenu]");
		if (topMenuBtn) {
			e.preventDefault();
			e.stopPropagation();
			const which = topMenuBtn.hasAttribute("data-sharemenu") ? "share" : "more";
			const open = S.topMenu !== which;
			const changed = POPOVERS.closeAll("top");
			POPOVERS.blurActive();
			S.topMenu = open ? which : null;
			if (changed.sidebar) RENDER.renderSidebar();
			RENDER.renderMain();
			return;
		}

		const t = closestOf(e, CLICKABLE);
		const closedPopovers = POPOVERS.closeOutside(e.target);
		if (closedPopovers.model) RENDER.renderModelMenu();
		if (closedPopovers.sidebar) RENDER.renderSidebar();
		if (closedPopovers.main) RENDER.renderMain();
		if (t) await runClickAction(t, e);
	});

	// Home: Doppelklick = Home-Übersicht
	document.addEventListener("dblclick", (e) => {
		if (!closestOf(e, "#btnHome")) return;
		e.preventDefault();
		TABS.openHomeOverview();
	});

	// Live-„Denkt nach…“-Box auf pointerdown (resistent gegen Rebuilds zwischen Down und Up)
	document.addEventListener("pointerdown", (e) => {
		if (e.button !== undefined && e.button !== 0) return;
		const t = closestOf(e, "#btnThinkLive");
		if (!t) return;
		e.preventDefault();
		CHAT_FULLSCREEN.handleReasoningToggle(t);
	});

	// Mittelklick: Seite in neuem Tab öffnen bzw. Tab schließen
	document.addEventListener("auxclick", (e) => {
		if (e.button !== 1) return;
		const row = closestOf(e, "[data-page]");
		if (row?.dataset.page) {
			e.preventDefault();
			TABS.openPage(row.dataset.page, { newTab: true });
			return;
		}
		const tab = closestOf(e, "[data-tabopen]");
		if (tab?.dataset.tabopen) {
			e.preventDefault();
			TABS.closeTab(tab.dataset.tabopen);
		}
	});

	// Eingaben (Delegation) — Lookup statt if-Kette
	const debouncedAnkiSearch = U.debounce((value, pos) => {
		S.ankiSearch = value;
		RENDER_ANKI.renderAnki(getMain());
		const inp = $("ankiSearch");
		if (inp) { inp.focus(); inp.selectionStart = inp.selectionEnd = pos; }
	}, 150);

	const saveTitleSoon = U.debounce(savePageTitle, 600);
	const INPUT_BY_ID = dict({
		pageTitle: (e) => saveTitleSoon(e.target),
		chatInput: (e) => syncComposer(e.target),
		mainChatInput: (e) => syncComposer(e.target),
		libFilter: (e) => LIBRARY.handleFilterInput(e),
		inpModelSearch: (e) => { S.modelQuery = e.target.value; SETTINGS.paintSettingsModels(); },
		settingsSearch: (e) => SETTINGS.updateSettingsSearch(e.target.value),
		ankiSearch: (e) => debouncedAnkiSearch(e.target.value, e.target.selectionStart),
	});

	document.addEventListener("input", (e) => {
		const target = e.target;
		INPUT_BY_ID[target.id]?.(e);
		if (target.hasAttribute?.("data-settings-explicit")) SETTINGS.refreshSettingsDirtyState();
	});

	// Titel wie den Text nach einer Tipp-Pause sichern: „change“ kommt erst beim Verlassen des Felds,
	// beim Neuladen, Schließen oder Weglegen der App ginge er sonst verloren.
	const flushTitle = () => { const f = $("pageTitle"); if (f && f === document.activeElement) savePageTitle(f); };
	document.addEventListener("visibilitychange", () => { if (document.hidden) flushTitle(); });
	window.addEventListener("pagehide", flushTitle);

	document.addEventListener("change", async (e) => {
		const cell = closestOf(e, ".db-cell");
		if (cell) {
			const row = S.pages[cell.dataset.dbrow];
			if (!row) return;
			const props = { ...(row.props || {}), [cell.dataset.dbcol]: cell.value };
			await STATE.dispatch("pageUpdate", { id: row.id, patch: { props } });
			return;
		}
		await CHANGE_BY_ID[e.target.id]?.(e);
	});

	wireSidebarEvents();

	// Chat-Formulare (Panel + Vollbild) per Delegation
	document.addEventListener("submit", async (e) => {
		const def = CHAT_FORMS[e.target.id];
		if (!def) return;
		e.preventDefault();
		const type = def[1];
		const id = type === "full" ? S.currentChatId : S.sideChatId;
		if (S.aiBusy && id && S.aiActiveChatId === id) { AI.abortActive(); return; }
		if (S.aiBusy) { U.toast("Eine KI-Antwort läuft bereits im Hintergrund.", "error"); return; }
		const inp = $(def[0]);
		const text = inp.value.trim();
		inp.value = "";
		syncComposer(inp);
		await CHAT_FULLSCREEN.sendChatMessage(text, type);
	});

	// Enter sendet, Shift+Enter = Zeilenumbruch, Esc bricht das Bearbeiten einer Nachricht ab
	document.addEventListener("keydown", (e) => {
		if (e.isComposing) return;
		if (e.key === "Escape" && CHAT_FORM_BY_INPUT[e.target.id]) CHAT_FULLSCREEN.cancelEdit(e.target.id === "chatInput");
		if (e.key !== "Enter") return;
		const id = e.target.id;
		if (id === "pageTitle") {
			e.preventDefault();
			const first = document.querySelector("#blockEditor .blk-text[contenteditable=\"true\"]");
			if (first) first.focus(); else e.target.blur();
			return;
		}
		if (e.shiftKey) return;
		const formId = CHAT_FORM_BY_INPUT[id];
		if (formId) {
			e.preventDefault();
			$(formId)?.requestSubmit();
		}
	});

	// Voice-Button im großen Chat nach DOM-Updates rAF-gebündelt nachrüsten (ohne Closure pro Frame)
	if (mainEl) {
		let mountQueued = false;
		const flushVoiceMount = () => {
			mountQueued = false;
			mountFullChatVoiceButton();
		};
		new MutationObserver(() => {
			if (mountQueued) return;
			mountQueued = true;
			requestAnimationFrame(flushVoiceMount);
		}).observe(mainEl, { childList: true, subtree: true });
	}
	mountFullChatVoiceButton();

	SHORTCUTS.wireShortcuts();
	document.addEventListener("paste", (e) => CHAT_FULLSCREEN.handlePaste(e));

	// Tastatur- & Chat-Viewport-Reset: Reads vor Writes bündeln, Timer deduplizieren
	const vv = window.visualViewport;
	const isEditing = () => {
		const a = document.activeElement;
		return !!a && (a.tagName === "INPUT" || a.tagName === "TEXTAREA" || a.isContentEditable);
	};
	const resetViewportScroll = () => {
		if (isEditing()) return;
		const docEl = document.documentElement;
		const body = document.body;
		const main = getMain();
		const isChatMain = !!main && (S.view === "chat" || !!main.querySelector(".chat-full-wrap"));

		// Alle Layout-Reads gebündelt vor den Writes
		const winY = window.scrollY;
		const docTop = docEl ? docEl.scrollTop : 0;
		const bodyTop = body ? body.scrollTop : 0;
		const vvTop = vv ? vv.offsetTop : 0;
		const mainTop = isChatMain ? main.scrollTop : 0;

		if (!(winY > 0 || docTop > 0 || bodyTop > 0 || vvTop > 0 || mainTop > 0)) return;

		if (winY > 0 || docTop > 0 || bodyTop > 0 || vvTop > 0) window.scrollTo(0, 0);
		if (docTop > 0) docEl.scrollTop = 0;
		if (bodyTop > 0) body.scrollTop = 0;
		if (mainTop > 0) main.scrollTop = 0;
	};

	const resetTimers = [0, 0, 0];
	const scheduleResetViewport = () => {
		for (let i = 0; i < RESET_DELAYS.length; i++) {
			clearTimeout(resetTimers[i]);
			resetTimers[i] = setTimeout(resetViewportScroll, RESET_DELAYS[i]);
		}
	};

	if (vv) {
		let kbOpen = false;
		vv.addEventListener("resize", () => {
			const open = vv.height < window.innerHeight * 0.85;
			if (kbOpen && !open) scheduleResetViewport();
			kbOpen = open;
		});
	}

	let focusOutTimer = 0;
	document.addEventListener("focusout", (e) => {
		const tag = e.target?.tagName;
		if (tag === "INPUT" || tag === "TEXTAREA") {
			clearTimeout(focusOutTimer);
			focusOutTimer = setTimeout(() => {
				if (!isEditing()) scheduleResetViewport();
			}, 60);
		}
	});
}

export const APP = {
	COLLAPSE,
	CHATS,
	wireEvents,
	closeOverlay,
	newPageFlow,
	startNewChat,
	createPageInNewTab,
	openAnki,
	setAnkiZen,
	rateAndReviewCard,
	showStudyAnswer,
};
