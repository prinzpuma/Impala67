"use strict";

import { S, STATE } from "./state.js";
import { U } from "./util.js";
import { UI } from "./ui.js";
import { DB } from "./db.js";
import { BUS } from "./event-bus.js";
import { TABS } from "./tabs.js";
import { HEFT } from "./heft.js";
import { EXPORT_MEDIA } from "./export-media.js";
import { icon, lead, pageIcon } from "./icons.js";
import { PLATFORM } from "./platform.js";
import { CORE } from "./rust-core.js";
import { coverSearchHtml, bindCoverSearch } from "./cover-search.js";

const renderMain = () => BUS.emit("ui:render-main");
const hydrateCovers = (root) => BUS.emit("ui:hydrate-covers", root);

// ---------- GoodNotes Documents: Cover-Presets + Notebook-Regal ----------
export const COVER_PRESETS = ["sunset", "ocean", "forest", "grape", "mono"];

export function defaultCover(pg) {
	return CORE.defaultCover(String(pg?.title || ""), String(pg?.id || ""));
}

export function folderTone(key) {
	return CORE.folderTone(String(key || ""));
}

// Jedes Heft bekommt ein ruhiges, modernes Cover im GoodNotes-6-Stil: gedämpfte, edle Farbtöne
// (kein grelles Bonbon-Bunt), feine Leinen-/Papier-Struktur, ruhiger Titel. Gleiche ID = gleiches Cover.
const COVER_HUES = { sunset: 18, ocean: 214, forest: 148, grape: 282 };
const COVER_PATTERNS = 5;
function coverLook(pg) {
	const s = String(pg.id || pg.title || "");
	let h = 2166136261;
	for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619) >>> 0;
	const preset = pg.cover || null;
	const hue = preset === "mono" ? 220 : (preset in COVER_HUES ? COVER_HUES[preset] + (h % 29) - 14 : (h * 47) % 360);
	const sat = preset === "mono" ? 6 : 20 + ((h >>> 6) % 14);
	const light = preset === "mono" ? 22 + ((h >>> 10) % 8) : 28 + ((h >>> 10) % 10);
	return "gen pat-" + ((h >>> 14) % COVER_PATTERNS) + ((h >>> 21) % 3 === 0 ? " band" : "") +
		'" style="--ch:' + hue + ";--cs:" + sat + "%;--cl:" + light + "%";
}

// Modernes Notizbuch-Cover (GoodNotes-6-Stil): feiner Buchfalz, ruhige typografische Fläche oder randloses Foto.
export function libCoverHtml(pg) {
	const title = (pg.title || "Ohne Titel").trim();
	const spine = '<div class="lib-notebook"><div class="lib-spine" aria-hidden="true"></div>';
	if (pg.coverImg) return spine + '<div class="lib-cover has-img" data-coverimg="' + U.esc(pg.coverImg) + '" role="img" aria-label="' + U.esc(title) + '"></div></div>';
	const short = title.length > 34 ? title.slice(0, 34) + "…" : title;
	const label = '<span class="lib-cover-label"><b>' + U.esc(short) + "</b></span>";
	return spine + '<div class="lib-cover ' + coverLook(pg) + '">' + label + "</div></div>";
}

// Notion-Seite als flaches Dokumentblatt (Icon, Titel, erste Textzeile, Linien) —
// bewusst Notion-Look; nur GoodNotes-Hefte bekommen das Notizbuch-Cover.
export function libDocHtml(pg) {
	const pgIcon = pageIcon(pg);
	const firstLine = CORE.mdFirstLine(String(pg.content || ""));
	return '<div class="lib-docsheet">' +
		'<span class="lib-docsheet-icon">' + pgIcon + "</span>" +
		'<span class="lib-docsheet-title">' + U.esc((pg.title || "Ohne Titel").slice(0, 44)) + "</span>" +
		(firstLine ? '<span class="lib-docsheet-text">' + U.esc(firstLine) + "</span>" : "") +
		'<span class="lib-docsheet-lines" aria-hidden="true"><i></i><i></i><i></i></span>' +
	"</div>";
}

// Kachel nach Seitentyp: Heft = GoodNotes-Notizbuch, Notion-Seite = Dokumentblatt.
export function libCardHtml(pg) {
	const fav = pg.favorite ? '<span class="lib-fav" title="Favorit">★</span>' : "";
	const isHeft = pg.kind === "heft";
	const visual = isHeft ? libCoverHtml(pg) : libDocHtml(pg);
	// Ruhiges Kontextmenü statt eines dauerhaften Emoji-Buttons auf dem Cover.
	const coverBtn = isHeft
		? '<button class="icon-btn lib-cover-btn" data-libcover="' + pg.id + '" title="Heftoptionen" aria-label="Heftoptionen">' + icon("dots") + "</button>"
		: "";
	const meta = U.fmtDate(pg.updated);
	return '<div class="lib-card" data-page="' + pg.id + '">' +
		'<div class="lib-card-visual">' + visual + fav + coverBtn + "</div>" +
		'<div class="lib-card-title">' + (pg.isTemplate ? '<span class="lib-tpl">Vorlage</span> ' : "") + U.esc(pg.title) + "</div>" +
		'<div class="lib-card-date">' + meta + "</div></div>";
}

