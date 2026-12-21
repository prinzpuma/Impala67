// Startseite für PC und Tablet, füllt das Fenster (Höhen: home.css).
// Oben die zuletzt bearbeiteten Seiten als Blätter in einer Mappe und die Karteikarten, darunter
// Lernzeit (home-lernzeit.js) und Tagesartikel (home-article.js), unten die Lernanalyse
// (lernanalyse.js). Reines Markup aus fertigen Daten; render.js sammelt.
// Klicks laufen über die data-*-Handler in app.js. Styles: home.css.
import { U } from "./util.js";
import { icon, pageIcon, pageTitle } from "./icons.js";
import { HEFT } from "./heft.js";
import { TELE } from "./telemetrie.js";
import { CORE } from "./rust-core.js";
import { lernzeitCardHtml, subjectColor, wireLernzeit } from "./home-lernzeit.js";

const esc = (s) => U.esc(s);
const GEAR = icon("gear", "", 17);
export const HOME_SHEETS = 7;
// Zeitangaben aus dem Kern (relative_time.rs), gleich in allen Versionen.
const when = (iso) => CORE.relativeTime(String(iso || ""), Date.now());

// Sekunden pro Karte: eigene Denkzeit (Median) plus Aufdecken und Bewerten; ohne Daten 20 s
function secPerCard() {
	const think = TELE.thinkMedian ? TELE.thinkMedian() : 0;
	return think ? Math.min(60, think / 1000 + 4) : 20;
}

// Erste Textzeilen als Vorschau — Markdown-Zeichen weg, Leerzeilen raus, keine Titel-Dopplung
const excerpt = (pg) => CORE.mdExcerpt(String(pg.title || ""), String(pg.content || ""));

// Selbst gewähltes Seitensymbol (Sprite, nie der gespeicherte Name) und Titel
const title = (pg) => (pg.icon ? `<span class="hv-ico">${pageIcon(pg)}</span>` : "") + esc(pageTitle(pg, "Ohne Titel"));

function place(pg) {
	if (pg.kind !== "heft") return pg.pdfId ? "PDF" : "Notiz";
	const n = HEFT.pagesOf(pg.id) || 1;
	return `Seite ${Math.min(HEFT.lastPage(pg.id), n - 1) + 1} von ${n}`;
}

const lipHtml = (title, meta, color) =>
	`<span><b>${title}</b><small><i class="hv-swatch" style="background:${color}"></i>${esc(meta)}</small></span><em>Weitermachen</em>`;

// sheets: [{ page, subject }] – neueste zuerst. Zeigen auf ein Blatt hebt es an und beschriftet die Mappe.
function trayHtml(sheets) {
	if (!sheets.length) return '<button class="hv-tray hv-tray-empty" data-homeaction="newpage"><b>Erste Seite anlegen</b><small>Hier liegen später deine zuletzt bearbeiteten Seiten.</small></button>';
	const parts = sheets.map(({ page: pg, subject }, i) => {
		const heft = pg.kind === "heft", lines = heft || pg.pdfId ? [] : excerpt(pg);
		const face = heft ? `<img data-key="th:${esc(pg.id)}" data-heftthumb="${esc(pg.id)}" alt="">`
			: pg.pdfId ? '<span class="hv-sheet-pdf">PDF</span>'
			: lines.map((l) => `<span>${esc(l)}</span>`).join("") || "<span>Leere Seite</span>";
		const meta = [subject, place(pg), when(pg.updated)].filter(Boolean).join(", ");
		return { title: title(pg), meta, color: subjectColor(subject), html:
			`<button class="hv-sheet${heft ? " paper" : ""}${i ? "" : " up"}" data-key="sheet:${esc(pg.id)}" data-page="${esc(pg.id)}" data-meta="${esc(meta)}" aria-label="${esc(pageTitle(pg, "Ohne Titel"))}" style="--i:${i};--c:${subjectColor(subject)}">${face}<span class="hv-sheet-title" hidden>${title(pg)}</span></button>` };
	});
	const first = parts[0];
	return `<div class="hv-tray" data-key="tray">${parts.map((p) => p.html).join("")}` +
		`<button class="hv-lip" data-key="lip" data-page="${esc(sheets[0].page.id)}">${lipHtml(first.title, first.meta, first.color)}</button></div>`;
}

// „Weißt du's noch?“: täglich eine andere schon gelernte Karte, nur zum Aufdecken (keine Bewertung,
// der Lernplan bleibt unberührt). Bilder/Formeln/HTML raus, Lückentext wird zur Lücke.
const cardText = (md) => CORE.mdCardText(String(md || ""));
const _frontOk = new Map();
function frontOk(front) {
	const key = String(front || "");
	let ok = _frontOk.get(key);
	if (ok === undefined) {
		if (_frontOk.size > 10000) _frontOk.clear();
		ok = cardText(key).length >= 3;
		_frontOk.set(key, ok);
	}
	return ok;
}
function recall(cards) {
	const pool = cards.filter((c) => c && !c.suspended && c.srs && c.srs.state === "review" && frontOk(c.front));
	if (pool.length < 5) return null;
	const day = Math.floor((Date.now() - new Date().getTimezoneOffset() * 6e4) / 864e5);
	const c = pool[(day * 2654435761 >>> 0) % pool.length];
	const cloze = CORE.clozeRecall(String(c.front || ""));
	const q = cloze ? cardText(cloze.question) : cardText(c.front);
	const a = cloze ? cloze.answers.map(cardText).join(" · ") : cardText(c.back);
	if (!a) return null;
	const cut = (t, n) => (t.length > n ? t.slice(0, n - 1) + "…" : t);
	return { id: c.id, question: cut(q, 140), answer: cut(a, 220) };
}

