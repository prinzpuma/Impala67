// Beispieldaten für Bilder der drei Versionen (nur Erfundenes, das Repo ist öffentlich): schreibt eine
// Impala67-Exportdatei. Alle Zeiten hängen am heutigen Tag, damit Startseite, Lernzeit und Fälligkeiten leben.
// Aufruf: node tools/ansichten/demo.mjs <ziel.json>
import fs from "node:fs";

const NOW = Date.now();
const DAY = 86_400_000;
const MIN = 60_000;
const iso = (ms) => new Date(ms).toISOString();
const events = [];
let last = 0;
const add = (ms, type, payload) => {
	// Reihenfolge im Log = Reihenfolge der Zeiten; gleiche Zeiten bekommen je 1 ms Abstand.
	events.push({ id: `demo-${String(events.length).padStart(4, "0")}`, t: iso(ms), type, payload, ms, n: last++ });
};
// Fester Zufall: Jeder Lauf zeigt dieselben Bilder.
let seed = 67;
const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;

const START = NOW - 60 * DAY;

/* ---- Seiten ---- */
const page = (id, title, extra = {}, daysAgo = 20) => add(NOW - daysAgo * DAY, "pageCreate", { id, title, ...extra });

const ALLE_BLOECKE = `Diese Seite zeigt jede Blockart einmal, mit **fettem**, *kursivem*, ~~gestrichenem~~ und \`Code\`-Text sowie einem [Link](https://example.org).

## Aufgaben

- [x] Skript lesen
- [ ] Übungsblatt 4 rechnen
- [ ] Zusammenfassung schreiben

## Listen

- Grenzwerte
  - links- und rechtsseitig
  - im Unendlichen
- Stetigkeit

1. Definition aufschreiben
2. Beispiel suchen
3. Beweis nachvollziehen

> Mathematik ist die Kunst, verschiedenen Dingen denselben Namen zu geben.

> [!blue] Merke
> Eine differenzierbare Funktion ist immer stetig. Die Umkehrung gilt nicht.

<details><summary>Beweisidee aufklappen</summary>

Den Differenzenquotienten mit $x - a$ multiplizieren und den Grenzwert bilden.

</details>

## Formel

$$
f'(a) = \\lim_{h \\to 0} \\frac{f(a+h) - f(a)}{h}
$$

Im Text steht $e^{i\\pi} + 1 = 0$ direkt in der Zeile.

## Code

\`\`\`python
def ableitung(f, a, h=1e-6):
    # zentraler Differenzenquotient
    return (f(a + h) - f(a - h)) / (2 * h)

print(ableitung(lambda x: x ** 2, 3))
\`\`\`

## Tabelle

| Funktion | Ableitung | Regel |
|---|---|---|
| $x^n$ | $n x^{n-1}$ | Potenzregel |
| $\\sin x$ | $\\cos x$ | Trigonometrie |
| $e^x$ | $e^x$ | Exponentialfunktion |

---

:::columns
**Vorteile**

- schnell
- anschaulich
:::split
**Nachteile**

- ungenau
- rundungsanfällig
:::end
`;

