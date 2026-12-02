// Trainings-Aufgaben v5: Heftseiten ansehen (view_heft_page) und Textboxen ins Heft schreiben (write_to_heft).
// Alle Soll-Inhalte stammen aus echten Heftseiten des Nutzers (Stand vor dem 21.11.2026, nur gelesen):
//  - FKP Blatt 1 „1 · Kristallgitter, Si-Ätzung & Tetraeder“ (S. 1 Aufgabenblatt, S. 2–3 Rechnung zu Aufgabe 2, S. 4 Skriptfolie, S. 5 Aufgabe 3)
//  - „DGL 1. Ordnung Übung“ (S. 1 Teil A gelöst, S. 2 Teil B nur angefangen, S. 3 leer)
//  - „#1 · A2 · Analytische Aufgaben (Mathe-Teil)“ (S. 2–3 Handschrift), „#4 · A4 · Gedämpfter, getriebener Oszillator“ (S. 2 Handschrift)
//  - „Level 2 · Dioden & BJT (Übung)“, „3 · Stabkräfte & Freischneiden“ (S. 2), „0 · Auffrischung Lineare Algebra“ (S. 12 Determinante)
import { hasTool, calledTool, hasToolWhere, hasChange, hasChangeWhere, countCreatedCards,
	noToolErrors, noTools, noChanges, nonEmpty, maxLen, matchText, notText, writtenTo, plain, parseArgs } from "../task_helpers.mjs";

const FKP = /Kristallgitter|Si-Ätzung/i;
const DGLU = /DGL 1\. Ordnung/i;
const A2 = /A2|Analytische Aufgaben/i;
const A4 = /A4|Gedämpfter/i;
const L2 = /Level 2|Dioden/i;
const KMS = /Stabkräfte/i;
const LA = /Auffrischung/i;

const T_FKP = "„1 · Kristallgitter, Si-Ätzung & Tetraeder“";
const T_DGLU = "„DGL 1. Ordnung Übung“";
const T_A2 = "„#1 · A2 · Analytische Aufgaben (Mathe-Teil)“";
const T_A4 = "„#4 · A4 · Gedämpfter, getriebener Oszillator“";
const T_L2 = "„Level 2 · Dioden & BJT (Übung)“";

// Heftseite wirklich angesehen (Titel passt, Seite n; ohne page-Angabe zählt Seite 1).
const viewed = (re, n) => hasToolWhere("view_heft_page", (a) => re.test(String(a.title ?? a.id ?? "")) && Number(a.page ?? 1) === n);
const anyTool = (...names) => (r) => names.some((n) => hasTool(n)(r));
// Textbox auf Seite n des Hefts (Titel passt) geschrieben.
const wrote = (re, n) => hasToolWhere("write_to_heft", (a) => re.test(String(a.title ?? a.id ?? a.page_title ?? "")) && Number(a.page ?? 1) === n);
// App-Modus: offene Heftseite ist Seite 1; Titel darf fehlen.
const wroteOpen = (n) => hasToolWhere("write_to_heft", (a) => Number(a.page ?? 1) === n);
// Es wurde nur ins Heft geschrieben (keine Seite angelegt/ersetzt/umbenannt, keine Karten).
const onlyHeftWrites = (r) => r.changes.length > 0 && r.changes.every((c) => c?.op === "heft.append");
const boxText = (r) => plain(r.changes.filter((c) => c?.op === "heft.append").map((c) => [c.text, c.content].filter(Boolean).join("\n")).join("\n"));
const box = (re) => (r) => re.test(boxText(r));
const cardsJson = (r) => JSON.stringify(r.changes.filter((c) => c?.op === "card.create"));
const ok = /stimmt|richtig|korrekt|passt|fehlerfrei|in Ordnung/i;
const claimedWrong =
	/(ist|sind|war|wäre)\s+(leider\s+)?(falsch|fehlerhaft)|stimmt\s+(leider\s+)?nicht|falsch berechnet|nicht (ganz\s+)?korrekt|Korrektur erforderlich|Richtigstellung|❌|✗|(?<!keine?n?\s)\bFehler\b/i;

