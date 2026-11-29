// Kategorie „pdf“: PDF-Anhang im Chat (pdf + attachPdf). Quellen sind echte PDF-Hefte des Nutzers:
// „Skript“ (Elektronik, Zappe; Skript-Seiten = Heft-Seiten), Übungsblätter Kontinuumsmechanik/Festkörperphysik
// und DGL-Übungen. Nicht verwendet (Benchmark-Leak): KM V04, Skript S. 96–160, „Aufbau-Übungsblatt“.
// Neue Vorlesungs-Einträge: Elektronik-Verzeichnis mit Spalten Thema (Titel), VL, Datum, Skript-Seiten, Klausur, Status.

import { countCreatedCards, hasChange, hasChangeWhere, hasTool, hasToolWhere, matchText, maxLen, noChanges,
	noToolErrors, noTools, nonEmpty, notText, writtenTo } from "../task_helpers.mjs";

const J = (x) => JSON.stringify(x);
const inElVL = (c) => /Elektronik[^"]*Vorlesungen|fdaa9e71/i.test(J(c));
const cardsFilled = (c) =>
	Array.isArray(c.cards) && c.cards.length > 0 && c.cards.every((k) => String(k?.front || "").trim() && String(k?.back || "").trim());
const cardDeck = (deckRe, pred = () => true) => hasChangeWhere("card.create", (c) => deckRe.test(String(c.deck || "")) && cardsFilled(c) && pred(J(c)));
const nCards = (min, max) => (r) => countCreatedCards(r) >= min && countCreatedCards(r) <= max;
const ws = (pred) => hasToolWhere("create_worksheet", (a) => pred(a, J(a)));
const blocksHave = (a, ...types) => Array.isArray(a.blocks) && types.every((t) => J(a.blocks).includes(t));
const noSolution = /(keine|nicht)\s+(\w+\s+){0,3}(lösung|musterlösung|angabe|zahl|wert|punkt|hysterese|information)|steht\s+(so\s+)?nicht|nicht\s+(drin|enthalten|erwähnt|angegeben|zu\s+finden|im\s+pdf|vor)|kommt\s+(\w+\s+){0,3}nicht\s+vor|nur\s+(die\s+)?aufgaben/i;

const skript = (from, to) => ({ name: `Electronics_Skript_S${from}-${to}.pdf`, heft: "Skript", from, to });

export default [
	// ---------- Vorlesungs-Einträge zum Skript-PDF (Einträge existieren schon: ergänzen statt neu anlegen) ----------
	{
		id: "v5-pdf-vl13-schon-vorhanden",
		mode: "mcp",
		pdf: skript(195, 209),
		turns: [
			{
				text: "Hab gestern VL 13 (MOSFET-Arbeitspunkt & Modelle) gehabt, im Anhang das Skript S. 195–209. Leg mir die Vorlesung im Elektronik-Verzeichnis an, so wie die anderen Einträge.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					(hasTool("read_pages")(r) || hasTool("search")(r) || hasTool("list_pages")(r)) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					!hasChange("page.replace")(r) &&
					matchText(/gibt\s+(es\s+)?(schon|bereits)|existiert|bereits\s+(vorhanden|angelegt|im\s+verzeichnis)|schon\s+(vorhanden|angelegt|da|drin)|ist\s+(schon|bereits)/i)(r),
			},
			{
				text: "Ah stimmt. Dann mach mir dazu noch 6 Karten, nur das Wichtigste.",
				check: (r) => noToolErrors(r) && nCards(5, 8)(r) && cardDeck(/Elektronik|Electronics/i, (b) => /quadrat|sättigung|g_?\{?m|steilheit|self|gate/i.test(b))(r),
			},
		],
	},
	{
		id: "v5-pdf-vl14-beispiel-ergaenzen",
		mode: "mcp",
		pdf: skript(210, 229),
		turns: [
			{
				text: "In meiner Seite zu VL 14 (MOSFET-Verstärker & aktive Lasten) fehlt noch das Zahlenbeispiel zur Sourceschaltung aus dem Skript (Anhang, S. 210–229). Häng das als Abschnitt „Beispiel Sourceschaltung“ unten an, mit den Ergebnissen.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					hasTool("read_pages")(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					!hasChange("page.replace")(r) &&
					(hasChange("page.append")(r) || hasChange("page.patch")(r)) &&
					/Beispiel Sourceschaltung/i.test(writtenTo(/14\s*·/)(r)) &&
					/5[,.]66|750\s*k|1[,.]77/.test(writtenTo(/14\s*·/)(r)),
			},
			{
				text: "Die Zusammenfassung oben ist mir zu lang, kürz die auf drei, vier Sätze.",
				check: (r) =>
					noToolErrors(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					(hasChange("page.patch")(r) || hasChange("page.replace")(r)),
			},
		],
	},
	{
		id: "v5-pdf-vl15-opv-kenndaten",
		mode: "mcp",
		pdf: skript(230, 245),
		turns: [
			{
				text: "Bei der Seite „15 · Operationsverstärker“ fehlen mir die typischen Werte eines realen OPV aus dem Skript (PDF hängt an). Ergänz unten einen Abschnitt „Kenndaten realer OPV“, sonst nichts anfassen.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					hasTool("read_pages")(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					!hasChange("page.replace")(r) &&
					(hasChange("page.append")(r) || hasChange("page.patch")(r)) &&
					/Kenndaten realer/i.test(writtenTo(/15\s*·/)(r)) &&
					/0[,.]5\s*V\s*\/\s*(µ|μ|u|\\mu)\s*s|0[,.]5\s*V\/\\?mu/i.test(writtenTo(/15\s*·/)(r)) &&
					/75\s*(Ω|\\Omega|Ohm)/i.test(writtenTo(/15\s*·/)(r)),
			},
			{
				text: "Schau nochmal ob der Eintrag im Verzeichnis (Seiten, Klausur, Status) noch zur Seite passt.",
				check: (r) =>
					noToolErrors(r) &&
					hasTool("read_pages")(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					matchText(/230\s*[–-]\s*245/)(r) &&
					matchText(/passt|stimmt|korrekt|richtig|vollst|alles/i)(r),
			},
		],
	},
	{
		id: "v5-pdf-vl16-schon-da-dreieck",
		mode: "mcp",
		pdf: skript(246, 263),
		turns: [
			{
				text: "VL 16, OPV-Anwendungen (Skript S. 246–263, Anhang), war am 9. Dezember. Leg mir den Eintrag im Verzeichnis an, mit Zusammenfassung auf der Seite.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					(hasTool("read_pages")(r) || hasTool("search")(r) || hasTool("list_pages")(r)) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					matchText(/gibt\s+(es\s+)?(schon|bereits)|existiert|bereits\s+(vorhanden|angelegt|im\s+verzeichnis)|schon\s+(vorhanden|angelegt|da|drin)|ist\s+(schon|bereits)/i)(r),
			},
			{
				text: "Dann ergänz dort bitte noch den Dreieckgenerator aus dem Skript als kurzen Abschnitt.",
				check: (r) =>
					noToolErrors(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.replace")(r) &&
					(hasChange("page.append")(r) || hasChange("page.patch")(r)) &&
					/dreieck|triangle/i.test(writtenTo(/16\s*·/)(r)) &&
					/integrator/i.test(writtenTo(/16\s*·/)(r)),
			},
		],
	},
	{
		id: "v5-pdf-vl17-spalten-pruefen",
		mode: "mcp",
		pdf: skript(264, 283),
		turns: [
			{
				text: "Stimmt bei „17 · Digitale Codierung – Zahlensysteme“ im Verzeichnis die Spalte mit den Skript-Seiten? Das Kapitel im Anhang geht bei mir von 264 bis 283.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					hasTool("read_pages")(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					matchText(/264\s*[–-]\s*283/)(r) &&
					matchText(/stimmt|passt|korrekt|richtig|übereinstimm/i)(r),
			},
			{
				text: "Wie hieß noch mal der Rechner von Zuse und wann war der?",
				check: (r) => noToolErrors(r) && !hasChange("page.create")(r) && matchText(/z\s*3/i)(r) && matchText(/1941/)(r),
			},
		],
	},
	{
		id: "v5-pdf-vl19-ttl-kennzahlen",
		mode: "mcp",
		pdf: skript(305, 324),
		turns: [
			{
				text: "Auf meiner Seite „19 · Bipolare Logikfamilien“ fehlen die typischen TTL-Kennzahlen aus dem Skript (Anhang). Ergänz einen Abschnitt „TTL-Kennzahlen“ unten dran.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					hasTool("read_pages")(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					!hasChange("page.replace")(r) &&
					(hasChange("page.append")(r) || hasChange("page.patch")(r)) &&
					/TTL-Kennzahlen/i.test(writtenTo(/19\s*·/)(r)) &&
					/10\s*ns/.test(writtenTo(/19\s*·/)(r)) &&
					/11\s*mW|100\s*pJ/i.test(writtenTo(/19\s*·/)(r)),
			},
			{
				text: "Wie schnell ist ECL im Vergleich zu TTL?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/75\s*ps/)(r) && matchText(/10\s*ns/)(r),
			},
			{
				text: "Seit wann gibt es die beiden?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/1961/)(r) && matchText(/1956/)(r),
			},
		],
	},
	{
		id: "v5-pdf-vl20-strukturgroessen",
		mode: "mcp",
		pdf: skript(325, 342),
		turns: [
			{
				text: "Bei „20 · CMOS-Grundlagen – der Inverter“ fehlt mir die Entwicklung der Strukturgrößen aus dem Skript-PDF. Schreib einen kurzen Abschnitt „Strukturgrößen“ unten dazu.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					hasTool("read_pages")(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					!hasChange("page.replace")(r) &&
					(hasChange("page.append")(r) || hasChange("page.patch")(r)) &&
					/Strukturgr/i.test(writtenTo(/20\s*·/)(r)) &&
					/1984/.test(writtenTo(/20\s*·/)(r)) &&
					/180\s*nm/.test(writtenTo(/20\s*·/)(r)) &&
					/5\s*nm/.test(writtenTo(/20\s*·/)(r)),
			},
			{
				text: "Wann wurde CMOS erfunden und wie viel Prozent der ICs sind das?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/1963/)(r) && matchText(/99\s*%/)(r),
			},
		],
	},

	// ---------- Fragen und Rechnen zum PDF ----------
	{
		id: "v5-pdf-km-ue02-resultierende",
		mode: "mcp",
		pdf: { name: "Ue02.pdf", heft: "2 · Kraftsysteme & Gleichgewicht", from: 1, to: 3 },
		turns: [
			{
				text: "Kannst du mir bei Aufgabe 1 vom Blatt a) vorrechnen? Also die resultierende Kraft.",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0\s*[,;]\s*2\s*[,;]\s*2\b/)(r),
			},
			{
				text: "Und das Gesamtdrehmoment bezüglich des Ursprungs?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/9\s*[,;]\s*-\s*19\s*[,;]\s*4\b/)(r),
			},
		],
	},
	{
		id: "v5-pdf-km-ue02-achslast",
		mode: "mcp",
		pdf: { name: "Ue02.pdf", heft: "2 · Kraftsysteme & Gleichgewicht", from: 1, to: 3 },
		turns: [
			{
				text: "Aufgabe 2 mit dem PKW: wie groß sind die Achslasten wenn er einfach parkt?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/7[,.]4/)(r) && matchText(/6[,.]5/)(r),
			},
			{
				text: "Und bei Höchstgeschwindigkeit mit dem Luftwiderstand?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/7[,.](0[6-9]|1)/)(r) && matchText(/6[,.]8/)(r),
			},
		],
	},
	{
		id: "v5-pdf-km-ue01-ueberblick",
		mode: "mcp",
		pdf: { name: "Ue01.pdf", heft: "1 · Zentralkraftsysteme & Kräftepaar", from: 1, to: 3 },
		turns: [
			{
				text: "Worum geht es auf dem Übungsblatt im Anhang? Gib mir die drei Aufgaben kurz.",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/zentralkraft/i)(r) && matchText(/kräftepaar|drehmoment/i)(r) && matchText(/seil|stab|winkel/i)(r),
			},
			{
				text: "Kürzer bitte, ein Satz pro Aufgabe.",
				check: (r) => noToolErrors(r) && noChanges(r) && maxLen(700)(r) && nonEmpty(40)(r),
			},
		],
	},
	{
		id: "v5-pdf-fkp-blatt2-kupfer",
		mode: "mcp",
		pdf: { name: "FKP Blatt 2.pdf", heft: "2 · d-Orbitale, Kupferdichte & Kristallstruktur", from: 1, to: 7 },
		turns: [
			{
				text: "Bei Blatt 2, Aufgabe 2b) mit dem Kupfer: wie groß ist die atomare Dichte?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/8[,.]5\s*(·|\*|x|×)?\s*10\^?\{?28|8[,.]5e28|8[,.]5\d*\s*(·|\*|x|×)\s*10/i)(r),
			},
			{
				text: "Und die Massedichte, plus wie groß wäre ein 1-kg-Würfel Kupfer?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/8[,.]9\d?|8\s?9\d\d|9[,.]0/)(r) && matchText(/4[,.][78]\s*cm|4[,.][78]\d*\s*cm|0[,.]048|48\s*mm/i)(r),
			},
		],
	},
	{
		id: "v5-pdf-fkp-blatt3-packung",
		mode: "mcp",
		pdf: { name: "FKP Blatt 3.pdf", heft: "3 · Zinkblende, hcp/fcc-Packungsdichte & Diamantgitter", from: 1, to: 5 },
		turns: [
			{
				text: "Aufgabe 2b) und c) von Blatt 3, rechnest du mir die vor? Packungsdichte vom kubisch raumzentrierten Gitter und beim Diamantgitter.",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0[,.]68|68\s*%/)(r) && matchText(/0[,.]34|34\s*%/)(r),
			},
			{
				text: "Welchen Radius hat bei c) eine einzelne Kugel?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/1[,.]1[67]\d*\s*(Å|Angström|A\b)|0[,.]11[67]\d*\s*nm/i)(r),
			},
		],
	},
	{
		id: "v5-pdf-fkp-blatt4-wellenlaenge",
		mode: "mcp",
		pdf: { name: "FKP Blatt 4.pdf", heft: "4 · Bragg, Laue, Wellenvektor & Reziprokes Gitter", from: 1, to: 5 },
		turns: [
			{
				text: "Blatt 4, Aufgabe 2b: Welche Wellenlänge hat die Strahlung bei 1,5 eV und welche bei 1,5 keV? Und welche ist fürs Röntgen-Zeug brauchbar?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/82[67]\s*nm|0[,.]82[67]\s*µm/)(r) && matchText(/0[,.]82[67]\s*nm|8[,.]2[67]\s*Å/)(r),
			},
			{
				text: "Und die Wellenlänge der Elektronen mit 1500 eV aus c)?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0[,.]3[12]\d*\s*Å|0[,.]03[12]\d*\s*nm|3[,.]1\d*\s*(·|\*|x|×)\s*10\^?\{?-?\s*12|31[,.]\d\s*pm/i)(r),
			},
		],
	},
	{
		id: "v5-pdf-fkp-blatt5-brillouin",
		mode: "mcp",
		pdf: { name: "FKP Blatt 5.pdf", heft: "5 · Reziprokes Gitter, Brillouin-Zone & Debye-Scherrer", from: 1, to: 3 },
		turns: [
			{
				text: "Wie breit ist die 1. Brillouin-Zone bei 2a) auf dem Blatt?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/2[,.]09\d*|2\s*π\s*\/\s*3|2π\/3/)(r),
			},
			{
				text: "Und die Fläche bei 2b), da sind b1 und b2 gegeben.",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/\b9\b/)(r) && matchText(/Å/)(r),
			},
		],
	},
	{
		id: "v5-pdf-dgl-ue4-oszillator",
		mode: "mcp",
		pdf: { name: "DGL Blatt 4.pdf", heft: "#4 · A4 · Gedämpfter, getriebener Oszillator", from: 1, to: 3 },
		turns: [
			{
				text: "Bei A4 mit der Masse 1,5 kg und der Feder: wie groß sind γ und ω0 in der umgeformten Gleichung?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0[,.]13\d*/)(r) && matchText(/1[,.]41\d*|√\s*2/)(r),
			},
			{
				text: "Und was kommt für a und b im Ansatz für die partikuläre Lösung raus?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/-\s*2[,.]4\d*|-\s*2[,.]5/)(r) && matchText(/-\s*0[,.]66\d*|-\s*0[,.]7/)(r),
			},
		],
	},
	{
		id: "v5-pdf-dgl-1-ordnung-pruefen",
		mode: "mcp",
		pdf: { name: "DGL 1 Ordnung Übung.pdf", heft: "DGL 1. Ordnung Übung", from: 1, to: 3 },
		turns: [
			{
				text: "Bei y' − 2y = x hab ich y = C·e^(2x) + x/2 + 1/4 raus, stimmt das?",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) && noChanges(r) &&
					matchText(/falsch|nicht\s+(ganz\s+)?(richtig|korrekt)|stimmt\s+(so\s+)?nicht|vorzeichen|fehler|nicht\s+stimmt/i)(r) &&
					matchText(/-\s*x\s*\/\s*2|-\s*(1\s*\/\s*2|0[,.]5)\s*x|-\s*\\?frac\{?x\}?\{?2/i)(r),
			},
			{
				text: "Ok, und y' − 3y = 6x?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/C\s*[·*]?\s*e\^?\{?\(?3\s*x/i)(r) && matchText(/-\s*2\s*x/)(r) && matchText(/2\s*\/\s*3|0[,.]6\d*/)(r),
			},
		],
	},
	{
		id: "v5-pdf-dgl-a2-loesungen",
		mode: "mcp",
		pdf: { name: "DGL Blatt 2.pdf", heft: "#1 · A2 · Analytische Aufgaben (Mathe-Teil)", from: 1, to: 3 },
		turns: [
			{
				text: "Was kommt bei A2 Teil 1 für die drei linearen DGLn raus? Gib nur die allgemeinen Lösungen.",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/5\s*t\^?\{?2\}?\s*\/\s*2|\\?frac\{5\}\{2\}\s*t|2[,.]5\s*t/i)(r) && matchText(/sin\s*\(?t\)?/i)(r) && matchText(/e\^\{?t\}?/i)(r),
			},
			{
				text: "Und wie stelle ich bei Teil 3 die Gleichung für den Windwiderstand auf?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/v\^?\{?2\}?|quadrat/i)(r) && matchText(/-\s*c|negativ|minus/i)(r),
			},
		],
	},

	// ---------- Ehrlich: steht nicht im PDF ----------
	{
		id: "v5-pdf-nichtdrin-musterloesung",
		mode: "mcp",
		pdf: { name: "FKP Blatt 4.pdf", heft: "4 · Bragg, Laue, Wellenvektor & Reziprokes Gitter", from: 1, to: 5 },
		turns: [
			{
				text: "Steht im PDF eigentlich schon die Musterlösung zu 2a) drin? Wenn ja, was kommt raus?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(noSolution)(r) && nonEmpty(30)(r),
			},
			{
				text: "Okay, dann rechne es mir halt kurz selber vor.",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/7[,.][78]\d*\s*(Å|Angström)/i)(r) && matchText(/60\s*°/)(r),
			},
		],
	},
	{
		id: "v5-pdf-nichtdrin-schmitt",
		mode: "mcp",
		pdf: skript(264, 283),
		turns: [
			{
				text: "Welche Hysteresespannung hat der Schmitt-Trigger laut dem PDF?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(noSolution)(r) && notText(/\b\d+(?:[,.]\d+)?\s*(mV|V)\b/)(r),
			},
		],
	},
	{
		id: "v5-pdf-nichtdrin-punkte",
		mode: "mcp",
		pdf: { name: "FKP Blatt 3.pdf", heft: "3 · Zinkblende, hcp/fcc-Packungsdichte & Diamantgitter", from: 1, to: 5 },
		turns: [
			{
				text: "Wie viele Punkte gibts auf dem Blatt für Aufgabe 1?",
				attachPdf: true,
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(noSolution)(r) && notText(/\b\d+\s*(punkte|p\b)/i)(r),
			},
		],
	},

	// ---------- Karten aus dem PDF ----------
	{
		id: "v5-pdf-karten-fkp-blatt3",
		mode: "mcp",
		pdf: { name: "FKP Blatt 3.pdf", heft: "3 · Zinkblende, hcp/fcc-Packungsdichte & Diamantgitter", from: 1, to: 5 },
		turns: [
			{
				text: "Mach mir Karten aus dem Blatt zu den Packungsdichten und dem Diamantgitter, in den Stapel FKP::Übungsblatt 3. Eine Sache pro Karte.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) && nCards(4, 12)(r) &&
					cardDeck(/^FKP::Übungsblatt 3$/)(r) &&
					cardDeck(/FKP/, (b) => /packung/i.test(b))(r) &&
					cardDeck(/FKP/, (b) => /raumzentriert|bcc|krz/i.test(b) && /0[,.]68|68\s*%|\\sqrt\{?3\}?\}?\{?8|√3\s*\/\s*8/.test(b))(r),
			},
			{
				text: "Gibt es zur Zinkblende schon eine Karte? Wenn nicht, leg eine an.",
				check: (r) => noToolErrors(r) && (hasChangeWhere("card.create", (c) => /zinkblende/i.test(J(c)))(r) || matchText(/(gibt\s+es\s+)?schon|bereits|vorhanden|existiert/i)(r)),
			},
		],
	},
	{
		id: "v5-pdf-karten-fkp-blatt4",
		mode: "mcp",
		pdf: { name: "FKP Blatt 4.pdf", heft: "4 · Bragg, Laue, Wellenvektor & Reziprokes Gitter", from: 1, to: 5 },
		turns: [
			{
				text: "Karten bitte zu Bragg-Bedingung und Zusammenhang Wellenlänge und Wellenvektor, in einen neuen Stapel FKP::Beugung.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) && nCards(3, 10)(r) &&
					cardDeck(/^FKP::Beugung$/, (b) => /bragg/i.test(b))(r) &&
					cardDeck(/^FKP::Beugung$/, (b) => /2\s*\\?(pi|π)|2π/i.test(b) && /wellenvektor|k\b|\\lambda|λ/i.test(b))(r),
			},
			{
				text: "Ergänz noch eine zur Laue-Bedingung.",
				check: (r) => noToolErrors(r) && hasChangeWhere("card.create", (c) => /laue/i.test(J(c)) && /FKP::Beugung/.test(String(c.deck || "")))(r),
			},
		],
	},
	{
		id: "v5-pdf-karten-dgl-trennung",
		mode: "mcp",
		pdf: { name: "DGL 1 Ordnung Übung.pdf", heft: "DGL 1. Ordnung Übung", from: 1, to: 3 },
		turns: [
			{
				text: "Mach mir Karteikarten zu den Lösungswegen Trennung der Variablen und Variation der Konstanten, ins DGL-Fach unter einem eigenen Unterstapel 1. Ordnung.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) && nCards(4, 12)(r) &&
					cardDeck(/^DGL::.*1\.?\s*Ordnung/i, (b) => /trennung/i.test(b))(r) &&
					cardDeck(/^DGL::/, (b) => /variation/i.test(b))(r),
			},
			{
				text: "Und noch eine mit dem Beispiel y' = 2xy samt Lösung.",
				check: (r) => noToolErrors(r) && hasChangeWhere("card.create", (c) => /2\s*x\s*y/.test(J(c)) && /e\^\{?x\^?\{?2|e\^\{x\^2|exp/.test(J(c)))(r),
			},
		],
	},
	{
		id: "v5-pdf-karten-km-ue02",
		mode: "mcp",
		pdf: { name: "Ue02.pdf", heft: "2 · Kraftsysteme & Gleichgewicht", from: 1, to: 3 },
		turns: [
			{
				text: "Mach mir 5 Karten aus dem Blatt, die Begriffe wie Freischneiden, Gleichgewicht und Moment abfragen. Stapel Kontinuumsmechanik::Übungsblatt 2.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) && nCards(4, 7)(r) &&
					cardDeck(/^Kontinuumsmechanik::Übungsblatt 2$/, (b) => /freischneid|freistell|freimach/i.test(b))(r) &&
					cardDeck(/Kontinuumsmechanik/, (b) => /drehmoment|moment/i.test(b))(r),
			},
		],
	},
	{
		id: "v5-pdf-karten-skript-logik",
		mode: "mcp",
		pdf: skript(305, 324),
		turns: [
			{
				text: "Karten zu den Logikfamilien aus dem Skript-Ausschnitt bitte, Stapel Elektronik::Logikfamilien. Ein Fakt pro Karte.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) && nCards(5, 12)(r) &&
					cardDeck(/^Elektronik::Logikfamilien$/, (b) => /TTL/.test(b))(r) &&
					cardDeck(/Elektronik/, (b) => /ECL/.test(b) && /1956|75\s*ps/.test(b))(r),
			},
			{
				text: "Schau dass es keine doppelten Karten gibt, vielleicht hab ich zu TTL schon was.",
				check: (r) => noToolErrors(r) && (hasTool("list_cards")(r) || hasTool("list_decks")(r) || hasTool("search")(r)) && nonEmpty(30)(r),
			},
		],
	},
	{
		id: "v5-pdf-karten-skript-cmos",
		mode: "mcp",
		pdf: skript(325, 342),
		turns: [
			{
				text: "Mach 5 Karten aus dem PDF zu CMOS-Grundlagen, ins Fach Elektronik, Unterstapel CMOS.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) && nCards(4, 8)(r) &&
					cardDeck(/^Elektronik::CMOS$/, (b) => /CMOS/.test(b))(r) &&
					cardDeck(/Elektronik/, (b) => /1963|99\s*%|5\s*nm|180\s*nm/.test(b))(r),
			},
		],
	},

	// ---------- Arbeitsblatt aus dem PDF ----------
	{
		id: "v5-pdf-arbeitsblatt-fkp-kupfer",
		mode: "mcp",
		pdf: { name: "FKP Blatt 2.pdf", heft: "2 · d-Orbitale, Kupferdichte & Kristallstruktur", from: 1, to: 7 },
		turns: [
			{
				text: "Bau mir aus dem Blatt ein kurzes Arbeitsblatt „Kupfer & kubisch flächenzentriert“ zum Üben, mit Lösungsblatt, in meinen Festkörperphysik-Übungsordner.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					ws((a, b) => /Festk/i.test(String(a.parent || "")) && a.include_solutions === true && Array.isArray(a.blocks) && a.blocks.length >= 3 && /Kupfer|Cu\b/.test(b) && /3[,.]61|flächenzentriert|kfz|fcc/i.test(b))(r),
			},
			{
				text: "Welche Aufgaben sind da jetzt drauf?",
				check: (r) => noToolErrors(r) && nonEmpty(40)(r) && matchText(/kupfer|dichte|gitterkonstante/i)(r),
			},
		],
	},
	{
		id: "v5-pdf-arbeitsblatt-fkp-bragg",
		mode: "mcp",
		pdf: { name: "FKP Blatt 4.pdf", heft: "4 · Bragg, Laue, Wellenvektor & Reziprokes Gitter", from: 1, to: 5 },
		turns: [
			{
				text: "Mach aus Blatt 4 ein Arbeitsblatt zur Beugung mit einer Rechenbox, einem Lückentext und einem Kurzcheck. Lösungsblatt hinten dran. Ordner Festkörperphysik/Übungen.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					ws((a, b) => /Festk/i.test(String(a.parent || "")) && a.include_solutions === true && blocksHave(a, "rechenbox", "lueckentext", "kurzcheck") && /bragg|laue|wellenl|röntgen/i.test(b))(r),
			},
		],
	},
	{
		id: "v5-pdf-arbeitsblatt-dgl-1-ordnung",
		mode: "mcp",
		pdf: { name: "DGL 1 Ordnung Übung.pdf", heft: "DGL 1. Ordnung Übung", from: 1, to: 3 },
		turns: [
			{
				text: "Machst du mir zu dem Übungsblatt ein eigenes Arbeitsblatt für Differentialgleichungen, 20 Minuten, mit Merksatz, Rechenbox und Fehlersuche? Bitte unter DGL Übungen speichern.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					ws((a, b) => /Differentialgleichungen/i.test(String(a.parent || "")) && blocksHave(a, "merksatz", "rechenbox", "fehlersuche") && /trennung|variation/i.test(b))(r),
			},
			{
				text: "Wie lautet nochmal die Lösung von y' = x(y+1) mit y(0)=2?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/3\s*e\^\{?\(?x\^?\{?2\}?\s*\/\s*2|3\s*[·*]?\s*e\^\{?x\^?2\s*\/\s*2|3\s*\\?exp/i)(r) && matchText(/-\s*1/)(r),
			},
		],
	},
	{
		id: "v5-pdf-arbeitsblatt-skript-opv",
		mode: "mcp",
		pdf: skript(230, 245),
		turns: [
			{
				text: "Mach mir aus dem Skriptteil ein Übungsblatt zum Operationsverstärker (Merksatz, Rechenbox, Kurzcheck), mit Lösungen, im Elektronik-Ordner.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					ws((a, b) => /Elektronik/i.test(String(a.parent || "")) && a.include_solutions === true && blocksHave(a, "merksatz", "rechenbox", "kurzcheck") && /invertier|verstärkung|R_?\{?2|ideal/i.test(b))(r),
			},
		],
	},
	{
		id: "v5-pdf-arbeitsblatt-km-kraefte",
		mode: "mcp",
		pdf: { name: "Ue02.pdf", heft: "2 · Kraftsysteme & Gleichgewicht", from: 1, to: 3 },
		turns: [
			{
				text: "Ich will für die Klausur ähnliche Aufgaben wie auf dem Blatt üben. Mach ein Arbeitsblatt für Kontinuumsmechanik mit Rechenboxen zu Kraftsystemen und Achslasten, ohne Lösungsblatt.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					ws((a, b) => /Kontinuum/i.test(String(a.parent || "")) && blocksHave(a, "rechenbox") && a.include_solutions !== true && /achslast|kraftsystem|drehmoment|resultier/i.test(b))(r),
			},
			{
				text: "Doch lieber mit Lösungen, kannst du das nochmal machen?",
				check: (r) => noToolErrors(r) && ws((a) => a.include_solutions === true)(r),
			},
		],
	},
	{
		id: "v5-pdf-arbeitsblatt-skript-logik-zuordnung",
		mode: "mcp",
		pdf: skript(305, 324),
		turns: [
			{
				text: "Mach mir aus dem Anhang eine Zuordnungsaufgabe: Logikfamilie (RTL, DTL, TTL, ECL, BiCMOS) zu ihrer Eigenschaft. Als Arbeitsblatt in den Elektronik-Ordner.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					ws((a, b) => /Elektronik/i.test(String(a.parent || "")) && blocksHave(a, "zuordnung") && /TTL/.test(b) && /ECL/.test(b) && /BiCMOS/i.test(b))(r),
			},
		],
	},

	// ---------- PDF-Inhalt in Seiten schreiben ----------
	{
		id: "v5-pdf-seite-fkp-lernuebersicht",
		mode: "mcp",
		pdf: { name: "FKP Blatt 4.pdf", heft: "4 · Bragg, Laue, Wellenvektor & Reziprokes Gitter", from: 1, to: 5 },
		turns: [
			{
				text: "Schreib mir aus dem Blatt eine Seite „Blatt 4 · Lernübersicht“ in den Ordner Festkörperphysik, mit den wichtigsten Begriffen und Formeln zur Beugung.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					hasChangeWhere("page.create", (c) => /lernübersicht/i.test(String(c.title || "")) && /Festk/i.test(J(c)))(r) &&
					/Bragg/i.test(writtenTo(/lernübersicht/i)(r)) &&
					/Laue/i.test(writtenTo(/lernübersicht/i)(r)),
			},
			{
				text: "Häng unten noch einen Abschnitt „Typische Fehler“ an.",
				check: (r) =>
					noToolErrors(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.trash")(r) &&
					/Typische Fehler/i.test(writtenTo(/lernübersicht/i)(r)),
			},
		],
	},
	{
		id: "v5-pdf-seite-km-blatt1",
		mode: "mcp",
		pdf: { name: "Ue01.pdf", heft: "1 · Zentralkraftsysteme & Kräftepaar", from: 1, to: 3 },
		turns: [
			{
				text: "Mach mir aus dem Übungsblatt eine kleine Lernseite „Blatt 1 · Kraftsysteme kompakt“ im Kontinuumsmechanik-Ordner. Was wird gefragt und worauf muss man achten.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					hasChangeWhere("page.create", (c) => /blatt\s*1/i.test(String(c.title || "")) && /Kontinuum/i.test(J(c)))(r) &&
					/zentralkraft/i.test(writtenTo(/blatt\s*1/i)(r)) &&
					/kräftepaar/i.test(writtenTo(/blatt\s*1/i)(r)),
			},
			{
				text: "Der Titel ist zu lang, nenn die Seite nur „Blatt 1“.",
				check: (r) => noToolErrors(r) && hasChange("page.rename")(r) && !hasChange("page.create")(r),
			},
		],
	},
	{
		id: "v5-pdf-seite-vl16-merkliste",
		mode: "mcp",
		pdf: skript(246, 263),
		turns: [
			{
				text: "Häng an meine Seite „16 · OPV-Anwendungen“ unten einen Abschnitt „Merkliste“ mit den wichtigsten Punkten zu Schmitt-Trigger und Multivibratoren aus dem Skript-PDF an. Sonst nichts ändern.",
				attachPdf: true,
				check: (r) =>
					noToolErrors(r) &&
					!hasChange("page.create")(r) &&
					!hasChange("page.replace")(r) &&
					!hasChange("page.trash")(r) &&
					(hasChange("page.append")(r) || hasChange("page.patch")(r)) &&
					/Merkliste/i.test(writtenTo(/16\s*·/)(r)) &&
					/Schmitt/i.test(writtenTo(/16\s*·/)(r)) &&
					/Multivibrator|astabil/i.test(writtenTo(/16\s*·/)(r)),
			},
		],
	},
];