add(START, "workspaceCreate", { id: "ws-privat", name: "Freizeit" });
page("p-mathe", "Mathematik", { icon: "svg:atom:blue", content: "Alles zur Vorlesung Analysis 1." }, 55);
page("p-analysis", "Analysis: Ableitungen", { parentId: "p-mathe", icon: "svg:trending-up", content: ALLE_BLOECKE, tags: ["analysis"] }, 40);
page("p-integral", "Integralrechnung", { parentId: "p-mathe", content: "Der Hauptsatz verbindet Ableitung und Integral. Siehe [[Analysis: Ableitungen]].\n\n$$\n\\int_a^b f(x)\\,dx = F(b) - F(a)\n$$\n" }, 30);
page("p-lina", "Lineare Algebra", { parentId: "p-mathe", content: "Vektorräume, Matrizen und Eigenwerte." }, 28);
page("p-info", "Informatik", { icon: "svg:laptop:violet", content: "Notizen zu Algorithmen und Datenstrukturen." }, 54);
page("p-sort", "Sortierverfahren", { parentId: "p-info", content: "## Quicksort\n\nIm Mittel $O(n \\log n)$, im schlechtesten Fall $O(n^2)$.\n\n```js\nconst sortiert = zahlen.toSorted((a, b) => a - b);\n```\n\n## Mergesort\n\nImmer $O(n \\log n)$, braucht aber zusätzlichen Speicher." }, 18);
page("p-graphen", "Graphen und Bäume", { parentId: "p-info", content: "Breitensuche, Tiefensuche und kürzeste Wege. Grundlage für [[Sortierverfahren]] mit Heaps." }, 12);
page("p-physik", "Physik", { icon: "svg:magnet:orange", content: "Mechanik und Elektrodynamik." }, 50);
page("p-kinematik", "Kinematik", { parentId: "p-physik", content: "Geschwindigkeit ist die Ableitung des Ortes nach der Zeit. Siehe [[Analysis: Ableitungen]]." }, 9);
page("p-lang", "Eine Notiz mit einem wirklich sehr langen Titel, der in keine Zeile der Seitenleiste passt", { parentId: "p-physik", content: "Prüft das Kürzen langer Titel." }, 6);
page("p-reise", "Reiseplanung Norwegen", { workspaceId: "ws-privat", icon: "svg:mountain:green", content: "- [ ] Zelt prüfen\n- [ ] Fähre buchen" }, 15);
page("p-alt", "Altes Semester", { content: "Archivierte Unterlagen." }, 58);
page("p-weg", "Verworfener Entwurf", { content: "Liegt im Papierkorb." }, 25);
page("p-weg2", "Doppelte Mitschrift", { content: "Liegt auch im Papierkorb." }, 24);
add(NOW - 10 * DAY, "pageArchive", { id: "p-alt" });
add(NOW - 3 * DAY, "pageTrash", { id: "p-weg" });
add(NOW - 1 * DAY, "pageTrash", { id: "p-weg2" });
add(NOW - 5 * DAY, "pageUpdate", { id: "p-analysis", patch: { favorite: true } });
add(NOW - 5 * DAY, "pageUpdate", { id: "p-sort", patch: { favorite: true } });

/* ---- Hefte ---- */
const folder = (id, title, parentId) => add(START, "gnFolderCreate", { id, title, parentId: parentId || null, order: events.length });
folder("gn-mathe", "Mathematik");
folder("gn-info", "Informatik");
const heft = (id, title, extra, daysAgo) => page(id, title, { kind: "heft", ...extra }, daysAgo);
heft("h-blatt", "Übungsblatt 4", { gnFolderId: "gn-mathe", parentId: "p-mathe" }, 8);
heft("h-mitschrift", "Mitschrift Vorlesung", { gnFolderId: "gn-mathe" }, 14);
heft("h-skizzen", "Skizzen", {}, 5);

let sid = 0;
const stroke = (pts, color = "#1c1c1e", size = 3, tool = "pen") => ({ id: `s${sid++}`, tool, color, size, pts });
/** Wellenzeile, die wie eine Handschrift-Zeile aussieht. */
const line = (x, y, w, color) => {
	const out = [];
	let cx = x;
	while (cx < x + w) {
		const word = 50 + rnd() * 90;
		const pts = [];
		for (let i = 0; i <= word; i += 3) pts.push([+(cx + i).toFixed(1), +(y + Math.sin(i / 5) * (7 + rnd() * 5) - (rnd() < 0.08 ? 16 : 0)).toFixed(1), +(0.4 + rnd() * 0.3).toFixed(2)]);
		out.push(stroke(pts, color));
		cx += word + 22;
	}
	return out;
};
const curve = (f, x0, x1, color, size = 4) => {
	const pts = [];
	for (let x = x0; x <= x1; x += 4) pts.push([x, +f(x).toFixed(1), 0.5]);
	return stroke(pts, color, size);
};
const heftPage = (pageId, pid, paper, strokes, texts = []) => add(NOW - 2 * DAY, "heftOps", {
	pageId,
	ops: [
		{ t: "pg+", page: { id: pid, paper } },
		...strokes.map((o) => ({ t: "s+", p: pid, o })),
		...texts.map((o) => ({ t: "x+", p: pid, o })),
	],
});
heftPage("h-blatt", "hb1", "grid", [
	...line(90, 130, 520, "#2f6fed"),
	...line(90, 210, 640),
	...line(90, 270, 560),
	stroke([[120, 720, 0.5], [820, 720, 0.5]], "#1c1c1e", 3),
	stroke([[160, 400, 0.5], [160, 860, 0.5]], "#1c1c1e", 3),
	curve((x) => 720 - ((x - 160) / 60) ** 2 * 2.2, 160, 780, "#e0483e", 5),
	curve((x) => 720 - (x - 420) * 0.55, 330, 800, "#2f6fed", 3),
	stroke([[90, 205, 0.5], [420, 205, 0.5]], "#ffd60a", 22, "marker"),
	...line(90, 980, 600),
	...line(90, 1040, 480),
], [{ id: "x1", x: 560, y: 420, w: 320, text: "Tangente bei x = 2", size: 28, color: "#e0483e" }]);
heftPage("h-blatt", "hb2", "grid", [...line(90, 150, 600), ...line(90, 220, 640), ...line(90, 290, 420)]);
heftPage("h-mitschrift", "hm1", "lined", Array.from({ length: 12 }, (_, i) => line(110, 140 + i * 72, 480 + rnd() * 260, i % 5 ? undefined : "#2f6fed")).flat());
heftPage("h-skizzen", "hs1", "dots", [
	curve((x) => 500 + Math.sin(x / 60) * 160, 120, 860, "#4aca80", 6),
	curve((x) => 500 + Math.cos(x / 60) * 160, 120, 860, "#a888f8", 6),
]);