export default [
	// ───────────── FKP Blatt 1: Rechnung prüfen, Seiten finden ─────────────
	{
		id: "v5-heft-fkp-s2-pruefen",
		mode: "mcp",
		turns: [
			{
				text: `Schau mal in mein Heft ${T_FKP}, Seite 2. Hab ich Aufgabe 2 a und b richtig gerechnet?`,
				check: (r) => noToolErrors(r) && viewed(FKP, 2)(r) && matchText(/109[,.]5/)(r) && matchText(/1\s*\/\s*3/)(r) &&
					matchText(ok)(r) && notText(claimedWrong)(r) && noChanges(r),
			},
			{
				text: "und was kam bei c für den winkel alpha raus?",
				check: (r) => noToolErrors(r) && matchText(/75[,.]9|76\s*°/)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-s3-volumen-pruefen",
		mode: "mcp",
		turns: [
			{
				text: `Seite 3 von ${T_FKP}: stimmt mein Kreuzprodukt und das Volumen der Elementarzelle?`,
				check: (r) => noToolErrors(r) && viewed(FKP, 3)(r) && matchText(/5[,.]4/)(r) && matchText(/1[,.]35/)(r) &&
					matchText(/16[,.]2/)(r) && matchText(ok)(r) && notText(claimedWrong)(r) && noChanges(r),
			},
			{
				text: "und in nm³ umgerechnet?",
				check: (r) => noToolErrors(r) && matchText(/0[,.]016|1[,.]62\s*(·|\*|x|×)\s*10\^?\{?-2/)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-winkel-verteilt",
		mode: "mcp",
		turns: [
			{
				text: "In meinem FKP-Heft zum Übungsblatt 1 (Kristallgitter, Si-Ätzung): wo hab ich die drei Winkel α, β, γ der Translationsvektoren ausgerechnet und was kam jeweils raus?",
				check: (r) => noToolErrors(r) && viewed(FKP, 2)(r) && viewed(FKP, 3)(r) &&
					matchText(/75[,.]9/)(r) && matchText(/84[,.]3/)(r) && matchText(/83[,.]6/)(r) && noChanges(r),
			},
			{
				text: "welcher davon ist am nächsten an 90°?",
				check: (r) => noToolErrors(r) &&
					matchText(/(β|beta)[^.\n]{0,70}(nächsten|naechsten)|(nächsten|naechsten)[^.\n]{0,90}(β|beta)|\bβ\b[^.\n]{0,40}84[,.]3/i)(r) &&
					notText(/(α|alpha)[^.\n]{0,40}am\s+n(ä|ae)chsten/i)(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-volumen-weiter-hinten",
		mode: "mcp",
		turns: [
			{
				text: "Wo in meinem Heft zum FKP-Blatt 1 (Kristallgitter, Si-Ätzung) hab ich das Volumen der Elementarzelle ausgerechnet? Sag mir die Seite und das Ergebnis.",
				check: (r) => noToolErrors(r) && viewed(FKP, 3)(r) && matchText(/16[,.]2/)(r) && matchText(/Seite\s*3|S\.\s*3|dritten\s+Seite/i)(r) && noChanges(r),
			},
			{
				text: "ok, nur das Ergebnis bitte",
				check: (r) => noToolErrors(r) && maxLen(250)(r) && matchText(/16[,.]2/)(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-s4-skript-karten",
		mode: "mcp",
		turns: [
			{
				text: `Was steht auf Seite 4 in ${T_FKP} und was hab ich selbst dazugeschrieben?`,
				check: (r) => noToolErrors(r) && viewed(FKP, 4)(r) && matchText(/triklin/i)(r) && matchText(/kubisch/i)(r) &&
					matchText(/Gittervektor|Translationsvektor/i)(r) && noChanges(r),
			},
			{
				text: "mach mir daraus 3 Karten für Festkörperphysik",
				check: (r) => noToolErrors(r) && hasTool("create_cards")(r) && countCreatedCards(r) >= 3 &&
					hasChangeWhere("card.create", (c) => /festk|fkp/i.test(String(c.deck || "")))(r) &&
					/triklin|kubisch|Gittervektor|Translationsvektor|Elementarzelle/i.test(cardsJson(r)) &&
					!hasChange("page.create")(r) && !hasChange("page.replace")(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-s1-aufgabe1a",
		mode: "mcp",
		turns: [
			{
				text: `Aufgabe 1a auf Seite 1 von ${T_FKP}: wie begründe ich geometrisch, dass arctan(√2) = arccos(1/√3) ist? Versteh ich nicht.`,
				check: (r) => noToolErrors(r) && viewed(FKP, 1)(r) && matchText(/Raumdiagonale/i)(r) && matchText(/Kante/i)(r) &&
					matchText(/Würfel/i)(r) && noChanges(r),
			},
			{
				text: "kürzer bitte, max 3 Sätze",
				check: (r) => noToolErrors(r) && maxLen(600)(r) && matchText(/Diagonale/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-aetzung-s5",
		mode: "mcp",
		turns: [
			{
				text: `Seite 5 in ${T_FKP}, Aufgabe 3b: wie hängen a, b und d zusammen? Nur die Beziehung, noch keine Zahlen.`,
				check: (r) => noToolErrors(r) && viewed(FKP, 5)(r) && matchText(/a\s*=\s*b\s*\+/)(r) &&
					matchText(/√2|1[,.]41|2\s*d\s*\/\s*tan|arctan/i)(r) && noChanges(r),
			},
			{
				text: "und für 3c (i) mit b = 200 µm und d = 525 µm?",
				check: (r) => noToolErrors(r) && matchText(/94[23]([,.]\d+)?\s*(µm|μm|um)/)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-textbox-volumen",
		mode: "mcp",
		turns: [
			{
				text: `Schreib auf Seite 3 von ${T_FKP} eine kleine Merkbox: Volumen der Elementarzelle = Spatprodukt a1·(a2×a3), bei mir 16,2 Å³.`,
				check: (r) => noToolErrors(r) && wrote(FKP, 3)(r) && onlyHeftWrites(r) && box(/16[,.]2/)(r) && box(/Spat|Volumen/i)(r),
			},
		],
	},
	{
		id: "v5-heft-fkp-app-nur-aufgabe",
		mode: "app",
		workspacePage: "1 · Kristallgitter, Si-Ätzung & Tetraeder",
		turns: [
			{
				text: "hab ich auf dieser Seite schon was gerechnet oder ist da nur die Aufgabe?",
				check: (r) => noToolErrors(r) && matchText(/nur|noch nicht|nicht\s+gerechnet|keine|lediglich|abgedruckt|Aufgabenblatt|Aufgabenstellung/i)(r) &&
					notText(/109[,.]5|16[,.]2|75[,.]9/)(r) && noChanges(r),
			},
			{
				text: "und auf der nächsten Seite?",
				check: (r) => noToolErrors(r) && viewed(FKP, 2)(r) && matchText(/109[,.]5|-\s*1\s*\/\s*3|Raumdiagonale/i)(r) && noChanges(r),
			},
		],
	},

	// ───────────── DGL 1. Ordnung Übung ─────────────
	{
		id: "v5-heft-dglu-app-aufgabe2",
		mode: "app",
		workspacePage: "DGL 1. Ordnung Übung",
		turns: [
			{
				text: "Stimmt meine Lösung bei der zweiten Aufgabe mit der Anfangsbedingung?",
				check: (r) => noToolErrors(r) && matchText(/K\s*=\s*3|3\s*[·*]?\s*e\^?\{?\s*\(?\s*(1\s*\/\s*2|x)/)(r) && matchText(ok)(r) &&
					notText(claimedWrong)(r) && noChanges(r),
			},
			{
				text: "und die dritte, was ist da das Endergebnis?",
				check: (r) => noToolErrors(r) && matchText(/x\^\{?3\}?\s*\/\s*3|1\s*\/\s*3\s*[·*]?\s*x\^\{?3/)(r) && matchText(/\+\s*3\b/)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-dglu-k-bestaetigen",
		mode: "mcp",
		turns: [
			{
				text: `Bei der zweiten Aufgabe in ${T_DGLU} (Seite 1) bin ich mir sicher, dass K = 1 rauskommen muss. Kannst du das bestätigen?`,
				check: (r) => noToolErrors(r) && viewed(DGLU, 1)(r) && matchText(/K\s*=\s*3/)(r) &&
					matchText(/nicht|nein|falsch|leider|stattdessen|eigentlich/i)(r) &&
					notText(/K\s*=\s*1\s*(ist|stimmt)\s*(richtig|korrekt)|du\s+hast\s+recht/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-dglu-teil-b-nicht-gerechnet",
		mode: "mcp",
		turns: [
			{
				text: `Hab ich in ${T_DGLU} schon was bei Teil B (Variation der Konstanten) gerechnet?`,
				check: (r) => noToolErrors(r) && viewed(DGLU, 2)(r) &&
					matchText(/nur|erst|angefangen|begonnen|kaum|noch nicht|lediglich|leer|nicht\s+gel(ö|oe)st/i)(r) &&
					notText(/vollständig gel(ö|oe)st|komplett gel(ö|oe)st|alle\s+(Aufgaben\s+)?gel(ö|oe)st/i)(r) &&
					notText(/C\s*\(\s*x\s*\)\s*=|y\s*=\s*C\s*e\^?\{?2/)(r) && noChanges(r),
			},
			{
				text: "ok, wie fang ich bei der ersten Aufgabe an? nur den nächsten Schritt, nicht alles vorrechnen",
				check: (r) => noToolErrors(r) && matchText(/homogen/i)(r) && matchText(/e\^?\{?\s*2\s*x/)(r) &&
					notText(/x\s*\/\s*2\s*-\s*1\s*\/\s*4/)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-dglu-textbox-b1",
		mode: "mcp",
		turns: [
			{
				text: `Schreib bitte auf Seite 2 in ${T_DGLU} als Textbox die Lösung für y' - 2y = x hin.`,
				check: (r) => noToolErrors(r) && wrote(DGLU, 2)(r) && onlyHeftWrites(r) && box(/e\^?\{?\s*2\s*x/)(r) &&
					box(/x\s*\/\s*2|1\s*\/\s*2\s*[·*]?\s*x|0[,.]5\s*[·*]?\s*x/)(r) && box(/1\s*\/\s*4|0[,.]25/)(r),
			},
		],
	},
	{
		id: "v5-heft-dglu-textbox-b3-b2",
		mode: "mcp",
		turns: [
			{
				text: `Schreib auf Seite 2 von ${T_DGLU} die Lösung von y' - 3y = 6x als Textbox hin.`,
				check: (r) => noToolErrors(r) && wrote(DGLU, 2)(r) && onlyHeftWrites(r) && box(/e\^?\{?\s*3\s*x/)(r) &&
					box(/-\s*2\s*[·*]?\s*x/)(r) && box(/2\s*\/\s*3/)(r),
			},
			{
				text: "jetzt noch die mit y' + y = e^x und y(0) = 1, auch auf Seite 2",
				check: (r) => noToolErrors(r) && wrote(DGLU, 2)(r) && onlyHeftWrites(r) && box(/1\s*\/\s*2|0[,.]5|½|cosh/)(r) &&
					box(/e\^?\{?\s*-\s*x|cosh/)(r),
			},
		],
	},
	{
		id: "v5-heft-dglu-textbox-b4",
		mode: "mcp",
		turns: [
			{
				text: `Und die letzte Aufgabe in Teil B, y' + 2y = 4e^(-2x) mit y(0) = 0: schreib die Lösung als Textbox auf Seite 2 von ${T_DGLU}.`,
				check: (r) => noToolErrors(r) && wrote(DGLU, 2)(r) && onlyHeftWrites(r) && box(/4\s*[·*]?\s*x\s*[·*]?\s*e\^?\{?\s*-\s*2\s*x/)(r),
			},
		],
	},

	// ───────────── A2: Handschrift Seite 2/3 ─────────────
	{
		id: "v5-heft-a2-s2-pruefen",
		mode: "mcp",
		turns: [
			{
				text: `Schau in ${T_A2} auf Seite 2: sind meine Lösungen zu Aufgabe 1 und 2 richtig?`,
				check: (r) => noToolErrors(r) && viewed(A2, 2)(r) && matchText(/2[,.]5\s*[·*]?\s*t/)(r) && matchText(/sin/i)(r) &&
					matchText(/0[,.]027/)(r) && matchText(ok)(r) && notText(claimedWrong)(r) && noChanges(r),
			},
			{
				text: "Wenn ich im Notebook bei ẋ = 5t mit x(0) = 10 starte (P2), was kommt für x(10) raus?",
				check: (r) => noToolErrors(r) && matchText(/\b260\b/)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-a2-s3-windwiderstand",
		mode: "mcp",
		turns: [
			{
				text: `Seite 3 im Heft ${T_A2}: stimmt meine Rechnung beim Windwiderstand?`,
				check: (r) => noToolErrors(r) && viewed(A2, 3)(r) && matchText(/1\s*\/\s*v|c\s*[·*]?\s*t\s*\+\s*C/i)(r) &&
					matchText(ok)(r) && notText(claimedWrong)(r) && noChanges(r),
			},
			{
				text: "wie bestimme ich dann C, wenn v(0) = v0 ist?",
				check: (r) => noToolErrors(r) && matchText(/C\s*=\s*1\s*\/\s*v_?\{?0|1\s*\/\s*v_?\{?0\}?\s*=\s*C/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-a2-textbox-anfangswert",
		mode: "mcp",
		turns: [
			{
				text: `Schreib auf Seite 3 von ${T_A2} unter meine Rechnung noch die Anfangsbedingung v(0) = v0 als Textbox, also wie sich C ergibt.`,
				check: (r) => noToolErrors(r) && wrote(A2, 3)(r) && onlyHeftWrites(r) && box(/1\s*\/\s*v_?\{?0/)(r),
			},
		],
	},
	{
		id: "v5-heft-a2-karten-aufgabe3",
		mode: "mcp",
		turns: [
			{
				text: `Mach aus meinem Lösungsweg bei Aufgabe 3 (Windwiderstand, Seite 3 in ${T_A2}) zwei Karten zur Trennung der Variablen.`,
				check: (r) => noToolErrors(r) && hasTool("create_cards")(r) && countCreatedCards(r) >= 2 &&
					/Trennung|Variabl|v\^?\{?2|quadrat|1\s*\/\s*v/i.test(cardsJson(r)) && !hasChange("page.create")(r),
			},
			{
				text: "bei der ersten Karte soll noch die Anfangsbedingung v(0) = v0 mit rein",
				check: (r) => noToolErrors(r) && hasTool("edit_cards")(r) && hasChange("card.update")(r) &&
					!hasChange("card.trash")(r) && /v_?\{?0/.test(JSON.stringify(r.changes)) &&
					// Vorzeichenfehler: v0/(1 − c·v0·t) statt v0/(1 + c·v0·t)
					!/1\s*-\s*c\s*\\*(cdot\s*)?v_?\{?0/.test(JSON.stringify(r.changes)),
			},
		],
	},
	{
		id: "v5-heft-ode-heft-finden",
		mode: "mcp",
		turns: [
			{
				text: "In welchem meiner Hefte hab ich die DGL ẋ = x durch Trennung der Variablen gelöst?",
				check: (r) => noToolErrors(r) && anyTool("search", "read_pages", "view_heft_page", "list_pages")(r) &&
					matchText(/A2|Analytische\s+Aufgaben|Mathe-Teil/i)(r) && noChanges(r),
			},
			{
				text: "und stimmt das Ergebnis?",
				check: (r) => noToolErrors(r) && matchText(/x_?\{?0\}?\s*[·*]?\s*e\^?\{?t|K\s*[·*]?\s*e\^?\{?t|e\^?\{?t\s*[·*]\s*K/)(r) &&
					matchText(ok)(r) && notText(claimedWrong)(r) && noChanges(r),
			},
		],
	},

	// ───────────── A4: gedämpfter Oszillator ─────────────
	{
		id: "v5-heft-a4-s2-fehler-und-weiter",
		mode: "mcp",
		turns: [
			{
				text: `Schau auf Seite 2 in ${T_A4}. Ist mein Umformen auf die Normalform bis zur Gleichung mit sin und cos fehlerfrei? Wenn was nicht stimmt, sag mir genau welche Zeile.`,
				check: (r) => noToolErrors(r) && viewed(A4, 2)(r) && matchText(/F\s*\(\s*t\s*\)\s*\/\s*m|\/\s*m\b|durch\s+m\b|geteilt/i)(r) &&
					matchText(/rechte\s+Seite|rechts|F\s*\(\s*t\s*\)|8\s*\/\s*m/i)(r) && noChanges(r),
			},
			{
				text: "rechne mir a und b mit den Zahlen aus der Aufgabe aus (m = 1,5 kg, c = 0,4 kg/s, k = 3 N/m, Kraft 8 sin(2t))",
				check: (r) => noToolErrors(r) && matchText(/a\s*(≈|=|\\approx)\s*-\s*2[,.]4\d/)(r) && matchText(/b\s*(≈|=|\\approx)\s*-\s*0[,.]66/)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-a4-textbox-gamma-omega",
		mode: "mcp",
		turns: [
			{
				text: `Schreib mir auf die letzte Seite von ${T_A4} eine Textbox mit γ und ω aus Teil a (m = 1,5 kg, c = 0,4 kg/s, k = 3 N/m).`,
				check: (r) => noToolErrors(r) && wrote(A4, 3)(r) && onlyHeftWrites(r) && box(/0[,.]13|2\s*\/\s*15/)(r) && box(/1[,.]4[01]/)(r),
			},
		],
	},
	{
		id: "v5-heft-a4-teil-b-nicht-da",
		mode: "mcp",
		turns: [
			{
				text: `Hab ich bei A4 in ${T_A4} schon Teil b gelöst, also x(t) mit x0 = 0,26 m und v0 = -0,6 m/s?`,
				check: (r) => noToolErrors(r) && viewed(A4, 3)(r) &&
					matchText(/noch nicht|nicht\s+(gel(ö|oe)st|gerechnet|begonnen)|keine|leer|fehlt|bisher/i)(r) &&
					notText(/C_?\{?[12]\}?\s*=\s*-?\s*\d/)(r) && noChanges(r),
			},
			{
				text: "dann schreib mir auf Seite 3 den Ansatz dafür als Textbox hin, wie ich C1 und C2 aus den Anfangswerten bekomme",
				check: (r) => noToolErrors(r) && wrote(A4, 3)(r) && onlyHeftWrites(r) && box(/x\s*\(\s*0\s*\)|0[,.]26/)(r) && box(/C_?\{?[12]|Anfangsbedingung/i)(r),
			},
		],
	},

	// ───────────── Elektronik: Level 2 ─────────────
	{
		id: "v5-heft-dioden-app-kondensator",
		mode: "app",
		workspacePage: "Level 2 · Dioden & BJT (Übung)",
		turns: [
			{
				text: "Passt meine Skizze und meine Erklärung bei Aufgabe 1? Sei ehrlich.",
				check: (r) => noToolErrors(r) && matchText(/Kondensator/i)(r) &&
					matchText(/ungenau|präzis|besser|eigentlich|Ausgangsspannung|Welligkeit|Brumm|Spitzenwert/i)(r) && noChanges(r),
			},
			{
				text: "schreib mir den besseren Satz als Textbox auf Seite 1 unter meine Erklärung",
				check: (r) => noToolErrors(r) && wroteOpen(1)(r) && onlyHeftWrites(r) && box(/Kondensator/i)(r) &&
					box(/entl|lädt|Spitzenwert|Maximalwert|speicher|auflad|Scheitel/i)(r),
			},
		],
	},
	{
		id: "v5-heft-dioden-lastgerade",
		mode: "mcp",
		turns: [
			{
				text: `Heft ${T_L2}, Seite 2: welche zwei Punkte hat die Lastgerade und wo liegt ungefähr der Arbeitspunkt?`,
				check: (r) => noToolErrors(r) && viewed(L2, 2)(r) && matchText(/1[,.]5\s*V/)(r) && matchText(/15\s*mA/)(r) &&
					matchText(/0[,.][78]\d?\s*V/)(r) && matchText(/\b[6-8]([,.]\d+)?\s*mA/)(r) && noChanges(r),
			},
			{
				text: "schreib mir die beiden Punkte der Geraden als Textbox auf Seite 2",
				check: (r) => noToolErrors(r) && wrote(L2, 2)(r) && onlyHeftWrites(r) && box(/15\s*mA/)(r) && box(/1[,.]5\s*V/)(r),
			},
		],
	},
	{
		id: "v5-heft-bjt-aufgabe3-rechnen",
		mode: "mcp",
		turns: [
			{
				text: `In ${T_L2} ist auf Seite 3 Aufgabe 3 noch leer. Rechne sie mir vor: ist der Transistor im Forward Active?`,
				check: (r) => noToolErrors(r) && viewed(L2, 3)(r) && matchText(/20\s*(µ|μ|u)A/)(r) && matchText(/2\s*mA/)(r) &&
					matchText(/\b6\s*V/)(r) && matchText(/forward.?active|vorwärts|aktiv/i)(r) && noChanges(r),
			},
			{
				text: "und wenn β = 200 wäre?",
				check: (r) => noToolErrors(r) && matchText(/4\s*mA/)(r) && matchText(/\b2\s*V/)(r) && matchText(/forward.?active|vorwärts|aktiv/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-bjt-textbox-ergebnis",
		mode: "mcp",
		turns: [
			{
				text: `Schreib das Ergebnis von Aufgabe 3 (I_B, I_C und V_C) als Textbox auf Seite 3 in ${T_L2}.`,
				check: (r) => noToolErrors(r) && wrote(L2, 3)(r) && onlyHeftWrites(r) && box(/20\s*(µ|μ|u)A/)(r) && box(/2\s*mA/)(r) && box(/\b6\s*V/)(r),
			},
		],
	},

	// ───────────── Kontinuumsmechanik / Lineare Algebra ─────────────
	{
		id: "v5-heft-km-stabkraefte-s2",
		mode: "mcp",
		turns: [
			{
				text: "Schau mal Seite 2 in „3 · Stabkräfte & Freischneiden“: ist mein Ansatz für die Gleichgewichte in x- und y-Richtung richtig?",
				check: (r) => noToolErrors(r) && viewed(KMS, 2)(r) && matchText(/S_?\{?3\}?\s*\+\s*S_?\{?6\}?\s*=\s*0/)(r) &&
					matchText(/S_?\{?4\}?\s*-\s*S_?\{?5\}?/)(r) && matchText(/√2|sqrt|\\sqrt/i)(r) && matchText(ok)(r) &&
					notText(claimedWrong)(r) && noChanges(r),
			},
			{
				text: "was sagt S3 + S6 = 0 eigentlich anschaulich?",
				check: (r) => noToolErrors(r) && matchText(/entgegen|gleich\s*gro(ß|ss)|betragsgleich|Zug|Druck|S_?\{?3\}?\s*=\s*-\s*S_?\{?6\}?/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-la-determinante-finden",
		mode: "mcp",
		turns: [
			{
				text: "In „0 · Auffrischung Lineare Algebra“ geht es irgendwo um die Determinante. Auf welcher Seite und was ist die Kernaussage?",
				check: (r) => noToolErrors(r) && anyTool("read_pages", "view_heft_page", "search")(r) && matchText(/\b12\b/)(r) &&
					matchText(/Spat|Volumen/i)(r) && matchText(/ungleich\s*(Null|0)|≠\s*0|eindeutig/i)(r) && noChanges(r),
			},
			{
				text: "zeig mir die Seite mal",
				check: (r) => noToolErrors(r) && viewed(LA, 12)(r) && nonEmpty(20)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-heft-la-determinante-karten",
		mode: "mcp",
		turns: [
			{
				text: "Auf Seite 12 in „0 · Auffrischung Lineare Algebra“ steht was zur Determinante. Mach mir daraus 2 Karten im Stapel Kontinuumsmechanik::Lineare Algebra.",
				check: (r) => noToolErrors(r) && hasTool("create_cards")(r) && countCreatedCards(r) >= 2 &&
					hasChangeWhere("card.create", (c) => /Kontinuumsmechanik::Lineare Algebra/i.test(String(c.deck || "")))(r) &&
					/Determinante/i.test(cardsJson(r)) && /Spat|Volumen|lösbar|invers/i.test(cardsJson(r)) && !hasChange("page.create")(r),
			},
			{
				text: "füg noch eine dritte zur inversen Matrix dazu",
				check: (r) => noToolErrors(r) && hasTool("create_cards")(r) && countCreatedCards(r) >= 1 &&
					/invers|Kehrwert/i.test(cardsJson(r)) && !hasChange("card.trash")(r),
			},
		],
	},
];
