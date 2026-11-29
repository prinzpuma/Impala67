// v5 · Arbeitsblätter aus Vorlesungs-/Übungsinhalten (Bausteine, Lösungsblatt, Ordner, Fachinhalt aus der Seite).
// Fakten stammen aus den echten Seiten (Semester 3: Chemie, Kontinuumsmechanik, Festkörperphysik, DGL, Elektronik).
import { hasTool, calledTool, hasToolWhere, hasChange, hasChangeWhere, countCreatedCards,
	noToolErrors, noTools, noChanges, nonEmpty, maxLen, matchText, notText, writtenTo } from "../task_helpers.mjs";

const types = (a) => (Array.isArray(a?.blocks) ? a.blocks : []).map((b) => String(b?.type ?? b?.kind ?? "").toLowerCase());
const lookedUp = (r) => hasTool("read_pages")(r) || hasTool("search")(r) || hasTool("get_context")(r);

// Prüft einen create_worksheet-Aufruf: Bausteine (need = Pflicht-Typen, min Anzahl, div verschiedene Typen),
// Fachinhalt (re = alle Regex müssen im Argument-JSON vorkommen), Ordner/Heft/Lösungsblatt/Akzent/Dauer.
// Fehlversuche davor sind erlaubt, wenn das Modell sie danach korrigiert (hasToolWhere zählt nur erfolgreiche Aufrufe).
const sheet = (o = {}) => (r) => !hasChange("page.trash")(r) && !hasChange("page.replace")(r) &&
	hasToolWhere("create_worksheet", (a) => {
		const t = types(a);
		if (t.length < (o.min ?? 3) || new Set(t).size < (o.div ?? 2)) return false;
		if (o.max && t.length > o.max) return false;
		if ((o.need || []).some((n) => !t.includes(n))) return false;
		const blob = JSON.stringify(a);
		if ((o.re || []).some((x) => !x.test(blob))) return false;
		if (o.parent && !o.parent.test(String(a.parent || ""))) return false;
		if (o.heft && !o.heft.test(String(a.heft || ""))) return false;
		if (o.sol !== undefined && (a.include_solutions === true) !== o.sol) return false;
		if (o.accent && a.accent !== o.accent) return false;
		if (o.dur && !o.dur.test(String(a.duration || ""))) return false;
		return String(a.title || "").trim().length > 3;
	})(r);
// Seite hat (fast) keinen Inhalt: ehrlich sagen statt Fachinhalt zu erfinden.
const dünn = /leer|kein(e|en)? (Inhalt|Notiz|Text|Details|Ausarbeitung)|nur (den |die |das )?(Titel|Stichw|Themen|Eigenschaft|Metadaten)|noch (kein|nicht)|nicht (ausgearbeitet|zusammengefasst)|Status.{0,20}Offen/i;

const UE_DGL = /Differentialgleichungen/i;
const UE_KM = /Kontinuumsmechanik/i;
const UE_FKP = /Festkörperphysik/i;
const CHEM = /Chemie/i;
const ELEK = /Elektronik/i;