/* ---- Karteikarten ---- */
const DECKS = [
	["Mathematik::Analysis", "p-analysis", [
		["Was ist die Ableitung von $x^n$?", "$n \\cdot x^{n-1}$"],
		["Wann heißt eine Funktion in $a$ stetig?", "Wenn $\\lim_{x \\to a} f(x) = f(a)$ gilt."],
		["Produktregel?", "$(uv)' = u'v + uv'$"],
		["Kettenregel?", "$(f \\circ g)' = (f' \\circ g) \\cdot g'$"],
		["Was sagt der Mittelwertsatz?", "Es gibt ein $\\xi$ zwischen $a$ und $b$ mit $f'(\\xi) = \\frac{f(b) - f(a)}{b - a}$."],
		["Ableitung von $\\ln x$?", "$\\frac{1}{x}$"],
	]],
	["Mathematik::Lineare Algebra", "p-lina", [
		["Wann ist eine Matrix invertierbar?", "Wenn ihre Determinante nicht null ist."],
		["Was ist ein Eigenvektor?", "Ein Vektor $v \\ne 0$ mit $Av = \\lambda v$."],
		["Rangsatz?", "$\\dim V = \\dim \\ker f + \\dim \\operatorname{im} f$"],
	]],
	["Informatik::Algorithmen", "p-sort", [
		["Laufzeit von Mergesort?", "$O(n \\log n)$ in jedem Fall"],
		["Was ist ein stabiles Sortierverfahren?", "Gleiche Elemente behalten ihre Reihenfolge."],
		["Worst Case von Quicksort?", "$O(n^2)$"],
		["Was macht die Breitensuche?", "Sie besucht die Knoten eines Graphen Ebene für Ebene."],
	]],
	["Physik", "p-kinematik", [
		["Einheit der Kraft?", "Newton, $1\\,\\mathrm{N} = 1\\,\\mathrm{kg\\,m/s^2}$"],
		["Zweites Newtonsches Gesetz?", "$F = m \\cdot a$"],
	]],
];
let cn = 0;
for (const [deck, pageId, cards] of DECKS) for (const [front, back] of cards) {
	const id = `c${cn}`;
	add(START + cn * MIN, "cardCreate", { id, deck, pageId, front, back });
	// Jede vierte Karte bleibt neu, die übrigen haben Wiederholungen über die letzten Wochen.
	if (cn % 4 !== 3) {
		let ms = NOW - (42 - (cn % 5) * 3) * DAY;
		let stability = 2;
		let reps = 0;
		while (ms < NOW - 6 * 3_600_000) {
			const grade = rnd() < 0.18 ? 1 : rnd() < 0.7 ? 3 : 4;
			stability = grade === 1 ? Math.max(1, stability * 0.4) : stability * (grade === 4 ? 2.1 : 1.6);
			reps++;
			const due = ms + stability * DAY;
			add(ms, "cardReview", {
				id, grade, first: reps === 1, learning: reps === 1, deck,
				srs: { state: "review", stability: +stability.toFixed(2), difficulty: 5, due: iso(due), reps, lapses: 0, step: 0, last: iso(ms) },
			});
			ms = due + rnd() * DAY;
		}
	}
	cn++;
}
add(START + cn * MIN, "cardCreate", { id: "c-cloze", deck: "Informatik::Algorithmen", pageId: "p-graphen", front: "Ein {{c1::Heap}} liefert das kleinste Element in {{c2::konstanter}} Zeit.", back: "", type: "cloze", cloze: 1 });