function deckHtml(cards, open) {
	const r = recall(cards), min = Math.max(1, Math.round(open * secPerCard() / 60));
	const flip = r ? `<button class="hv-flip" data-key="recall:${esc(r.id)}" aria-pressed="false"><span class="hv-flip-in">` +
		`<span class="hv-front"><small>Weißt du's noch?</small><b>${esc(r.question)}</b><small>Zum Umdrehen tippen</small></span>` +
		`<span class="hv-back"><small>Antwort</small><b>${esc(r.answer)}</b></span></span></button>` : "";
	const due = open
		? `<div class="hv-due on"><span><b>${open} ${open === 1 ? "Karte" : "Karten"}</b> etwa ${min} Min</span><button class="primary" data-homeaction="cards">Lernen</button></div>`
		: cards.length
			? `<div class="hv-due done"><span><b>${icon("check", "i-strong", 18)} Alles gelernt</b> Morgen geht's weiter</span></div>`
			: '<div class="hv-due"><span><b>Keine Karten</b></span><button class="tonal" data-homeaction="cards">Karten anlegen</button></div>';
	return `<div class="hv-deck" data-key="deck">${flip}${due}</div>`;
}


export function homeViewHtml({ greeting, name, conflictCount, backup, sheets, favPages, study, cards, weekSeconds, goalMin, streak, timeOpen, analysisHtml, articleHtml }) {
	const head = '<header class="hv-top">' +
		`<h1>${greeting}${name ? ", " + esc(name) : ""}.</h1>` +
		'<span class="hv-tools">' +
		'<button class="tonal" data-homeaction="newpage">+ Neue Seite</button>' +
		`<button class="icon-btn" data-set="home" aria-label="Startseite anpassen" title="Startseite anpassen">${GEAR}</button>` +
		"</span></header>";

	const alert = conflictCount
		? `<p class="hv-alert"><span>${conflictCount === 1 ? "Ein Sync-Konflikt wartet" : conflictCount + " Sync-Konflikte warten"} auf deine Entscheidung.</span><button class="text-link" data-conflictopen="0">Lösen</button></p>`
		: "";
	// Nur bei echtem Handlungsbedarf (backup-status.js): Sync hängt hinterher oder es gibt gar keinen.
	const backupAlert = !backup ? ""
		: backup.level === "stale"
			? `<p class="hv-alert"><span>Änderungen seit ${esc(when(backup.since))} sind noch nicht gesichert.</span><button class="text-link" data-homeaction="backup-now">Jetzt sichern</button><button class="text-link hv-alert-later" data-homeaction="backup-later">Später</button></p>`
			: `<p class="hv-alert"><span>Deine Notizen liegen bisher nur auf diesem Gerät.</span><button class="text-link" data-homeaction="backup-setup">Sync einrichten</button><button class="text-link hv-alert-later" data-homeaction="backup-later">Später</button></p>`;

	const pins = favPages.length
		? '<nav class="hv-pins" aria-label="Angeheftet">' + favPages.slice(0, 6).map((pg) => `<button class="chip" data-page="${esc(pg.id)}"><span class="hv-pin-t">${title(pg)}</span></button>`).join("") + "</nav>"
		: "";

	return '<div class="home hv" data-key="home"><div class="hv-page">' +
		head + alert + backupAlert + trayHtml(sheets) + deckHtml(cards, study.neu + study.review + study.learn) + pins +
		lernzeitCardHtml({ weekSeconds, goalMin, streak, open: timeOpen }) + articleHtml + analysisHtml +
		"</div></div>";
}

// Je Element nur einmal: Der Morph (dom-morph.js) verwendet Knoten über Neuzeichnungen hinweg weiter.
const wired = new WeakSet();
function once(el, wire) { if (el && !wired.has(el)) { wired.add(el); wire(el); } }

function wireTray(tray) {
	const lift = (e) => {
		const sheet = e.target.closest(".hv-sheet"), lip = tray.querySelector(".hv-lip");
		if (!sheet || !lip || sheet.classList.contains("up")) return;
		for (const s of tray.querySelectorAll(".hv-sheet")) s.classList.toggle("up", s === sheet);
		lip.dataset.page = sheet.dataset.page;
		lip.innerHTML = lipHtml(sheet.querySelector(".hv-sheet-title").innerHTML, sheet.dataset.meta, sheet.style.getPropertyValue("--c"));
	};
	tray.addEventListener("pointerover", lift);
	tray.addEventListener("focusin", lift);
}

// Nach dem Rendern: Bedienung anschließen und Heft-Vorschauen nachladen (HEFT cached)
export function hydrateHome(root) {
	// Formeln im Tagesartikel (home-article.js) setzen
	for (const el of root.querySelectorAll(".hv-article-body")) U.renderMath(el);
	once(root.querySelector("div.hv-tray"), wireTray);
	once(root.querySelector(".hv-time"), wireLernzeit);
	once(root.querySelector(".hv-flip"), (flip) => flip.addEventListener("click", () => flip.setAttribute("aria-pressed", String(flip.getAttribute("aria-pressed") !== "true"))));
	for (const img of root.querySelectorAll("img[data-heftthumb]")) {
		const id = img.dataset.heftthumb;
		HEFT.thumbnail(id, HEFT.lastPage(id), 480).then((url) => url || HEFT.thumbnail(id, 0, 480)).then((url) => {
			if (!url || img.getAttribute("src") === url) return;
			img.src = url;
			img.dataset.hydrated = "1";
		}).catch(() => {});
	}
}