// Eigenständiger GoodNotes-Ordner: kein Workspace, keine Notion-Seite.
function gnFolderHtml(folder, directCount, orderVal) {
	const direct = typeof directCount === "number" ? directCount : STATE.gnFolderDirectCount(folder.id);
	const ord = typeof orderVal === "number" ? orderVal : Number(folder.order || 0);
	const tone = folderTone(folder.id || folder.title);
	return '<div class="lib-folder gn-folder tone-' + tone + '" draggable="true" data-gnfolder="' + U.esc(folder.id) +
		'" data-gnitem="f:' + U.esc(folder.id) + '" data-gnorder="' + ord + '">' +
		'<span class="lib-folder-visual" aria-hidden="true"><span class="lib-folder-tab"></span><span class="lib-folder-body"></span></span>' +
		'<span class="lib-folder-name">' + U.esc(folder.title) + "</span>" +
		'<span class="lib-folder-count">' + direct + (direct === 1 ? " Objekt" : " Objekte") + "</span>" +
		'<button class="icon-btn gn-folder-more" data-gnfoldermenu="' + U.esc(folder.id) + '" title="Ordneroptionen" aria-label="Ordneroptionen">' + icon("dots") + "</button></div>";
}

// GoodNotes-artiger Neu-Dialog: eine Aktion, danach klarer Typ statt permanenter
// "Neue Ordner"-Kachel und Eingabezeile in der Bibliothek.
function openShelfNewDialog() {
	const currentFolder = typeof S.libFolder === "string" ? S.gnFolders[S.libFolder] : null;
	UI.openDialog(U.el("overlay"), {
		title: "Neu", hint: "Was möchtest du " + (currentFolder ? "in „" + currentFolder.title + "“" : "in Dokumente") + " anlegen?", focus: false,
		body: '<div class="choice-grid">' +
			'<button type="button" class="choice" data-libnewkind="heft">' + icon("notebook") + '<b>Neues Heft</b><small>Cover wählen und direkt losschreiben</small></button>' +
			'<button type="button" class="choice" data-libnewkind="folder">' + icon("folder") + '<b>Neuer Ordner</b><small>Hefte und weitere Ordner organisieren</small></button>' +
			"</div>",
	});
}

function openGnFolderMenu(folderId) {
	const folder = S.gnFolders[folderId];
	if (!folder) return;
	UI.openDialog(U.el("overlay"), {
		title: "„" + folder.title + "“", hint: "Beim Löschen bleiben Hefte und Unterordner erhalten und wandern eine Ebene nach oben.",
		actions: [{ label: "Abbrechen", close: true }, { label: "Ordner löschen", variant: "danger", attrs: { "data-gnfolderdelete": folder.id } }],
	});
}

function openShelfFolderDialog() {
	UI.openDialog(U.el("overlay"), {
		title: "Neuer Ordner", hint: "Der Ordner erscheint nur in Dokumente, nie im Seitenbaum.",
		body: '<input id="libFolderName" placeholder="Ordnername" aria-label="Ordnername" autocomplete="off">',
		actions: [{ label: "Abbrechen", close: true }, { label: "Erstellen", variant: "primary", attrs: { "data-libcreatefolder": "1" } }],
	});
}

function openShelfHeftDialog() {
	const swatches = COVER_PRESETS.map((c, i) =>
		'<button type="button" class="cover-swatch cover-' + c + (i === 0 ? " active" : "") +
		'" data-libnewcover="' + c + '" title="Cover auswählen" aria-label="Cover ' + c + '"></button>').join("");
	S.libNewCover = COVER_PRESETS[0];
	S.libNewCoverFile = null;
	const o = UI.openDialog(U.el("overlay"), {
		title: "Neues Heft", focus: false,
		body: UI.field("Name", '<input id="libHeftName" value="Neues Heft" autocomplete="off">') +
			'<div class="field"><span>Cover</span><div class="lib-create-img">' +
			'<button type="button" class="btn-sm" id="btnLibNewCoverImg">' + lead("image") + 'Eigenes Bild wählen</button><span id="libNewCoverImgName" class="hint"></span></div>' +
			'<div class="cover-grid">' + swatches + "</div></div>",
		actions: [{ label: "Abbrechen", close: true }, { label: "Heft erstellen", variant: "primary", attrs: { "data-libcreateheft": "1" } }],
	});
	const inp = o && U.el("libHeftName");
	if (inp) {
		inp.focus();
		if (!PLATFORM.isTouch()) {
			inp.select();
		} else {
			try {
				const len = inp.value.length;
				inp.setSelectionRange(len, len);
			} catch { /* ignore */ }
		}
	}
}