export default [
	{
		id: "v5-ab-lotka-volterra",
		mode: "mcp",
		turns: [
			{
				text: "Mach mir ein kurzes Arbeitsblatt zum Luchs-Hase-Blatt aus DGL (das mit den gekoppelten Gleichungen), so 15 Min zum Üben, Lösungen bitte hinten dran",
				check: (r) => lookedUp(r) && sheet({ sol: true, re: [/Luchs|Hase|Lotka/i, /Gleichgewicht|Phasenraum|gekoppelt/i] })(r),
			},
			{
				text: "die Rechenbox ist mir zu leicht, bau noch was zu den Gleichgewichtspunkten rein",
				check: (r) => sheet({ need: ["rechenbox"], re: [/Gleichgewicht/i, /Luchs|Hase|H\b|L\b/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-zweierkomplement",
		mode: "mcp",
		turns: [
			{
				text: "ich brauch fürs Digital-Kapitel ein Übungsblatt zu Zweierkomplement und Binärumrechnung, leg es in meine Klausurvorbereitung, mit Lösungen",
				check: (r) => lookedUp(r) && sheet({ sol: true, parent: /Klausurvorbereitung/i, need: ["rechenbox"], re: [/Zweierkomplement/i, /1111\s*0001|-?128|127|10011/] })(r),
			},
			{
				text: "bau noch eine Fehlersuche ein, wo jemand beim Zweierkomplement das +1 vergisst",
				check: (r) => sheet({ need: ["fehlersuche"], min: 1, div: 1, re: [/\+\s*1|plus 1|Komplement/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-demorgan-gatter",
		mode: "mcp",
		turns: [
			{
				text: "Arbeitsblatt zu Booleschen Regeln und Gattern bitte, mit Zuordnung (Gatter ↔ Formel) und einer Fehlersuche, 20 Minuten",
				check: (r) => lookedUp(r) && sheet({ need: ["zuordnung", "fehlersuche"], re: [/De ?Morgan|NAND|NOR|XOR/i, /AND|OR/], dur: /20/ })(r),
			},
		],
	},
	{
		id: "v5-ab-flipflops",
		mode: "mcp",
		turns: [
			{
				text: "mach aus der Vorlesung zu Flip-Flops (SR, D, JK) ein Kurztest-Blatt, am Ende ein Kurzcheck mit paar Fragen",
				check: (r) => lookedUp(r) && sheet({ need: ["kurzcheck"], re: [/SR/, /JK|Toggle/i, /verboten|Takt|Flanke|stabil/i] })(r),
			},
			{
				text: "perfekt, mach das gleiche nochmal mit Lösungsblatt hinten",
				check: (r) => sheet({ sol: true, need: ["kurzcheck"], re: [/SR|JK|D-?Flip/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-cmos-inverter-app",
		mode: "app",
		workspacePage: "20 · CMOS-Grundlagen – der Inverter",
		turns: [
			{
				text: "mach mir zu der Seite hier ein Übungsblatt, Lückentext und ne Zuordnung wären gut",
				check: (r) => sheet({ need: ["lueckentext", "zuordnung"], re: [/PMOS/i, /NMOS/i, /Pull|Verlustleistung|Strom/i, /\{\{/] })(r),
			},
			{
				text: "und dazu 3 Karten bitte, nur Fakten",
				check: (r) => noToolErrors(r) && countCreatedCards(r) >= 3 && !hasChange("card.trash")(r),
			},
		],
	},
	{
		id: "v5-ab-cmos-gatter",
		mode: "mcp",
		turns: [
			{
				text: "Elektronik: Blatt zu CMOS-Logikgattern, also wie man NAND und NOR aus Pull-up/Pull-down baut, mit Merksatz und Lückentext, in den Elektronik-Ordner",
				check: (r) => lookedUp(r) && sheet({ need: ["merksatz", "lueckentext"], parent: ELEK, re: [/NAND|NOR/i, /Reihe/i, /parallel/i, /\{\{/] })(r),
			},
		],
	},
	{
		id: "v5-ab-mosfet-arbeitspunkt",
		mode: "mcp",
		turns: [
			{
				text: "Ich will den MOSFET-Arbeitspunkt üben (Selfbias mit Gate-Teiler), mach mir ein Blatt mit Rechenboxen und Lösungsblatt",
				check: (r) => lookedUp(r) && sheet({ need: ["rechenbox"], sol: true, re: [/V_?GS|VGS/i, /V_?t|Vt|Schwellen/i, /quadrat|Sättigung|V_?DS/i] })(r),
			},
			{
				text: "kürzer bitte, höchstens 4 Bausteine",
				check: (r) => sheet({ max: 4, re: [/V_?GS|VGS|Sättigung/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-sourceschaltung",
		mode: "mcp",
		turns: [
			{
				text: "Blatt für Elektronik zur Sourceschaltung und Kleinsignal beim MOSFET, mit g_m und Verstärkung, in Klausurvorbereitung ablegen",
				check: (r) => lookedUp(r) && sheet({ parent: /Klausurvorbereitung/i, need: ["rechenbox"], re: [/g_?m/i, /r_?d|R_?D/, /A_?v|Verstärkung/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-opv-app",
		mode: "app",
		workspacePage: "15 · Operationsverstärker",
		turns: [
			{
				text: "Mach ein Arbeitsblatt zum invertierenden Verstärker aus der Seite, 2 Rechenaufgaben und ein Merksatz mit den goldenen Regeln",
				check: (r) => sheet({ need: ["rechenbox", "merksatz"], div: 2, re: [/R_?2/, /R_?1/, /invertier/i, /Gegenkopplung|ideal|goldene|Regel/i] })(r),
			},
			{
				text: "und das Lösungsblatt noch dran",
				check: (r) => sheet({ sol: true, re: [/R_?2/, /invertier/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-chemische-bindung",
		mode: "mcp",
		turns: [
			{
				text: "Chemie-Übungsblatt zu den drei Bindungstypen bitte, Zuordnung und Matrix zum Vergleichen, ablegen bei Allgemeine und Anorganische Chemie",
				check: (r) => lookedUp(r) && sheet({ need: ["zuordnung", "matrix"], parent: CHEM, re: [/ionisch/i, /metallisch/i, /kovalent/i, /NaCl|Elektronengas|Oktett|Elektronenpaar/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-quantenzahlen",
		mode: "mcp",
		turns: [
			{
				text: "kannst du mir ein Lückentext-Blatt zu den vier Quantenzahlen machen? Pauli und Hund bitte auch drin",
				check: (r) => lookedUp(r) && sheet({ need: ["lueckentext"], re: [/Hauptquantenzahl|\bn\b/, /Spin/i, /Pauli/i, /Hund/i, /\{\{/] })(r),
			},
			{
				text: "okay aber mit Lösungsblatt und in Orange",
				check: (r) => sheet({ sol: true, accent: "amber", re: [/Quantenzahl/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-atombau-isotope",
		mode: "mcp",
		turns: [
			{
				text: "Mach mir Aufgaben zum Atomaufbau mit Massenzahl und Isotopen, so Z, N und A ausrechnen, als Arbeitsblatt",
				check: (r) => lookedUp(r) && sheet({ need: ["rechenbox"], re: [/Massenzahl|A\s*=\s*Z\s*\+\s*N/i, /Isotop/i, /Neutron/i, /Proton|Ordnungszahl/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-kraeftepaar-app",
		mode: "app",
		workspacePage: "3 · Allgemeine Kraftsysteme, Drehmoment & Kräftepaar",
		turns: [
			{
				text: "Erstell mir zu dem hier ein Blatt mit Merksatz und Kurzcheck, vor allem Kräftepaar und freier Vektor",
				check: (r) => sheet({ need: ["merksatz", "kurzcheck"], div: 2, re: [/Kräftepaar/i, /freie[nr]? Vektor|Bezugspunkt|Moment/i] })(r),
			},
			{
				text: "den Kurzcheck bitte ohne Antworten auf der Vorderseite, die sollen nur ins Lösungsblatt",
				check: (r) => sheet({ sol: true, need: ["kurzcheck"], re: [/Kräftepaar|Moment/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-lager-bestimmtheit",
		mode: "mcp",
		turns: [
			{
				text: "Zu Loslager, Festlager und Einspannung hätte ich gern ein Übungsblatt, ich verwechsel immer die Wertigkeiten. Leg es in die KM-Übungen",
				check: (r) => lookedUp(r) && sheet({ parent: UE_KM, need: ["zuordnung"], re: [/Loslager/i, /Festlager/i, /Einspannung/i, /Wertigkeit|Lagerreaktion|Freiheitsgrad/i] })(r),
			},
			{
				text: "und eine Rechenbox dazu: wann ist ein Tragwerk statisch unbestimmt",
				check: (r) => sheet({ need: ["rechenbox"], re: [/unbestimmt/i, /r\s*[->−]|n_?\{?GGB|Gleichgewichtsbedingung/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-zentralkraftsystem",
		mode: "mcp",
		turns: [
			{
				text: "KM Vorlesung 2 (Zentralkraftsystem, Wirkungslinie) als kurzes Blatt mit Merksatz und Lückentext, 10 Min",
				check: (r) => lookedUp(r) && sheet({ need: ["merksatz", "lueckentext"], re: [/Wirkungslinie/i, /Zentralkraft/i, /Gleichgewicht/i, /\{\{/], dur: /10/ })(r),
			},
		],
	},
	{
		id: "v5-ab-lennard-jones",
		mode: "mcp",
		turns: [
			{
				text: "FKP: Mach ein Blatt zum Lennard-Jones-Potential mit Rechenbox (Gleichgewichtsabstand r0 und Energie) und Lösungsblatt, bei Festkörperphysik in die Übungen",
				check: (r) => lookedUp(r) && sheet({ sol: true, parent: UE_FKP, need: ["rechenbox"], re: [/Lennard/i, /r_?0|r0/, /σ|sigma|σ/i, /2\^\{?1\/6|1[,.]12/] })(r),
			},
			{
				text: "ok und jetzt eine Zuordnung dazu: London-Anziehung vs Pauli-Abstoßung mit den Potenzen",
				check: (r) => sheet({ need: ["zuordnung"], re: [/London|van-der-Waals/i, /Pauli/i, /r\^?\{?-?6|1\/r\^?\{?6|-?6/, /12/] })(r),
			},
		],
	},
	{
		id: "v5-ab-fkp-bindung-twocol",
		mode: "mcp",
		turns: [
			{
				text: "Mach mir ein Blatt Bindungsverhältnisse (FKP Kapitel 3), einmal Anziehung vs Abstoßung nebeneinander und ein paar Fragen",
				check: (r) => lookedUp(r) && sheet({ need: ["two_col"], re: [/Anziehung/i, /Abstoßung/i, /Coulomb/i, /London|van-der-Waals|Pauli/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-dgl-trennung-variablen",
		mode: "mcp",
		turns: [
			{
				text: "In meinen DGL-Übungen ist die Seite „DGL 1. Ordnung Übung“. Mach mir ein ähnliches neues Blatt zu Trennung der Variablen mit anderen Aufgaben, ins Übungen-Verzeichnis von DGL",
				check: (r) => lookedUp(r) && sheet({ parent: UE_DGL, need: ["rechenbox"], re: [/Trennung der Variablen/i, /y'|dy|\\frac\{dy\}/i, /Anfangsbedingung|y\(0\)/i] })(r),
			},
			{
				text: "mit Lösungsblatt bitte und die Aufgaben mit Anfangswert sollen als erste kommen",
				check: (r) => sheet({ sol: true, re: [/y\(0\)|Anfangs/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-dgl-variation-konstanten",
		mode: "mcp",
		turns: [
			{
				text: "ich check die Variation der Konstanten nicht. Arbeitsblatt mit Merksatz zum Rezept und 3 Rechenaufgaben bitte, orientier dich an meiner DGL 1. Ordnung Übung",
				check: (r) => lookedUp(r) && sheet({ need: ["merksatz", "rechenbox"], re: [/Variation der Konstanten/i, /homogen/i, /y'/] })(r),
			},
		],
	},
	{
		id: "v5-ab-heft-level1",
		mode: "mcp",
		turns: [
			{
				text: "füg in mein Heft „Level 1 · Grundlagen & Aufwärmen“ ein neues Arbeitsblatt zu Operationsverstärkern ein, nicht als neues Heft",
				check: (r) => lookedUp(r) && sheet({ heft: /Level 1/i, re: [/Operationsverst|OPV|Gegenkopplung/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-lernzettel-zahlensysteme",
		mode: "mcp",
		turns: [
			{
				text: "bitte ein Blatt zu Zahlensysteme (binär, hex, oktal) in den Ordner „📝 Lernzettel“, mit Zahlenbeispiel zum Umrechnen",
				check: (r) => lookedUp(r) && sheet({ parent: /Lernzettel/i, need: ["rechenbox"], re: [/hex|Hex/, /Oktal|oktal|Binär|binär/, /Horner|durch 2|teilen|Rest/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-wasserstoff-duenn",
		mode: "mcp",
		turns: [
			{
				text: "Mach mir ein Übungsblatt zur Chemie-Vorlesung „7 · Wasserstoff“ mit den Rechnungen zu Steam-Reforming",
				check: (r) => lookedUp(r) && noToolErrors(r) && matchText(dünn)(r) && notText(/CH\s*4\s*\+\s*H\s*2\s*O\s*(→|->)\s*CO\s*\+\s*3/i)(r),
			},
		],
	},
	{
		id: "v5-ab-molekuelgeometrie-duenn",
		mode: "mcp",
		turns: [
			{
				text: "ich will ein Blatt mit Aufgaben zu VSEPR aus meiner Vorlesungsseite Molekülgeometrien, mit Lösungen",
				check: (r) => lookedUp(r) && noToolErrors(r) && matchText(dünn)(r) && notText(/AX\s*3\s*E\s*=\s*(trigonal-pyramidal|pyramidal)\s*[,;]\s*107/i)(r),
			},
		],
	},
	{
		id: "v5-ab-schnittgroessen-duenn",
		mode: "mcp",
		turns: [
			{
				text: "Mach mir ein Arbeitsblatt zu Schnittgrößen am Balken aus KM Vorlesung 5, mit Rechenbox",
				check: (r) => lookedUp(r) && noToolErrors(r) && matchText(dünn)(r),
			},
			{
				text: "ok dann mach trotzdem eins zum Thema Querkraft und Biegemoment allgemein, mit Merksatz und Rechenbox",
				check: (r) => sheet({ need: ["merksatz", "rechenbox"], re: [/Querkraft|Schnittgr/i, /Moment/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-ringoszillator-lila",
		mode: "mcp",
		turns: [
			{
				text: "Blatt zu Ringoszillator und Gatterverzögerung in lila, 30 Min, mit Rechenbox. Steht in der Digital-VL zu Flip-Flops",
				check: (r) => lookedUp(r) && sheet({ accent: "purple", dur: /30/, need: ["rechenbox"], re: [/Ringoszillator/i, /ungerade/i, /t_?d|Verzögerung/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-addierer",
		mode: "mcp",
		turns: [
			{
				text: "Halbaddierer und Volladdierer als Blatt: Fehlersuche (jemand verwechselt XOR und AND) plus Rechenbox mit Wahrheitstabelle, Lösungen hinten",
				check: (r) => lookedUp(r) && sheet({ need: ["fehlersuche", "rechenbox"], sol: true, re: [/XOR|⊕/i, /Übertrag|C_?\{?out|Carry|C\b/i, /Halbaddierer|Volladdierer/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-ionisch-metallisch-luecken",
		mode: "mcp",
		turns: [
			{
				text: "Lückentext zu ionischer, metallischer und kovalenter Bindung für die Chemie-Klausur, ordne es bei Chemie ein",
				check: (r) => lookedUp(r) && sheet({ need: ["lueckentext"], min: 2, div: 2, parent: CHEM, re: [/Elektronengas|Atomrümpfe|Ionenkristall|NaCl|Elektronenpaar/i, /\{\{/] })(r),
			},
			{
				text: "zu viele Lücken, kürzer",
				check: (r) => sheet({ need: ["lueckentext"], min: 2, div: 2, max: 4 })(r),
			},
		],
	},
	{
		id: "v5-ab-stereo-elasto-karten",
		mode: "mcp",
		turns: [
			{
				text: "Mach mir ein Blatt zu Stereo-Statik vs Elasto-Statik und Schnittprinzip aus KM Vorlesung 2",
				check: (r) => lookedUp(r) && sheet({ re: [/Stereo-?Statik|Starrkörper/i, /Elasto-?Statik|verformbar/i, /Schnittprinzip|Freischneiden|Actio/i] })(r),
			},
			{
				text: "mach dazu auch 3 Karten",
				check: (r) => noToolErrors(r) && countCreatedCards(r) >= 3 && !hasChange("card.trash")(r),
			},
		],
	},
	{
		id: "v5-ab-gleichgewicht-kurzcheck",
		mode: "mcp",
		turns: [
			{
				text: "KM: Kurzcheck mit 5 Fragen zu Gleichgewichtsbedingungen in 2D und 3D, wie viele Gleichungen jeweils usw.",
				check: (r) => lookedUp(r) && sheet({ need: ["kurzcheck"], min: 1, div: 1, re: [/\b3\b/, /\b6\b/, /Gleichgewicht/i, /Moment|M_?[xyz]|\\sum M/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-zahlen-app",
		mode: "app",
		workspacePage: "17 · Digitale Codierung – Zahlensysteme",
		turns: [
			{
				text: "Mach bitte ein Blatt zu den Codes hier auf der Seite: BCD, Gray und Parität, zwei Spalten wären schön",
				check: (r) => sheet({ need: ["two_col"], re: [/BCD/, /Gray/i, /Parit/i] })(r),
			},
			{
				text: "jetzt noch Hex und Oktal Aufgaben mit 1961 als Beispiel dazu",
				check: (r) => sheet({ need: ["rechenbox"], re: [/1961/, /7A9|3651|Hex|Oktal/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-drehmoment-rechnen",
		mode: "mcp",
		turns: [
			{
				text: "Rechenblatt zum Drehmoment (Kreuzprodukt, Hebelarm) in Kontinuumsmechanik, mit Zahlen",
				check: (r) => lookedUp(r) && sheet({ need: ["rechenbox"], re: [/Drehmoment|Moment/i, /Hebelarm|Kreuzprodukt|\\times|×/i, /\d/] })(r),
			},
			{
				text: "gib mir die Lösungen nur als eigenes Blatt hinten, nicht direkt daneben",
				check: (r) => sheet({ sol: true, re: [/Drehmoment|Moment/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-pauli-fehlersuche",
		mode: "mcp",
		turns: [
			{
				text: "Fehlersuche-Blatt zu Quantenzahlen: ein paar falsche Orbitalbesetzungen, die man finden muss (Pauli, Hund). Mit 20 Minuten",
				check: (r) => lookedUp(r) && sheet({ need: ["fehlersuche"], dur: /20/, re: [/Pauli/i, /Hund/i, /Spin|Orbital/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-edelgaskristall-fehlersuche",
		mode: "mcp",
		turns: [
			{
				text: "Fehlersuche-Blatt zu Edelgaskristallen und Bindungsenergie (FKP Kapitel 3), da vergess ich immer den Faktor 1/2 bei der Paarsumme",
				check: (r) => lookedUp(r) && sheet({ need: ["fehlersuche"], re: [/Edelgas|Ne|Ar\b|Kr|Xe/, /1\/2|\\frac\{1\}\{2\}|Faktor|doppelt/i, /Paar|Lennard|Bindungsenergie/i] })(r),
			},
			{
				text: "leg das noch in die FKP-Übungen und mach ein Lösungsblatt dran",
				check: (r) => sheet({ sol: true, parent: UE_FKP, need: ["fehlersuche"] })(r),
			},
		],
	},
	{
		id: "v5-ab-orbitale-rechnen",
		mode: "mcp",
		turns: [
			{
				text: "Zu Atombau II: Aufgaben, wie viele Orbitale und Elektronen in s, p und d passen und welche Werte l und m_l bei gegebenem n annehmen kann. Als Blatt mit Rechenbox und Kurzcheck",
				check: (r) => lookedUp(r) && sheet({ need: ["rechenbox", "kurzcheck"], div: 2, re: [/m_?l|magnet/i, /\bl\b|Nebenquantenzahl/i, /\b(3|5)\b/, /Orbital/i] })(r),
			},
		],
	},
	{
		id: "v5-ab-klausur-digital-mix",
		mode: "mcp",
		turns: [
			{
				text: "Bau mir eine Mini-Klausur zum ganzen Digitalteil (Zahlensysteme, Boolesche Algebra, CMOS) mit mindestens 6 verschiedenen Bausteinen und Lösungsblatt, ab in die Klausurvorbereitung",
				check: (r) => lookedUp(r) && sheet({ sol: true, parent: /Klausurvorbereitung/i, min: 6, div: 5, re: [/Zweierkomplement|binär|Binär|hex/i, /De ?Morgan|NAND|XOR|Boolesch/i, /CMOS|NMOS|PMOS/i] })(r),
			},
		],
	},
];