/* ---- Wissensgraph (Themenkarte) ---- */
const skill = (id, subjectId, topicId, title, cardIds, prereqIds = [], more = {}) => ({ id, subjectId, topicId, title, description: `Grundlagen zu ${title}.`, cardIds, pageIds: [], prereqIds, manualPrereqIds: [], customTitle: false, customSubject: false, customTopic: false, ...more });
add(NOW - 1 * DAY, "settingsSet", { knowledgeGraph: {
	v: 5, updated: iso(NOW - 1 * DAY), model: "beispiel", sourceFingerprint: "beispiel",
	subjects: [{ id: "f-m", name: "Mathematik" }, { id: "f-i", name: "Informatik" }, { id: "f-p", name: "Physik" }],
	topics: [
		{ id: "t-abl", subjectId: "f-m", name: "Ableitungen" }, { id: "t-ste", subjectId: "f-m", name: "Stetigkeit" }, { id: "t-la", subjectId: "f-m", name: "Lineare Algebra" },
		{ id: "t-sort", subjectId: "f-i", name: "Sortieren" }, { id: "t-gr", subjectId: "f-i", name: "Graphen" }, { id: "t-mech", subjectId: "f-p", name: "Mechanik" },
	],
	skills: [
		skill("s1", "f-m", "t-abl", "Potenzregel", ["c0"]), skill("s2", "f-m", "t-abl", "Produkt- und Kettenregel", ["c2", "c3"], ["s1"]), skill("s3", "f-m", "t-abl", "Logarithmus ableiten", ["c5"], ["s2"]),
		skill("s4", "f-m", "t-ste", "Stetigkeit in einem Punkt", ["c1"]), skill("s5", "f-m", "t-ste", "Mittelwertsatz", ["c4"], ["s4", "s1"]),
		skill("s6", "f-m", "t-la", "Invertierbare Matrizen", ["c6"]), skill("s7", "f-m", "t-la", "Eigenwerte und Eigenvektoren", ["c7"], ["s6"]), skill("s8", "f-m", "t-la", "Rangsatz", ["c8"], ["s6"]),
		skill("s9", "f-i", "t-sort", "Mergesort", ["c9"]), skill("s10", "f-i", "t-sort", "Stabilität", ["c10"], ["s9"]), skill("s11", "f-i", "t-sort", "Quicksort", ["c11"], ["s9"]),
		skill("s12", "f-i", "t-gr", "Breitensuche", ["c12"]), skill("s13", "f-i", "t-gr", "Kürzeste Wege", [], ["s12"], { gap: true }),
		skill("s14", "f-p", "t-mech", "Kraft und Einheiten", ["c13"]), skill("s15", "f-p", "t-mech", "Newtonsche Gesetze", ["c14"], ["s14"]),
	],
	bridges: [{ id: "b1", a: "s1", b: "s15", score: 0.7, manual: false }],
} });

/* ---- Lernzeit ---- */
const KINDS = [["notes", "Mathematik", "p-analysis"], ["cards", "Mathematik", "Mathematik::Analysis"], ["notebook", "Mathematik", "h-blatt"], ["notes", "Informatik", "p-sort"], ["ai", "Informatik", "chat-1"], ["notes", "Physik", "p-kinematik"]];
for (let d = 55; d >= 0; d--) {
	if (rnd() < 0.25 && d > 2) continue;
	const n = 1 + Math.floor(rnd() * 3);
	const base = new Date(NOW - d * DAY);
	for (let i = 0; i < n; i++) {
		const [category, subject, sourceId] = KINDS[Math.floor(rnd() * KINDS.length)];
		const from = base.setHours(8 + i * 4, Math.floor(rnd() * 50), 0, 0);
		const secs = Math.round(900 + rnd() * 3600);
		if (from + secs * 1000 > NOW) continue;
		add(from + secs * 1000, "learningSessionUpsert", {
			id: `ls-${d}-${i}`, startedAt: iso(from), endedAt: iso(from + secs * 1000), durationSeconds: secs,
			segments: [{ startedAt: iso(from), endedAt: iso(from + secs * 1000) }], category, subject, subjectSource: "page", sourceId, updated: iso(from + secs * 1000),
		});
	}
}