// Cover-Picker für bestehende Hefte aus dem GoodNotes-Regal.
function openLibCoverPicker(pageId) {
	const pg = S.pages[pageId];
	if (!pg) return;
	S.libCoverPageId = pageId;
	const swatches = COVER_PRESETS.map((c) =>
		'<button type="button" class="cover-swatch cover-' + c + (pg.cover === c && !pg.coverImg ? " active" : "") +
		'" data-libcoverset="' + c + '" title="' + c + '" aria-label="Cover ' + c + '"></button>').join("");
	const o = UI.openDialog(U.el("overlay"), {
		title: "Heftoptionen", hint: "„" + (pg.title || "Heft") + "“", focus: false, size: "lg",
		body: '<div class="lib-cover-hero"><div class="lib-cover-preview">' + libCoverHtml(pg) + "</div>" +
			'<div class="lib-cover-hero-text"><b>Eigenes Cover</b><p class="hint">' +
			(pg.coverImg ? "Dein Bild ist das Cover dieses Hefts." : "Ein eigenes Bild füllt das ganze Cover – so erkennst du das Heft im Regal sofort.") + "</p>" +
			'<button type="button" class="btn-sm primary" id="btnLibCoverUpload">' + lead("image") + (pg.coverImg ? "Anderes Bild wählen" : "Eigenes Bild wählen") + "</button></div></div>" +
			'<div class="field"><span>Bild aus Wikipedia</span>' + coverSearchHtml() + "</div>" +
			'<div class="field"><span>' + (pg.coverImg ? "Oder eine Farbe" : "Farbe") + '</span><div class="cover-grid">' + swatches + "</div></div>",
		actions: [
			{ label: pg.coverImg ? "Bild entfernen" : "Farbe zurücksetzen", variant: "quiet", attrs: { "data-libcoverset": "" } },
			"spacer",
			pg.archived
				? { label: "Aus Archiv holen", icon: "undo", attrs: { "data-pageunarchive": pg.id } }
				: { label: "Archivieren", icon: "archive", attrs: { "data-libheftarchive": pg.id } },
			{ label: "In Papierkorb", variant: "danger", attrs: { "data-libhefttrash": pg.id } },
		],
	});
	if (!o) return;
	hydrateCovers(o);
	bindCoverSearch(o, {
		title: pg.title,
		onPick: async (blobId) => {
			await STATE.dispatch("pageUpdate", { id: pageId, patch: { coverImg: blobId, cover: null } });
			S.libCoverPageId = null;
			U.closeOverlay();
			if (S.view === "library") renderMain();
		},
	});
}

// ---------- Ansichts-Umschalter: 📝 Notion · 📓 GoodNotes · 🗄 Archiv ----------
// Dasselbe Heft existiert nur EINMAL (eine Seiten-ID) — die Ansichten sind nur
// verschiedene Zuordnungen: Notion = Seitenbaum (Hefte als normale Unterseiten),
// GoodNotes = flaches Regal mit Ordnern (= Workspaces). Keine Kopien, nie zwei IDs.
function libModeTabsHtml() {
	const mode = S.libMode || "notion";
	const b = (m, label) => '<button type="button"' + (mode === m ? ' class="active"' : "") + ' data-libmode="' + m + '">' + label + "</button>";
	return '<div class="seg lib-modes">' + b("notion", lead("note") + "Notion") + b("hefte", lead("notebook") + "GoodNotes") + b("archive", lead("archive") + "Archiv") + "</div>";
}

// Einheitlicher Aufbau in allen drei Ansichten (Notion, GoodNotes, Archiv):
// Kopfzeile und Unterzeile bleiben immer an exakt derselben Position, nichts springt beim Tab-Wechsel.
function libToolbarHtml(left, right, subCount) {
	const pages = STATE.activePages();
	const hefte = pages.filter((p) => p.kind === "heft").length;
	const n = (count, one, many) => count + " " + (count === 1 ? one : many);
	const countText = subCount != null ? subCount : n(pages.length - hefte, "Seite", "Seiten") + " · " + n(hefte, "Heft", "Hefte");
	return '<div class="lib-head"><div class="lib-head-left"><h1>Bibliothek</h1>' + libModeTabsHtml() + '</div>' +
		'<div class="lib-head-tools">' + (right || "") + "</div></div>" +
		'<div class="lib-subbar"><div class="lib-toolbar-left">' + (left || "") + '</div><span class="lib-sub">' + countText + "</span></div>";
}
function libSearchHtml(placeholder) {
	return '<label class="search-field lib-search">' + icon("search") +
		'<input id="libFilter" placeholder="' + placeholder + '" autocomplete="off" value="' + U.esc(S.libFilter || "") + '"></label>';
}
// Zeilen-Info rechts: nur Hefte tragen eine dezente Marke, sonst nur das Datum.
function treeMetaHtml(pg, dateLabel) {
	return (pg.kind === "heft" ? '<span class="lib-kind">Heft</span>' : "") + '<span class="lib-date">' + dateLabel + "</span>";
}
function treeSectionHtml(name, rows, metaText) {
	return '<section class="notion-tree-workspace"><div class="notion-tree-workspace-name"><b>' + U.esc(name) + "</b>" +
		(metaText ? "<span>" + U.esc(metaText) + "</span>" : "") + "</div>" +
		'<div class="notion-tree-list">' + rows + "</div></section>";
}

