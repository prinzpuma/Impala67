"use strict";
// render-model-menu.js — KI-Status-Chip, Modell-Leiste und Modell-/Denkaufwand-Menü.
// Aus render.js ausgelagert.
import { AI } from "./ai.js";
import { S, favModels, toggleFavModel } from "./state.js";
import { U } from "./util.js";
import { SETTINGS } from "./settings.js";
import { POPOVERS } from "./popovers.js";
import { icon } from "./icons.js";
import { UI } from "./ui.js";

const esc = (s) => U.esc(s);
const $ = (id) => U.el(id);

export const MODEL_MENUS = [
	["modelMenu", "panel", "btnModelMenu"],
	["modelMenuFull", "full", "btnModelChipFull"],
];

export const AI_STATUS = {
	online: { cls: "online", dot: "is-ok", title: "KI verbunden", label: "KI online" },
	offline: { cls: "offline", dot: "is-bad", title: "KI nicht erreichbar (Einstellungen → KI prüfen)", label: "KI offline" },
	checking: { cls: "checking", dot: "is-busy", title: "KI-Status wird geprüft…", label: "KI …" },
};

export function fillAiStatusChip(chip, meta) {
	if (!chip) return;
	chip.hidden = false;
	// PERF: Den Chip bei jedem Frame neu zu schreiben setzte die Blink-Animation zurück —
	// „KI wird geprüft“ wirkte eingefroren. Label und Titel hängen eindeutig an cls.
	if (chip._statusKey === meta.cls) return;
	chip._statusKey = meta.cls;
	chip.className = "chip ai-status-chip " + meta.cls;
	chip.title = meta.title + " — Klick: erneut prüfen";
	chip.innerHTML = `<span class="status-dot ${meta.dot}"></span><span class="ai-status-label">${esc(meta.label)}</span>`;
}

export function renderStatusDot() {
	const meta = AI_STATUS[S.aiOnline === true ? "online" : S.aiOnline === false ? "offline" : "checking"];
	// FIX: Side-Chip IMMER befüllen (auch bei eingeklapptem Panel), sonst ist die Pille
	// beim Aufklappen leer.
	fillAiStatusChip($("aiStatusChip"), meta);
	const fullChip = $("aiStatusChipFull");
	if (fullChip) {
		if (S.view === "chat") fillAiStatusChip(fullChip, meta);
		else fullChip.hidden = true;
	}
	SETTINGS.refreshAiStatusUi?.();
}

const currentProvider = () => (S.settings.aiProviders || []).find((p) => p.id === S.settings.aiProviderId);

export function currentModelLabel() {
	const cur = S.settings.aiModel || "";
	const pr = currentProvider();
	if (!cur) return "Kein Modell";
	if (cur === "impala-ai") return pr?.name || "Impala AI";
	return (pr ? pr.name + " · " : "") + cur;
}

export function renderModelBar() {
	const title = "Modell: " + currentModelLabel();
	let modelIcon;
	for (const id of ["btnModelChipFull", "btnModelMenu"]) {
		const b = $(id);
		if (!b) continue;
		if (!b._iconSet) {
			modelIcon ??= icon("model");
			b.innerHTML = modelIcon;
			b._iconSet = true;
		}
		b.title = title;
	}
	renderModelMenu();
}

export function currentThinkingCapability() {
	const pr = currentProvider();
	const base = String(pr?.base || "").replace(/\/+$/, "");
	const key = `${String(S.settings.aiProviderId || "")}::${base}::${String(S.settings.aiModel || "")}`;
	return (S.thinkingCapabilities || {})[key] || null;
}

// Capture: Der Stern darf nicht gleichzeitig das Modell umschalten.
document.addEventListener("click", (e) => {
	const b = e.target?.closest?.("[data-modelfav]");
	if (!b) return;
	e.preventDefault();
	e.stopPropagation();
	toggleFavModel(b.dataset.modelfav);
	renderModelMenu();
	if (typeof SETTINGS.paintSettingsModels === "function") SETTINGS.paintSettingsModels();
}, true);