/* ---- Chat, Artikel, Einstellungen ---- */
add(NOW - 3 * 3_600_000, "chatUpsert", {
	id: "chat-1", title: "Quicksort verstehen", updated: iso(NOW - 3 * 3_600_000), created: iso(NOW - 4 * 3_600_000),
	messages: [
		{ mid: "m1", role: "user", content: "Warum ist Quicksort im schlechtesten Fall quadratisch?" },
		{ mid: "m2", role: "assistant", model: "beispiel-modell", content: "Weil das **Pivot** dann immer am Rand liegt.\n\n1. Jeder Schritt trennt nur *ein* Element ab.\n2. Es gibt also $n$ Ebenen mit je $O(n)$ Arbeit.\n\n$$\n\\sum_{k=1}^{n} k = \\frac{n(n+1)}{2}\n$$\n\n```python\ndef quicksort(a):\n    if len(a) < 2:\n        return a\n    p = a[len(a) // 2]\n    return quicksort([x for x in a if x < p]) + [x for x in a if x == p] + quicksort([x for x in a if x > p])\n```\n\n| Fall | Laufzeit |\n|---|---|\n| Mittel | $O(n \\log n)$ |\n| Schlecht | $O(n^2)$ |" },
		{ mid: "m3", role: "user", content: "Und wie vermeide ich das?" },
		{ mid: "m4", role: "assistant", model: "beispiel-modell", content: "Wähle das Pivot zufällig oder nimm den Median aus drei Elementen. Der schlechte Fall wird dann sehr unwahrscheinlich." },
	],
});
add(NOW - 2 * DAY, "chatUpsert", { id: "chat-2", title: "Eigenwerte berechnen", updated: iso(NOW - 2 * DAY), created: iso(NOW - 2 * DAY), messages: [{ mid: "m5", role: "user", content: "Wie berechne ich Eigenwerte?" }, { mid: "m6", role: "assistant", model: "beispiel-modell", content: "Löse $\\det(A - \\lambda I) = 0$." }] });
const local = new Date(NOW - new Date(NOW).getTimezoneOffset() * MIN).toISOString().slice(0, 10);
add(NOW - 5 * 3_600_000, "homeArticleUpsert", {
	id: `art-${local}`, day: local, created: iso(NOW - 5 * 3_600_000), topics: ["Mathematik"], title: "Warum Kettenlinien keine Parabeln sind",
	body: "Eine hängende Kette sieht aus wie eine Parabel, ist aber keine. Die Form heißt **Kettenlinie** und folgt dem Kosinus hyperbolicus.\n\n## Der Unterschied\n\nBei der Parabel ist die Last gleichmäßig über die *Breite* verteilt, bei der Kette über die *Länge*.",
	sources: [{ id: "p-analysis", title: "Analysis: Ableitungen" }],
});
// Quelle „Lokal (LM Studio)“: dahinter steht für die Bilder die nachgestellte KI aus ki-server.mjs.
add(NOW - 1 * DAY, "settingsSet", { aiProviderId: "local", aiModel: "local-model" });
add(NOW - 1 * DAY, "uiTreeSet", { key: "p-mathe", open: true });
add(NOW - 1 * DAY, "uiTreeSet", { key: "p-info", open: true });
// Zuletzt geänderte Seiten, damit „Zuletzt“ eine sinnvolle Reihenfolge hat.
add(NOW - 90 * MIN, "pageUpdate", { id: "p-sort", patch: { icon: "svg:sliders" } });
add(NOW - 40 * MIN, "pageUpdate", { id: "p-analysis", patch: { icon: "svg:trending-up" } });

events.sort((a, b) => a.ms - b.ms || a.n - b.n);
const out = events.map(({ ms: _ms, n: _n, ...ev }) => ev);
const target = process.argv[2];
if (!target) throw new Error("Aufruf: node tools/ansichten/demo.mjs <ziel.json>");
fs.writeFileSync(target, JSON.stringify({ app: "impala67", version: 1, exportedAt: iso(NOW), events: out, blobs: {} }));
console.log(`${out.length} Events → ${target}`);