// Führendes Emoji im Seitentitel sauber ins Icon ziehen, damit kein doppeltes Icon entsteht.
const LEADING_EMOJI_RE = /^(\p{Extended_Pictographic}(?:\uFE0F|\u200D\p{Extended_Pictographic})*)\s+(.+)$/u;
function splitTreeIconTitle(pg) {
	const raw = pg.title || "Ohne Titel";
	if (!pg.coverImg && !pg.icon) {
		const m = LEADING_EMOJI_RE.exec(raw);
		if (m) return { iconHtml: '<span class="page-emoji">' + U.esc(m[1]) + "</span>", title: m[2] };
	}
	return { iconHtml: pageIcon(pg), title: raw };
}

export function renderLibrary(main) {
	const mode = S.libMode || "notion";
	if (mode === "hefte") { renderHefteShelf(main); return; }
	if (mode === "archive") { renderArchiveLibrary(main); return; }
	// Notion bleibt ein kompakter Baum: Eltern, Unterseiten und ihre gespeicherte
	// Reihenfolge werden nicht in eine nach Datum sortierte Tabelle aufgelöst.
	renderNotionTree(main);
}

function renderTreeRowsFromCore(rows, rowMeta, rowActions) {
	return rows.map((r) => {
		const pg = S.pages[r.id];
		if (!pg) return "";
		const caret = r.hasKids
			? '<button class="icon-btn notion-tree-caret' + (r.collapsed ? "" : " open") + '" data-collapse="' + pg.id + '" title="Ein-/Ausklappen">' + icon("chevron-right") + "</button>"
			: '<span class="notion-tree-caret spacer"></span>';
		const { iconHtml, title } = splitTreeIconTitle(pg);
		return '<div class="notion-tree-row' + (pg.kind === "heft" ? " is-heft" : "") + (r.depth === 0 ? " is-root" : "") + '" data-page="' + pg.id + '" style="--tree-depth:' + r.depth + '">' +
			caret +
			(pg.coverImg
				? '<span class="notion-tree-icon has-img" data-coverimg="' + U.esc(pg.coverImg) + '"></span>'
				: '<span class="notion-tree-icon">' + iconHtml + "</span>") +
			'<span class="notion-tree-title">' + U.esc(title) + "</span>" +
			'<span class="notion-tree-meta">' + rowMeta(pg) + "</span>" + (rowActions ? rowActions(pg) : "") + "</div>";
	}).join("");
}

// ---------- Notion-Ansicht: kompakter Seitenbaum aus dem Rust-Kern ----------
function renderNotionTree(main) {
	const q = (S.libFilter || "").trim();
	const smart = S.libSmart || null;
	const res = STATE.libraryNotionTree(smart, null, q);
	const notionMeta = (pg) => treeMetaHtml(pg, U.fmtDate(pg.updated));
	const activeSmart = smart && smart !== "all" ? smart : null;
	const smartDefs = [["all", "Alle", res.all], ["fav", "Favoriten", res.fav], ["pdf", "PDFs", res.pdf], ["tpl", "Vorlagen", res.tpl]]
		.filter(([id, , n]) => id === "all" || n > 0 || activeSmart === id);
	const tabs = smartDefs.length > 1
		? '<div class="lib-tabs seg">' + smartDefs.map(([id, label, n]) =>
			'<button class="lib-tab' + ((smart === id || (!smart && id === "all")) ? " active" : "") + '" data-libsmart="' + id + '">' + U.esc(label) + '<span class="lib-tab-n">' + n + "</span></button>").join("") + "</div>"
		: "";
	const pages = STATE.activePages();
	const wsStats = new Map();
	for (const p of pages) {
		const ws = p.workspaceId || p.workspace || p.ws || "default";
		const cur = wsStats.get(ws) || { pages: 0, hefte: 0 };
		if (p.kind === "heft") cur.hefte++; else cur.pages++;
		wsStats.set(ws, cur);
	}
	const fmtStats = (st) => st
		? st.pages + " " + (st.pages === 1 ? "Seite" : "Seiten") + (st.hefte ? " · " + st.hefte + " " + (st.hefte === 1 ? "Heft" : "Hefte") : "")
		: "";
	const defaultWs = S.currentWorkspaceId || Object.keys(S.workspaces)[0] || "default";
	let html = '<div class="library lib-docs lib-notion-tree" data-key="lib:notion">' + libToolbarHtml(tabs,
			libSearchHtml("Seiten suchen…") +
			'<button type="button" class="icon-btn lib-new-btn" data-newpage="' + U.esc(defaultWs) + '" title="Neue Seite" aria-label="Neue Seite">' + icon("plus") + "</button>") + '<div class="lib-body">';
	for (const sec of res.sections) {
		const rows = renderTreeRowsFromCore(sec.rows, notionMeta);
		if (!rows) continue;
		const st = res.sections.length > 1 ? wsStats.get(sec.workspaceId) : null;
		html += treeSectionHtml(sec.workspaceName, rows, fmtStats(st));
	}
	if (!html.includes("notion-tree-row")) html += '<div class="empty small">Keine Seiten für diesen Filter</div>';
	U.morph(main, html + "</div></div>");
	hydrateCovers(main);
}