// Modell-Menü (kleines Panel + großer Chat): Startebene mit den Untermenüs „Modell“ und
// „Denkaufwand“. Die Ebene steht in S.modelMenuSection (data-modelsubmenu/-back), weil das
// Menü bei jedem Modell-Update neu gezeichnet wird. Favoriten stehen quellenübergreifend oben.
export function modelMenuInnerHtml() {
	const providers = S.settings.aiProviders || [];
	const curPr = S.settings.aiProviderId || "";
	const curModel = S.settings.aiModel || "";
	const live = S.availableModels || [];
	const section = S.modelMenuSection || "root";
	const back = (title) => UI.menuItem({ back: title, attrs: { "data-modelmenuback": "1" } });
	const enabled = S.settings.thinkingEnabled !== false;
	const cap = currentThinkingCapability();
	const thinkingLabel = cap?.error ? "Nicht steuerbar" : enabled ? "Automatisch" : (cap?.offLabel || "Reduziert");

	if (section === "root") {
		return UI.menuItems([
			{ label: "Modell", icon: "model", hint: currentModelLabel(), arrow: true, attrs: { "data-modelsubmenu": "models" } },
			{ label: "Denkaufwand", icon: "brain", hint: thinkingLabel, arrow: true, attrs: { "data-modelsubmenu": "thinking" } },
		]);
	}
	if (section === "thinking") {
		if (!cap || cap.state === "loading") return back("Denkaufwand") + UI.menuItem({ note: "API-Fähigkeiten werden geprüft…" });
		if (cap.error) return back("Denkaufwand") + UI.menuItem({ note: cap.error });
		return back("Denkaufwand") + UI.menuItems([
			{ note: "Das Modell wählt automatisch eine passende Tiefe; für schnellere Antworten lässt sie sich auf das dokumentierte Minimum begrenzen." },
			{ label: "Automatisch", active: enabled, attrs: { "data-thinkingenabled": "1" } },
			{ label: cap.offLabel || "Reduziert", active: !enabled, attrs: { "data-thinkingenabled": "0" } },
		]);
	}

	const favSet = favModels();
	const rows = (ms) => ms.map((m) => {
		const favKey = `${m.providerId}::${m.id}`;
		const fav = favSet.has(favKey);
		return '<div class="menu-row">' +
			UI.menuItem({ label: m.id === "impala-ai" ? "Impala AI" : m.id, active: m.providerId === curPr && m.id === curModel, attrs: { "data-modelset": favKey } }) +
			UI.iconButton("star", fav ? "Favorit entfernen" : "Als Favorit ganz nach oben pinnen", {
				cls: "model-fav" + (fav ? " on" : ""),
				iconCls: fav ? "i-fill" : "",
				attrs: { "data-modelfav": favKey },
			}) + "</div>";
	}).join("");
	const label = (text) => UI.menuItem({ heading: text });

	const favLive = [];
	const byProvider = new Map();
	for (const m of live) {
		if (favSet.has(`${m.providerId}::${m.id}`)) {
			favLive.push(m);
		} else {
			let list = byProvider.get(m.providerId);
			if (!list) byProvider.set(m.providerId, (list = []));
			list.push(m);
		}
	}

	let body = favLive.length ? label("Favoriten") + rows(favLive) : "";
	for (const pr of providers) {
		const rest = byProvider.get(pr.id);
		if (rest) body += label(pr.name || pr.id) + rows(rest);
	}
	// Beim ersten Öffnen nicht auf einen ausgeschalteten lokalen Server warten: gespeicherte
	// Auswahl und Presets sind sofort nutzbar, die Live-Liste folgt danach.
	if (!body) {
		const knownProviders = new Set(providers.map((p) => p.id));
		const fallback = [];
		const seen = new Set();
		const add = (providerId, id) => {
			const key = `${providerId}::${id}`;
			if (id && knownProviders.has(providerId) && !seen.has(key)) {
				seen.add(key);
				fallback.push({ providerId, id });
			}
		};
		add(curPr, curModel);
		for (const preset of AI.MODEL_PRESETS || []) add(preset.provider, preset.value);
		if (fallback.length) body = label("Gespeichert & Vorschläge") + rows(fallback);
	}

	const loading = S.modelMenuLoading ? '<div class="menu-note model-refresh-note">Modelle werden aktualisiert…</div>' : "";
	return back("Modell") + loading + (body || UI.menuItem({ note: "Gerade ist kein Modell erreichbar oder geladen." }));
}

export function renderModelMenu() {
	const anchor = S.modelMenuAnchor || "panel";
	let inner;
	for (const [id, which, btnId] of MODEL_MENUS) {
		const m = $(id);
		if (!m) continue;
		const show = Boolean(S.modelMenuOpen && anchor === which);
		m.hidden = !show;
		if (show) {
			inner ??= modelMenuInnerHtml();
			m.innerHTML = inner;
			POPOVERS.position($(btnId), m, { prefer: "above", gap: 6 });
		}
	}
}