export async function exportWorkspaceZip(wsId) {
	const ws = S.workspaces[wsId];
	const safe = (s) => EXPORT_MEDIA.safeExportName(s || "Ohne Titel", "Seite");
	const files = [];
	const used = new Set();
	const assets = new Map();
	const usedAssetNames = new Set();
	const uniqueAssetName = (raw) => {
		const dot = raw.lastIndexOf("."), stem = dot > 0 ? raw.slice(0, dot) : raw, ext = dot > 0 ? raw.slice(dot) : "";
		let name = raw, n = 2;
		while (usedAssetNames.has(name.toLowerCase())) name = stem + " (" + (n++) + ")" + ext;
		usedAssetNames.add(name.toLowerCase());
		return name;
	};
	const addBlobAsset = async (id, preferredName) => {
		if (!id) return null;
		if (assets.has(id)) return assets.get(id);
		const asset = await EXPORT_MEDIA.loadExportAsset(id, preferredName);
		if (!asset) { assets.set(id, null); return null; }
		asset.name = uniqueAssetName(asset.name);
		files.push({ name: "_assets/" + asset.name, text: asset.data });
		assets.set(id, asset);
		return asset;
	};
	// „#“, „?“ und Klammern im Dateinamen beendeten sonst den Link.
	const assetHref = (depth, name) => "../".repeat(depth) + "_assets/" + encodeURIComponent(name).replace(/\(/g, "%28").replace(/\)/g, "%29");
	const relativeAsset = (depth, asset) => asset ? assetHref(depth, asset.name) : null;
	const walk = async (parentId, path, depth) => {
		for (const pg of STATE.childrenOf(parentId, wsId)) {
			let base = path + safe(pg.title), n = 2;
			// Ohne Groß/klein: Windows und macOS überschrieben beim Entpacken sonst „Mathe.md“ mit „mathe.md“.
			while (used.has(base.toLowerCase())) base = path + safe(pg.title) + " (" + (n++) + ")";
			used.add(base.toLowerCase());
			const hrefs = new Map();
			for (const ref of EXPORT_MEDIA.mediaReferences(pg.content)) {
				const asset = await addBlobAsset(ref.id, ref.name);
				if (asset) hrefs.set(ref.id, relativeAsset(depth, asset));
			}
			let content = EXPORT_MEDIA.rewriteMediaReferences(pg.content || "", hrefs);
			const additions = [];
			if (pg.coverImg) {
				const cover = await addBlobAsset(pg.coverImg, safe(pg.title) + " Cover");
				if (cover) additions.push("![Cover](" + relativeAsset(depth, cover) + ")");
			}
			if (pg.pdfId) {
				const pdf = await addBlobAsset(pg.pdfId, safe(pg.title) + ".pdf");
				if (pdf) additions.push("[Original-PDF](" + relativeAsset(depth, pdf) + ")");
			}
			if (pg.kind === "heft") {
				const blob = await HEFT.pdfBlob(pg.id);
				if (blob) {
					const name = uniqueAssetName(safe(pg.title) + ".pdf");
					files.push({ name: "_assets/" + name, text: new Uint8Array(await blob.arrayBuffer()) });
					additions.push("[Heft als PDF](" + assetHref(depth, name) + ")");
				}
			}
			if (additions.length) content = additions.join("\n\n") + (content ? "\n\n" + content : "");
			files.push({ name: base + ".md", text: "# " + pg.title + "\n\n" + content });
			await walk(pg.id, base + "/", depth + 1);
		}
	};
	await walk(null, "", 0);
	if (!files.length) { U.toast("Dieser Ordner hat keine Seiten."); return; }
	U.downloadBlob(safe(ws ? ws.name : "Ordner") + ".zip", U.zip(files));
}

// U.morph lässt das fokussierte Suchfeld samt Cursor stehen (vorher baute innerHTML die
// Ansicht neu: Fokusverlust, auf dem Tablet ging die Tastatur zu, IME-Eingaben brachen ab).
export function handleFilterInput(e) {
	S.libFilter = e.target.value;
	renderLibrary(U.el("main"));
}

// ---------- GoodNotes-Dokumente: eigener Dateibaum aus dem Rust-Kern ----------
export function renderHefteShelf(main) {
	const q = (S.libFilter || "").trim();
	const view = STATE.libraryGnShelf(typeof S.libFolder === "string" ? S.libFolder : null, "all", q);
	S.libFolder = view.folderId || null;
	const current = view.folderId ? S.gnFolders[view.folderId] : null;
	const crumbs = q ? '<span class="lib-crumb current">Suche</span>'
		: '<button class="lib-crumb" data-gnroot="1">Dokumente</button>' + view.ancestors.map((fid) => {
			const f = S.gnFolders[fid];
			return f ? '<span class="lib-crumb-sep">/</span><button class="lib-crumb" data-gnfolder="' + f.id + '">' + U.esc(f.title) + "</button>" : "";
		}).join("");
	const cards = view.items.map((item) => {
		if (item.kind === "folder") {
			const f = S.gnFolders[item.id];
			return f ? gnFolderHtml(f, item.directCount, item.order) : "";
		}
		const pg = S.pages[item.id];
		return pg ? libCardHtml(pg).replace('class="lib-card"', 'class="lib-card gn-card" draggable="true" data-gnitem="p:' + pg.id + '" data-gnorder="' + item.order + '"') : "";
	}).join("");
	const folderCount = view.items.filter((i) => i.kind === "folder").length;
	const heftCount = view.items.length - folderCount;
	const shelfMeta = (folderCount ? folderCount + " Ordner · " : "") + heftCount + " " + (heftCount === 1 ? "Heft" : "Hefte");
	let html = '<div class="library lib-docs lib-shelf gn-shelf" data-key="lib:shelf">' + libToolbarHtml('<div class="lib-crumbs gn-crumbs">' + crumbs + "</div>",
			libSearchHtml("Hefte suchen…") +
			'<button type="button" class="icon-btn lib-new-btn" data-libshelfnew="1" title="Neues Heft oder Ordner" aria-label="Neues Heft oder Ordner">' + icon("plus") + "</button>", shelfMeta) +
		'<div class="lib-body"><div class="lib-grid gn-grid" data-gndrop-root="1">' + cards + "</div>" +
		(view.items.length ? "" : '<div class="empty small">' + (q ? "Keine Treffer" : (current ? "Dieser Ordner ist leer." : "Noch keine Hefte oder Ordner.")) + "</div>") +
		'<p class="hint lib-shelf-hint">Ziehe Hefte auf Ordner zum Einsortieren. Ziehe Ordner auf Ordner, um Unterordner anzulegen. Die Reihenfolge hier ist unabhängig von Notion.</p></div></div>';
	U.morph(main, html);
	hydrateCovers(main);
}

// ---------- Archiv-Ansicht: dieselbe Baum-Struktur aus dem Rust-Kern ----------
export function renderArchiveLibrary(main) {
	const q = (S.libFilter || "").trim();
	const typeFilter = S.libArchiveType || "all";
	const res = STATE.libraryArchiveTree(typeFilter, q);
	const archiveMeta = (pg) => treeMetaHtml(pg, "archiviert " + U.fmtDate(pg.archivedAt || pg.updated));
	const archiveActions = (pg) => '<span class="archive-row-actions">' +
		'<button type="button" class="mini" data-pageunarchive="' + pg.id + '" title="Aus Archiv wiederherstellen">' + lead("undo") + 'Wiederherstellen</button>' +
		'<button type="button" class="mini danger" data-pagetrash="' + pg.id + '" title="In Papierkorb">' + icon("trash") + '</button></span>';
	const filterTabs = [
		["all", "Alle", res.all],
		["hefte", lead("notebook") + "Hefte", res.hefte],
		["pages", lead("note") + "Seiten", res.pages],
	];
	const tabs = '<div class="lib-tabs seg">' + filterTabs.map(([id, label, n]) =>
		'<button class="lib-tab' + (typeFilter === id ? " active" : "") + '" data-libarchivefilter="' + id + '">' + label + '<span class="lib-tab-n">' + n + "</span></button>").join("") + "</div>";
	let html = '<div class="library lib-docs lib-notion-tree lib-archive" data-key="lib:archive">' + libToolbarHtml(tabs,
			libSearchHtml("Archiv durchsuchen…") +
			'<button type="button" class="icon-btn lib-new-btn lib-new-placeholder" tabindex="-1" aria-hidden="true">' + icon("plus") + "</button>",
			res.all + (res.all === 1 ? " Eintrag" : " Einträge")) + '<div class="lib-body">';
	if (!res.all) {
		html += '<div class="empty small">Das Archiv ist leer. Archivierte Hefte und Seiten erscheinen hier und können jederzeit wiederhergestellt werden.</div>';
		U.morph(main, html + "</div></div>");
		return;
	}
	for (const sec of res.sections) {
		const rows = renderTreeRowsFromCore(sec.rows, archiveMeta, archiveActions);
		if (!rows) continue;
		html += treeSectionHtml(sec.workspaceName, rows, res.sections.length > 1 ? sec.rows.length + (sec.rows.length === 1 ? " Eintrag" : " Einträge") : "");
	}
	if (!html.includes("notion-tree-row")) html += '<div class="empty small">Keine Treffer für diese Suche im Archiv.</div>';
	U.morph(main, html + "</div></div>");
	hydrateCovers(main);
}

// Ansichts-Umschalter: eigene Delegation (Styles: css/library.css).

document.addEventListener("click", async (e) => {
	const hit = (sel) => e.target && e.target.closest && e.target.closest(sel);
	let el;
	if ((el = hit("[data-libmode]"))) { S.libMode = el.dataset.libmode; S.libFolder = null; renderMain(); return; }
	if ((el = hit("[data-libshelfnew]"))) { openShelfNewDialog(); return; }
	if ((el = hit("[data-libnewkind]"))) {
		if (el.dataset.libnewkind === "folder") openShelfFolderDialog();
		else openShelfHeftDialog();
		return;
	}
	if ((el = hit("[data-libnewcover]"))) {
		S.libNewCover = el.dataset.libnewcover;
		S.libNewCoverFile = null;
		const name = U.el("libNewCoverImgName");
		if (name) name.textContent = "";
		document.querySelectorAll("[data-libnewcover]").forEach((x) => x.classList.toggle("active", x.dataset.libnewcover === S.libNewCover));
		return;
	}
	if ((el = hit("#btnLibNewCoverImg"))) {
		// Eigenes Bild hat Vorrang vor der Farbe; gespeichert wird es erst beim Erstellen.
		const file = await U.pickImageFile();
		if (!file) return;
		S.libNewCoverFile = file;
		const name = U.el("libNewCoverImgName");
		if (name) name.textContent = file.name;
		document.querySelectorAll("[data-libnewcover]").forEach((x) => x.classList.remove("active"));
		return;
	}
	if ((el = hit("[data-libcreatefolder]"))) {
		const inp = U.el("libFolderName");
		const name = inp && inp.value.trim();
		if (!name) { if (inp) inp.focus(); return; }
		await STATE.dispatch("gnFolderCreate", { id: U.uid(), title: name, parentId: typeof S.libFolder === "string" ? S.libFolder : null, order: Date.now() });
		S.libFolder = typeof S.libFolder === "string" ? S.libFolder : null;
		U.closeOverlay();
		renderMain();
		return;
	}
	if ((el = hit("[data-libcreateheft]"))) {
		const inp = U.el("libHeftName");
		const title = (inp && inp.value.trim()) || "Neues Heft";
		const gnFolderId = typeof S.libFolder === "string" ? S.libFolder : null;
		const id = U.uid();
		let coverImg = null;
		if (S.libNewCoverFile) {
			try {
				coverImg = "cover:" + U.uid();
				await DB.putBlob(coverImg, await U.readAsBuffer(S.libNewCoverFile), { name: S.libNewCoverFile.name, type: S.libNewCoverFile.type });
			} catch (err) {
				coverImg = null;
				U.toast("Bild konnte nicht als Cover gesetzt werden: " + (err && err.message ? err.message : err), "error");
			}
		}
		await STATE.dispatch("pageCreate", { id, title, parentId: null, content: "", cover: coverImg ? null : (S.libNewCover || COVER_PRESETS[0]), coverImg, tags: [], workspaceId: S.currentWorkspaceId || "default", gnFolderId, gnOrder: Date.now(), kind: "heft" });
		S.libNewCover = null;
		S.libNewCoverFile = null;
		U.closeOverlay();
		TABS.openPage(id);
		return;
	}
	if ((el = hit("[data-gnfoldermenu]"))) { e.preventDefault(); e.stopPropagation(); openGnFolderMenu(el.dataset.gnfoldermenu); return; }
	if ((el = hit("[data-gnfolderdelete]"))) {
		const id = el.dataset.gnfolderdelete;
		await STATE.dispatch("gnFolderDelete", { id });
		if (S.libFolder === id) S.libFolder = null;
		U.closeOverlay();
		renderMain();
		return;
	}
	if ((el = hit("[data-gnroot]"))) { S.libFolder = null; renderMain(); return; }
	if ((el = hit("[data-gnfolder]"))) { S.libFolder = el.dataset.gnfolder; renderMain(); return; }
	if ((el = hit("[data-libcover]"))) {
		e.preventDefault();
		e.stopPropagation();
		openLibCoverPicker(el.dataset.libcover);
		return;
	}
	if ((el = hit("[data-libheftarchive]"))) {
		const pg = S.pages[el.dataset.libheftarchive];
		if (!pg) return;
		await STATE.dispatch("pageArchive", { id: pg.id });
		U.toast("Heft archiviert.", "success");
		S.libCoverPageId = null;
		U.closeOverlay();
		renderMain();
		return;
	}
	if ((el = hit("[data-libarchivefilter]"))) {
		S.libArchiveType = el.dataset.libarchivefilter;
		renderMain();
		return;
	}
	if ((el = hit("[data-libhefttrash]"))) {
		const pg = S.pages[el.dataset.libhefttrash];
		if (!pg || !await U.confirm('„' + pg.title + '“ in den Papierkorb legen?', { title: "Heft löschen", ok: "In Papierkorb", danger: true })) return;
		await STATE.dispatch("pageTrash", { id: pg.id });
		S.libCoverPageId = null;
		U.closeOverlay();
		renderMain();
		return;
	}
	if ((el = hit("[data-libcoverset]"))) {
		const pid = S.libCoverPageId;
		const val = el.getAttribute("data-libcoverset"); // "" = entfernen
		S.libCoverPageId = null;
		if (pid && S.pages[pid]) {
			await STATE.dispatch("pageUpdate", {
				id: pid,
				patch: val ? { cover: val, coverImg: null } : { cover: null, coverImg: null },
			});
		}
		U.closeOverlay();
		if (S.view === "library") renderMain();
		return;
	}
	if ((el = hit("#btnLibCoverUpload"))) {
		const pid = S.libCoverPageId;
		if (!pid) return;
		// U.pickImageFile: gemeinsamer Datei-Dialog (siehe auch app.js).
		const file = await U.pickImageFile();
		if (!file) return;
		try {
			const buf = await U.readAsBuffer(file);
			const blobId = "cover:" + U.uid();
			await DB.putBlob(blobId, buf, { name: file.name, type: file.type });
			await STATE.dispatch("pageUpdate", { id: pid, patch: { coverImg: blobId, cover: null } });
			S.libCoverPageId = null;
			U.closeOverlay();
			if (S.view === "library") renderMain();
		} catch (err) {
			U.toast("Bild konnte nicht als Cover gesetzt werden: " + (err && err.message ? err.message : err), "error");
		}
		return;
	}
});

// GoodNotes-Drag-and-drop ist absichtlich vollständig vom globalen Notion-Drag
// getrennt. Es verändert ausschliesslich gnFolderId/gnOrder bzw. gnFolders.
let gnDrag = null;
const clearGnDropState = () => {
	document.querySelectorAll(".gn-drop-target,.gn-dragging").forEach((el) => el.classList.remove("gn-drop-target", "gn-dragging"));
	document.querySelectorAll(".gn-drop-active").forEach((el) => el.classList.remove("gn-drop-active"));
};
const parseGnItem = (raw) => {
	const parts = String(raw || "").split(":");
	return parts.length === 2 && (parts[0] === "f" || parts[0] === "p") ? { type: parts[0], id: parts[1] } : null;
};
function gnTargetParent(item) {
	if (!item) return null;
	return item.type === "f" ? ((S.gnFolders[item.id] || {}).parentId || null) : ((S.pages[item.id] || {}).gnFolderId || null);
}
document.addEventListener("dragstart", (e) => {
	if (S.libMode !== "hefte") return;
	const node = e.target && e.target.closest && e.target.closest("[data-gnitem]");
	const item = node && parseGnItem(node.dataset.gnitem);
	if (!item) return;
	gnDrag = item;
	node.classList.add("gn-dragging");
	e.dataTransfer.effectAllowed = "move";
	e.dataTransfer.setData("text/plain", node.dataset.gnitem);
	// Die globale Notion-DnD-Delegation darf dieses Heft nicht als Notion-Seite
	// interpretieren und damit parentId/workspaceId verändern.
	e.stopImmediatePropagation();
}, true);
document.addEventListener("dragover", (e) => {
	if (!gnDrag || S.libMode !== "hefte") return;
	const folder = e.target && e.target.closest && e.target.closest("[data-gnfolder]");
	const item = e.target && e.target.closest && e.target.closest("[data-gnitem]");
	const root = e.target && e.target.closest && e.target.closest("[data-gndrop-root]");
	if (!folder && !item && !root) return;
	e.preventDefault();
	clearGnDropState();
	if (folder && folder.dataset.gnfolder !== gnDrag.id) folder.classList.add("gn-drop-target");
	else if (item && item.dataset.gnitem !== gnDrag.type + ":" + gnDrag.id) item.classList.add("gn-drop-target");
	else if (root) root.classList.add("gn-drop-active");
	e.dataTransfer.dropEffect = "move";
	e.stopImmediatePropagation();
}, true);
document.addEventListener("drop", async (e) => {
	if (!gnDrag || S.libMode !== "hefte") return;
	const folderNode = e.target && e.target.closest && e.target.closest("[data-gnfolder]");
	const itemNode = e.target && e.target.closest && e.target.closest("[data-gnitem]");
	const root = e.target && e.target.closest && e.target.closest("[data-gndrop-root]");
	if (!folderNode && !itemNode && !root) return;
	e.preventDefault();
	e.stopImmediatePropagation();
	const source = gnDrag;
	gnDrag = null;
	clearGnDropState();
	const targetItem = itemNode && parseGnItem(itemNode.dataset.gnitem);
	// Auf einen Ordner = hineinlegen (Unterordner bzw. Heft in Ordner).
	// Auf ein Heft = davor einsortieren. Freie Fläche = Dokumente-Wurzel.
	let parentId = folderNode ? folderNode.dataset.gnfolder : (targetItem ? gnTargetParent(targetItem) : null);
	if (source.type === "f" && (parentId === source.id || !S.gnFolders[source.id])) return;
	let order = Date.now();
	if (!folderNode && targetItem && itemNode) order = Number(itemNode.dataset.gnorder || Date.now()) - 0.5;
	if (source.type === "f") await STATE.dispatch("gnFolderMove", { id: source.id, parentId, order });
	else await STATE.dispatch("gnItemMove", { id: source.id, folderId: parentId, order });
	if (S.view === "library") renderMain();
}, true);
document.addEventListener("dragend", () => { gnDrag = null; clearGnDropState(); }, true);

export const LIBRARY = {
	exportWorkspaceZip,
	renderLibrary,
	renderHefteShelf,
	libCardHtml,
	libDocHtml,
	libCoverHtml,
	folderTone,
	defaultCover,
	COVER_PRESETS,
	handleFilterInput
};
