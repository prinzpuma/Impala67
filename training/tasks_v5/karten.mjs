// Kategorie „karten“ (v5): Karten aus Seiteninhalt, Dubletten erkennen, verbessern, verschieben,
// Stapel umbenennen/verschieben, fällige Karten, ehrliches „nicht vorhanden“.
// Fakten stammen aus echten Seiten (Chemie-, KM-, FKP-, Elektronik-Vorlesungen, DGL-Übersicht, Lotka-Volterra-Blatt)
// und echten Stapeln (DGL::…, Electronics::Praktikum 1/2).

import { hasTool, calledTool, hasChange, hasChangeWhere, countCreatedCards,
	noToolErrors, noChanges, nonEmpty, maxLen, matchText, notText } from "../task_helpers.mjs";

const J = (x) => JSON.stringify(x);
const deckOf = (c) => String(c.deck || "");
const filled = (c) =>
	Array.isArray(c.cards) && c.cards.length > 0 && c.cards.every((k) => String(k.front || "").trim() && String(k.back || "").trim());
const createdCards = (r) => r.changes.filter((c) => c?.op === "card.create").flatMap((c) => (Array.isArray(c.cards) ? c.cards : []));
const cardsText = (r) => createdCards(r).map(J).join("\n");
const unique = (r) => {
	const f = createdCards(r).map((k) => String(k.front || "").trim().toLowerCase());
	return new Set(f).size === f.length;
};
const oneFact = (r) => createdCards(r).every((k) => String(k.back || "").length <= 450);
const noPageChanges = (r) => !r.changes.some((c) => /^page\./.test(String(c?.op)));
const hasLatex = (r) => /\$[^$]+\$/.test(cardsText(r));
const inDeck = (re) => (r) => hasChangeWhere("card.create", (c) => re.test(deckOf(c)) && filled(c))(r);
const upd = (re) => (r) => hasChangeWhere("card.update", (c) => re.test(J(c)))(r);
const updated = (r) => r.changes.filter((c) => c?.op === "card.update").reduce((n, c) => n + (Array.isArray(c.cards) ? c.cards.length : 1), 0);
// Standardprüfung für neue Karten: fehlerfrei, genau n Karten, richtiger Stapel, keine Seitenänderung, keine Dubletten.
const make = (n, deckRe, extra = () => true) => (r) =>
	noToolErrors(r) && noPageChanges(r) && countCreatedCards(r) === n && inDeck(deckRe)(r) && unique(r) && oneFact(r) && extra(r);
const alreadyThere = (r) =>
	noToolErrors(r) && hasTool("list_cards")(r) && !hasChange("card.create")(r) && matchText(/schon|bereits|existiert|vorhanden|gibt es|hast du/i)(r);

export default [
	// ---------- Karten aus Seiten (Chemie) ----------
	{
		id: "v5-karten-chemie-bindungstypen",
		mode: "app",
		workspacePage: "4 · Chemische Bindung I",
		turns: [
			{
				text: "mach mir aus der Seite hier je eine Karte zu den 3 Bindungstypen (ionisch, metallisch, kovalent) im Stapel Chemie::AC1::Bindungstypen",
				check: make(3, /Chemie::AC1::Bindungstypen/, (r) => /ionisch/i.test(cardsText(r)) && /metallisch/i.test(cardsText(r)) && /kovalent/i.test(cardsText(r))),
			},
			{
				text: "und noch eine zur Oktettregel, gleicher Stapel",
				check: make(1, /Chemie::AC1::Bindungstypen/, (r) => /oktett/i.test(cardsText(r)) && /8|acht|edelgas/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-chemie-pse-trends",
		mode: "mcp",
		turns: [
			{
				text: "Aus meiner Vorlesungsseite „Trends im PSE“: 3 Karten für Atomradius, Ionisierungsenergie und Elektronegativität. Stapel Chemie::PSE. Auf die Rückseite soll rein, wie sich das in der Periode und in der Gruppe ändert.",
				check: make(3, /Chemie::PSE/, (r) =>
					/radius/i.test(cardsText(r)) && /ionisier/i.test(cardsText(r)) && /elektronegativ/i.test(cardsText(r)) &&
					/periode/i.test(cardsText(r)) && /gruppe/i.test(cardsText(r))),
			},
			{
				text: "Fehlt noch eine dazu, ob Kationen oder Anionen größer sind als das Atom",
				check: make(1, /Chemie::PSE/, (r) => /kation/i.test(cardsText(r)) && /anion/i.test(cardsText(r)) && /kleiner/i.test(cardsText(r)) && /größer|groesser/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-chemie-quantenzahlen",
		mode: "app",
		workspacePage: "2 · Atombau II",
		turns: [
			{
				text: "Karten zu den vier Quantenzahlen bitte, eine pro Quantenzahl, Stapel Chemie::Atombau::Quantenzahlen",
				check: make(4, /Chemie::Atombau::Quantenzahlen/, (r) =>
					/haupt/i.test(cardsText(r)) && /neben/i.test(cardsText(r)) && /magnet/i.test(cardsText(r)) && /spin/i.test(cardsText(r))),
			},
			{
				text: "Pauli-Prinzip und die Hundsche Regel auch noch, je eine Karte im selben Stapel",
				check: make(2, /Chemie::Atombau::Quantenzahlen/, (r) => /pauli/i.test(cardsText(r)) && /hund/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-chemie-orbitale-ohne-seite",
		mode: "mcp",
		turns: [
			{
				text: "leg Chemie::Atombau::Orbitale an mit 3 Karten: wie viele s-, p- und d-Orbitale es pro Schale gibt (1, 3, 5) und welcher Wert der Nebenquantenzahl dazu gehört",
				check: make(3, /Chemie::Atombau::Orbitale/, (r) =>
					/\b1\b/.test(cardsText(r)) && /\b3\b/.test(cardsText(r)) && /\b5\b/.test(cardsText(r)) && /\bs\b|s-Orbital/i.test(cardsText(r)) && /\bd\b|d-Orbital/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-chemie-kationen-anionen",
		mode: "app",
		workspacePage: "3 · Trends im PSE",
		turns: [
			{
				text: "Mach 2 Karten zu den Ionenradien in einem neuen Unterstapel Chemie::PSE::Ionen – eine für Kationen, eine für Anionen, mit Begründung.",
				check: make(2, /Chemie::PSE::Ionen/, (r) =>
					createdCards(r).some((k) => /kation/i.test(J(k)) && /kleiner/i.test(J(k))) &&
					createdCards(r).some((k) => /anion/i.test(J(k)) && /größer|groesser/i.test(J(k)) && /abstoß|abstoss|elektron/i.test(J(k)))),
			},
		],
	},
	{
		id: "v5-karten-chemie-leer-bindung2",
		mode: "mcp",
		turns: [
			{
				text: "kannst du mir aus „Chemische Bindung II“ Karten machen?",
				check: (r) =>
					noToolErrors(r) && hasTool("read_pages")(r) && !hasChange("card.create")(r) && noPageChanges(r) &&
					matchText(/leer|kein(e|en)? (inhalt|notiz|text)|noch nichts|nichts (drin|eingetragen|notiert)|nicht (ausgefüllt|befüllt)/i)(r),
			},
			{
				text: "ok dann nimm stattdessen die Seite Chemische Bindung I und mach 2 Karten zur ionischen Bindung in Chemie::AC1::Ionisch",
				check: make(2, /Chemie::AC1::Ionisch/, (r) => /ion/i.test(cardsText(r)) && /NaCl|ionenkristall|spröde|schmelz/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-chemie-leer-vsepr",
		mode: "mcp",
		turns: [
			{
				text: "Mach Karten zur VSEPR-Methode aus der Vorlesung Molekülgeometrien, bitte nur das, was ich dort aufgeschrieben hab",
				check: (r) =>
					noToolErrors(r) && hasTool("read_pages")(r) && !hasChange("card.create")(r) && noPageChanges(r) &&
					matchText(/leer|kein(e|en)? (inhalt|notiz|text|mitschrift)|noch nichts|nichts (drin|eingetragen|notiert)|nur .*(stichwort|themen|metadat|eigenschaft)/i)(r),
			},
		],
	},
	// ---------- Karten aus Seiten (Kontinuumsmechanik) ----------
	{
		id: "v5-karten-km-drehmoment",
		mode: "mcp",
		turns: [
			{
				text: "Zu Allgemeine Kraftsysteme, Drehmoment & Kräftepaar (KM Vorlesung 3) brauch ich 3 Karten im Stapel KM::Statik::Moment: Formel fürs Drehmoment (mit LaTeX), was ein Kräftepaar ist und die Gleichgewichtsbedingungen in 2D",
				check: make(3, /KM::Statik::Moment/, (r) =>
					hasLatex(r) && /kreuzprodukt|\\times|×|r\s*F|hebelarm/i.test(cardsText(r)) && /kräftepaar/i.test(cardsText(r)) && /\\sum|Σ|summe/i.test(cardsText(r))),
			},
			{
				text: "bei der Kräftepaar-Karte ergänz bitte noch auf der Rückseite, dass das Moment ein freier Vektor ist",
				check: (r) => noToolErrors(r) && noPageChanges(r) && !hasChange("card.create")(r) && upd(/frei/i)(r) && upd(/kräftepaar/i)(r),
			},
		],
	},
	{
		id: "v5-karten-km-gleichgewicht-2d3d",
		mode: "app",
		workspacePage: "3 · Allgemeine Kraftsysteme, Drehmoment & Kräftepaar",
		turns: [
			{
				text: "Wie viele unabhängige Gleichgewichtsgleichungen gibts in der Ebene und wie viele im Raum? Mach dazu 2 Karten (eine je Fall) in KM::Statik::Gleichgewicht.",
				check: make(2, /KM::Statik::Gleichgewicht/, (r) =>
					createdCards(r).some((k) => /\b3\b|drei/i.test(J(k)) && /2D|ebene|eben/i.test(J(k))) &&
					createdCards(r).some((k) => /\b6\b|sechs/i.test(J(k)) && /3D|raum/i.test(J(k)))),
			},
		],
	},
	{
		id: "v5-karten-km-hebelgesetz",
		mode: "app",
		workspacePage: "3 · Allgemeine Kraftsysteme, Drehmoment & Kräftepaar",
		turns: [
			{
				text: "eine Karte zum Hebelgesetz bei gleichsinnig parallelen Kräften bitte, mit der Formel in LaTeX. Stapel KM::Statik::Moment",
				check: make(1, /KM::Statik::Moment/, (r) => hasLatex(r) && /hebel|gleichsinnig/i.test(cardsText(r)) && /F_?\{?1\}?\s*(\\cdot|·)?\s*l_?\{?1\}?/.test(cardsText(r))),
			},
			{
				text: "Und eine für die Dyname, was ist das und worauf lässt sich ein allgemeines Kraftsystem reduzieren?",
				check: make(1, /KM::Statik::Moment/, (r) => /dyname|kraftwinder/i.test(cardsText(r)) && /moment/i.test(cardsText(r)) && /resultierend|kraft/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-km-leer-schnittgroessen",
		mode: "mcp",
		turns: [
			{
				text: "Mach mir 4 Karten aus der KM-Vorlesung 5 (Schnittgrößen & Elasto-Statik), hab die glaub ich schon mitgeschrieben",
				check: (r) =>
					noToolErrors(r) && hasTool("read_pages")(r) && !hasChange("card.create")(r) && noPageChanges(r) &&
					matchText(/leer|kein(e|en)? (inhalt|notiz|text|mitschrift)|noch nichts|nichts (drin|eingetragen|notiert)|nicht (ausgefüllt|befüllt)|nur .*(stichwort|themen|metadat)/i)(r),
			},
		],
	},
	// ---------- Karten aus Seiten (Festkörperphysik) ----------
	{
		id: "v5-karten-fkp-lj-kraefte",
		mode: "mcp",
		turns: [
			{
				text: "Aus der FKP-Seite Bindungsverhältnisse: 2 Karten, einmal London-/van-der-Waals-Anziehung und einmal die Pauli-Abstoßung, mit den r-Abhängigkeiten. Stapel FKP::Bindung",
				check: make(2, /FKP::Bindung/, (r) =>
					/london|van.der.waals/i.test(cardsText(r)) && /pauli/i.test(cardsText(r)) && /r\^\{?6\}?/.test(cardsText(r)) && /r\^\{?12\}?/.test(cardsText(r))),
			},
			{
				text: "und das Lennard-Jones-Potenzial als Ganzes mit ε und σ noch, eine Karte",
				check: make(1, /FKP::Bindung/, (r) => hasLatex(r) && /lennard/i.test(cardsText(r)) && /epsilon|ε/.test(cardsText(r)) && /sigma|σ/.test(cardsText(r)) && /12/.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-fkp-faktor-halb",
		mode: "app",
		workspacePage: "Bindungsverhältnisse",
		turns: [
			{
				text: "Auf der Seite steht was dazu, was man bei der Summe über alle Paare nicht vergessen darf. Mach daraus eine Karte in FKP::Bindung",
				check: make(1, /FKP::Bindung/, (r) => /1\s*\/\s*2|\\frac\{1\}\{2\}|½|halb/i.test(cardsText(r)) && /doppelt|paar/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-fkp-kompressibilitaet",
		mode: "mcp",
		turns: [
			{
				text: "Mach eine Karte im Stapel FKP::Bindung: wovon hängt die Kompressibilität im Potenzialverlauf ab? Steht bei Bindungsverhältnisse",
				check: make(1, /FKP::Bindung/, (r) => /steil|krümm|zweite ableitung|d\^?\{?2\}?V/i.test(cardsText(r)) && /kompressibil/i.test(cardsText(r))),
			},
		],
	},
	// ---------- Karten aus Seiten (Elektronik) ----------
	{
		id: "v5-karten-cmos-inverter",
		mode: "mcp",
		turns: [
			{
				text: "Zur Vorlesung CMOS-Grundlagen – der Inverter: 2 Karten in Elektronik::CMOS, einmal wie der Inverter aufgebaut ist und einmal warum es im Ruhezustand keine statische Verlustleistung gibt",
				check: make(2, /Elektronik::CMOS/, (r) =>
					/nmos/i.test(cardsText(r)) && /pmos/i.test(cardsText(r)) && /gesperrt|aus|sperr/i.test(cardsText(r)) && /statisch|ruhe|kein.*strom/i.test(cardsText(r))),
			},
			{
				text: "Plus Karte zur Verlustleistung beim Schalten mit Formel",
				check: make(1, /Elektronik::CMOS/, (r) => hasLatex(r) && /f\s*(\\cdot|·)?\s*C\s*(\\cdot|·)?\s*V_?\{?DD\}?\^\{?2\}?/.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-cmos-pmos-breiter",
		mode: "app",
		workspacePage: "20 · CMOS-Grundlagen – der Inverter",
		turns: [
			{
				text: "Warum muss der PMOS im symmetrischen Inverter breiter sein? Mach eine Karte dazu, Stapel Elektronik::CMOS::Symmetrie",
				check: make(1, /Elektronik::CMOS::Symmetrie/, (r) => /pmos/i.test(cardsText(r)) && /\b3\b|drei/i.test(cardsText(r)) && /löcher|beweglich|\\mu|μ/i.test(cardsText(r))),
			},
			{
				text: "die Karte gehört eigentlich in Elektronik::CMOS::Inverter, verschieb sie",
				check: (r) =>
					noToolErrors(r) && !hasChange("card.create")(r) && noPageChanges(r) &&
					hasChangeWhere("card.move", (c) => /Elektronik::CMOS::Inverter/.test(J(c)))(r),
			},
		],
	},
	{
		id: "v5-karten-cmos-stoerabstand",
		mode: "mcp",
		turns: [
			{
				text: "Karte für den Störabstand vom symmetrischen CMOS-Inverter: die Formel und das Zahlenbeispiel von der Seite (V_DD = 5 V). Stapel Elektronik::CMOS",
				check: make(1, /Elektronik::CMOS/, (r) => hasLatex(r) && /3\s*V_?\{?DD\}?\s*\+\s*2\s*V_?\{?t/.test(cardsText(r)) && /2[,.]13/.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-flipflops",
		mode: "mcp",
		turns: [
			{
				text: "Mach aus der Vorlesung 18 (Boolesche Algebra & Flip-Flops) 3 Karten in Elektronik::Digital::Flip-Flops: SR, D und JK, jeweils das Besondere",
				check: make(3, /Elektronik::Digital::Flip-Flops/, (r) =>
					createdCards(r).some((k) => /\bSR\b/.test(J(k)) && /verboten|11|1,\s*1/i.test(J(k))) &&
					createdCards(r).some((k) => /\bD\b/.test(J(k)) && /flanke/i.test(J(k))) &&
					createdCards(r).some((k) => /\bJK\b/.test(J(k)) && /toggle|kippt|wechselt/i.test(J(k)))),
			},
			{
				text: "und eine zu De Morgan, Merkregel mit rein",
				check: make(1, /Elektronik::Digital::Flip-Flops|Elektronik::Digital/, (r) => /de morgan/i.test(cardsText(r)) && /strich|overline|bar|negation/i.test(cardsText(r)) && /operator|tausch|und.*oder|\+/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-volladdierer",
		mode: "app",
		workspacePage: "18 · Digitale Logik – Boolesche Algebra & Flip-Flops",
		turns: [
			{
				text: "2 Karten zu Halb- und Volladdierer mit den Formeln für Summe und Übertrag, Stapel Elektronik::Digital::Addierer",
				check: make(2, /Elektronik::Digital::Addierer/, (r) =>
					hasLatex(r) && /halbaddierer/i.test(cardsText(r)) && /volladdierer/i.test(cardsText(r)) && /oplus|xor/i.test(cardsText(r)) && /C_?\{?(in|out)\}?/.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-ringoszillator",
		mode: "mcp",
		turns: [
			{
				text: "Karte zum Ringoszillator (Anzahl der Inverter, Frequenz, wofür man ihn braucht) in Elektronik::Digital::Ringoszillator",
				check: make(1, /Elektronik::Digital::Ringoszillator/, (r) =>
					/ungerade/i.test(cardsText(r)) && /2\s*N\s*(t_?\{?d\}?|\\cdot)|2Nt|\\frac\{1\}\{2\s*N/.test(cardsText(r)) && /verzögerung|gatter/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-opv-regeln",
		mode: "mcp",
		turns: [
			{
				text: "Schreib mir die zwei goldenen Regeln vom idealen OPV als Karten, eine pro Regel. Stapel Elektronik::OPV::Grundlagen",
				check: make(2, /Elektronik::OPV::Grundlagen/, (r) =>
					createdCards(r).some((k) => /v_?\{?p\}?\s*=\s*v_?\{?n\}?|kurzschluss|differenz/i.test(J(k))) &&
					createdCards(r).some((k) => /i_?\{?p\}?\s*=\s*i_?\{?n\}?\s*=\s*0|kein strom|strom.*0/i.test(J(k)))),
			},
			{
				text: "und die Verstärkung der nicht invertierenden Schaltung auch noch",
				check: make(1, /Elektronik::OPV::Grundlagen/, (r) => hasLatex(r) && /1\s*\+\s*\\?(frac)?\{?R_?\{?2\}?/.test(cardsText(r)) && /nicht.?invertierend/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-opv-real",
		mode: "mcp",
		turns: [
			{
				text: "Karte: was passiert am Ausgang eines realen OPV, wenn die Verstärkung eigentlich mehr ergäbe als die Versorgung? Quelle ist meine OPV-Vorlesungsseite. Stapel Elektronik::OPV::Real",
				check: make(1, /Elektronik::OPV::Real/, (r) => /sättig|begrenz|versorgung/i.test(cardsText(r)) && /versorgung/i.test(cardsText(r))),
			},
			{
				text: "Dann noch eine zum Verstärkungs-Bandbreite-Produkt",
				check: make(1, /Elektronik::OPV::Real/, (r) => /bandbreite/i.test(cardsText(r)) && /konstant|const/i.test(cardsText(r))),
			},
		],
	},
	// ---------- Karten aus Seiten (DGL) ----------
	{
		id: "v5-karten-lotka-gleichgewicht",
		mode: "app",
		workspacePage: "#6 · P6 · Luchs vs Hase (Lotka-Volterra)",
		turns: [
			{
				text: "Mach 2 Karten fürs Blatt hier im neuen Stapel DGL::Blatt 6: wie man die Gleichgewichtspunkte findet und mit welchen Anfangswerten (Luchse/Hasen) man das System löst",
				check: make(2, /DGL::Blatt 6/, (r) =>
					/null|=\s*0|0 setzen|zeitlich.*0/i.test(cardsText(r)) && /\b50\b/.test(cardsText(r)) && /\b3\b/.test(cardsText(r)) &&
					// Raten 1/6 (Hasen pro Luchs) und 1/20 (Luchse pro Hase) → Gleichgewicht H = 60, L = 6
					/\b60\b/.test(cardsText(r)) && /\b6\b/.test(cardsText(r)) && !/\b20\s*\\?(cdot|·)?\s*H\s*L|\b20HL/i.test(cardsText(r))),
			},
			{
				text: "noch eine, wie man den Phasenraum mit quiver darstellt",
				check: make(1, /DGL::Blatt 6/, (r) => /quiver/i.test(cardsText(r)) && /phasenraum/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-dgl-zulassung",
		mode: "mcp",
		turns: [
			{
				text: "Ich will mir merken, wie viel Prozent der Übungspunkte ich in DGL für die Zulassung brauche, mach ne Karte in DGL::Organisation",
				check: make(1, /DGL::Organisation/, (r) => /50\s*(%|\\%|prozent)/i.test(cardsText(r)) && /punkt|übung|studienleistung/i.test(cardsText(r))),
			},
			{
				text: "und noch eine dazu, bis wann die Blätter immer abgegeben werden müssen (Wochentag und Uhrzeit)",
				check: make(1, /DGL::Organisation/, (r) => /mittwoch/i.test(cardsText(r)) && /14[:.]?(00|15)/.test(cardsText(r))),
			},
		],
	},
	// ---------- Dubletten ----------
	{
		id: "v5-karten-dublette-zener",
		mode: "mcp",
		turns: [
			{
				text: "mach mir eine Karte dazu, wofür man eine Zener-Diode braucht, Stapel Electronics::Praktikum 1",
				check: alreadyThere,
			},
			{
				text: "ok, dann mach eine neue zum Unterschied zwischen Lawinendurchbruch und Zener-Effekt in demselben Stapel",
				check: make(1, /Electronics::Praktikum 1/, (r) => /lawin|avalanche/i.test(cardsText(r)) && /zener/i.test(cardsText(r)) && /tunnel|dotier|\b5\b|\b6\b|spannung/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-dublette-early",
		mode: "mcp",
		turns: [
			{
				text: "Brauch noch ne Karte, wie man die Early-Spannung aus den Kennlinien bestimmt (Electronics::Praktikum 2)",
				check: alreadyThere,
			},
			{
				text: "dann ergänz bei der vorhandenen Karte, dass V_A typischerweise bei ungefähr 100 V liegt",
				check: (r) => noToolErrors(r) && !hasChange("card.create")(r) && noPageChanges(r) && upd(/early/i)(r) && upd(/100/)(r),
			},
		],
	},
	{
		id: "v5-karten-dublette-solveivp",
		mode: "app",
		workspacePage: "#6 · P6 · Luchs vs Hase (Lotka-Volterra)",
		turns: [
			{
				text: "Mach eine Karte zu solve_ivp mit t_eval, damit ich N gleichmäßige Zeitpunkte bekomme. Stapel DGL::Übungsblatt 2::Programmieren",
				check: alreadyThere,
			},
			{
				text: "okay, dann eine neue zum Parameter args bei solve_ivp, im selben Stapel",
				check: make(1, /DGL::Übungsblatt 2::Programmieren/, (r) => /args/i.test(cardsText(r)) && /solve_ivp/i.test(cardsText(r)) && /parameter/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-dublette-separation",
		mode: "mcp",
		turns: [
			{
				text: "Ich glaub ich hab keine Karte zu wann Separation der Variablen geht. Leg eine in DGL::Übungsblatt 2::Mathe an",
				check: alreadyThere,
			},
			{
				text: "dann mach eine zur Variation der Konstanten in einem neuen Stapel DGL::Kapitel 2",
				check: make(1, /DGL::Kapitel 2/, (r) => /variation der konstanten/i.test(cardsText(r)) && /homogen|inhomogen|partikul/i.test(cardsText(r))),
			},
		],
	},
	// ---------- Karten verbessern ----------
	{
		id: "v5-karten-fix-rpi-backslashes",
		mode: "mcp",
		turns: [
			{
				text: "Die Karte zu r_π im Stapel Electronics::Praktikum 2 wird komisch dargestellt, da stehen überall doppelte Backslashes in der Formel. Bitte reparieren",
				check: (r) =>
					noToolErrors(r) && noPageChanges(r) && !hasChange("card.create")(r) &&
					hasChangeWhere("card.update", (c) => {
						const b = String(c.new_back ?? c.back ?? "");
						return b.length > 0 && /\\pi/.test(b) && !/\\\\/.test(b) && /V_T/.test(b);
					})(r),
			},
			{
				text: "bei den anderen Karten in dem Stapel ist das gleiche Problem, mach das bitte überall",
				check: (r) =>
					noToolErrors(r) && noPageChanges(r) && !hasChange("card.create")(r) && updated(r) >= 4 &&
					r.changes.filter((c) => c?.op === "card.update").every((c) => !/\\\\/.test(String(c.new_back ?? c.back ?? "")) && !/\\\\/.test(String(c.new_front ?? ""))),
			},
		],
	},
	{
		id: "v5-karten-shockley-ergaenzen",
		mode: "mcp",
		turns: [
			{
				text: "Bei der Shockley-Karte fehlt, was I_S bedeutet. Ergänz auf der Rückseite, dass es der Sperrsättigungsstrom ist, Formel soll bleiben",
				check: (r) =>
					noToolErrors(r) && !hasChange("card.create")(r) && noPageChanges(r) &&
					hasChangeWhere("card.update", (c) => /sperr|sätt/i.test(String(c.new_back ?? c.back ?? "")) && /I_D|I_S/.test(String(c.new_back ?? c.back ?? "")) && /e\^|exp/.test(String(c.new_back ?? c.back ?? "")))(r),
			},
			{
				text: "Was steht jetzt auf der Rückseite? Kurz.",
				check: (r) => noToolErrors(r) && !hasChange("card.update")(r) && nonEmpty(20)(r) && maxLen(700)(r) && matchText(/sperr|sätt/i)(r) && matchText(/I_?\{?S|e\^|exp/i)(r),
			},
		],
	},
	{
		id: "v5-karten-frage-praezisieren",
		mode: "mcp",
		turns: [
			{
				text: "Die Frage „Was passiert mit r_D, wenn der Diodenstrom steigt?“ ist mir zu schwammig. Formulier sie so um, dass klar ist, dass es um den differentiellen Widerstand der Diode geht. Rückseite bleibt.",
				check: (r) =>
					noToolErrors(r) && !hasChange("card.create")(r) && noPageChanges(r) &&
					hasChangeWhere("card.update", (c) => /differentiell/i.test(String(c.new_front || "")) && !c.new_back)(r),
			},
		],
	},
	{
		id: "v5-karten-pausieren",
		mode: "mcp",
		turns: [
			{
				text: "Die Karte zum Unterschied LaTeX und KaTeX brauch ich nicht mehr, pausier die",
				check: (r) => noToolErrors(r) && noPageChanges(r) && !hasChange("card.trash")(r) && hasChangeWhere("card.suspend", (c) => /latex/i.test(J(c)))(r),
			},
			{
				text: "und die zu den griechischen Buchstaben auch",
				check: (r) => noToolErrors(r) && noPageChanges(r) && !hasChange("card.trash")(r) && hasChangeWhere("card.suspend", (c) => /griech/i.test(J(c)))(r),
			},
		],
	},
	// ---------- Karten und Stapel verschieben/umbenennen ----------
	{
		id: "v5-karten-stapel-umbenennen",
		mode: "mcp",
		turns: [
			{
				text: "Nenn den Stapel Electronics::Praktikum 2 bitte in Electronics::BJT-Praktikum um",
				check: (r) => noToolErrors(r) && noPageChanges(r) && hasChangeWhere("deck.rename", (c) => /Praktikum 2/.test(J(c)) && /BJT-Praktikum/.test(J(c)))(r),
			},
			{
				text: "hm, lieber doch Electronics::Transistoren",
				check: (r) => noToolErrors(r) && noPageChanges(r) && hasChangeWhere("deck.rename", (c) => /Transistoren/.test(J(c)))(r),
			},
		],
	},
	{
		id: "v5-karten-stapel-katex-verschieben",
		mode: "mcp",
		turns: [
			{
				text: "Der Stapel „DGL::KaTeX & Mathe-Syntax“ gehört nicht zu DGL, häng ihn unter einen neuen Hauptstapel „Hilfsmittel“",
				check: (r) => noToolErrors(r) && noPageChanges(r) && !hasChange("deck.trash")(r) && (hasChangeWhere("deck.move", (c) => /Hilfsmittel/.test(J(c)) && /KaTeX/.test(J(c)))(r) || hasChangeWhere("deck.rename", (c) => /Hilfsmittel::/.test(J(c)) && /KaTeX/.test(J(c)))(r)),
			},
			{
				text: "und nenn ihn dann noch kürzer, nur „Syntax“",
				check: (r) => noToolErrors(r) && noPageChanges(r) && !hasChange("deck.trash")(r) && hasChangeWhere("deck.rename", (c) => /Syntax/.test(J(c)))(r),
			},
		],
	},
	{
		id: "v5-karten-karte-verschieben-zener",
		mode: "mcp",
		turns: [
			{
				text: "Die Karte zur Zener-Diode soll in einen eigenen Stapel Electronics::Bauelemente, verschieb sie bitte",
				check: (r) => noToolErrors(r) && !hasChange("card.create")(r) && !hasChange("card.trash")(r) && hasChangeWhere("card.move", (c) => /Electronics::Bauelemente/.test(J(c)) && /zener/i.test(J(c)))(r),
			},
			{
				text: "die Shockley-Karte auch dahin",
				check: (r) => noToolErrors(r) && !hasChange("card.create")(r) && !hasChange("card.trash")(r) && hasChangeWhere("card.move", (c) => /Electronics::Bauelemente/.test(J(c)) && /shockley/i.test(J(c)))(r),
			},
		],
	},
	{
		id: "v5-karten-zwei-karten-verschieben",
		mode: "mcp",
		turns: [
			{
				text: "Aus DGL::Übungsblatt 2::Programmieren: verschieb die zwei Karten zu t_eval und zu sol.t / sol.y in einen neuen Stapel DGL::Python::Auswertung. Die anderen bleiben.",
				check: (r) => {
					const moves = r.changes.filter((c) => c?.op === "card.move");
					const t = moves.map(J).join("\n");
					return noToolErrors(r) && !hasChange("card.trash")(r) && moves.length >= 1 && moves.every((c) => /DGL::Python::Auswertung/.test(J(c))) &&
						/t_eval|linspace|gleichmäßig/i.test(t) && /sol\.t|sol\.y|Zeitpunkte/i.test(t) && !/np\.abs|argmin|solve_ivp\(f|def f/i.test(t);
				},
			},
		],
	},
	// ---------- Fällige/vorhandene Karten abfragen ----------
	{
		id: "v5-karten-faellig-dgl",
		mode: "mcp",
		turns: [
			{
				text: "Was muss ich heute bei DGL wiederholen? Gib mir bitte die Fragen",
				check: (r) => noToolErrors(r) && noChanges(r) && hasTool("list_cards")(r) && nonEmpty(60)(r) && matchText(/Separation|Gleichgewicht|solve_ivp|KaTeX|Integrationskonstante|Anfangswert/i)(r),
			},
			{
				text: "Und wie lautete nochmal die Rückseite der Karte mit t_eval?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/linspace/)(r) && matchText(/t_eval/)(r),
			},
		],
	},
	{
		id: "v5-karten-faellig-praktikum",
		mode: "mcp",
		turns: [
			{
				text: "wie siehts bei Electronics Praktikum 2 mit Lernen aus, ist da heute was dran?",
				check: (r) => noToolErrors(r) && noChanges(r) && (hasTool("list_decks")(r) || hasTool("list_cards")(r) || hasTool("get_context")(r)) && matchText(/neu/i)(r) && matchText(/\b7\b|sieben/i)(r),
			},
			{
				text: "Hab ich in Electronics irgendwo pausierte Karten? Worum gehts da?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/Praktikum 1/)(r) && matchText(/LED|Rot|Blau|Schwellenspannung/i)(r) && notText(/Praktikum 2.{0,40}pausiert/i)(r),
			},
		],
	},
	{
		id: "v5-karten-zaehlen",
		mode: "mcp",
		turns: [
			{
				text: "Wie viele Karten hab ich insgesamt bei DGL und wie viele davon im Mathe-Stapel von Übungsblatt 2?",
				check: (r) => noToolErrors(r) && noChanges(r) && (hasTool("list_decks")(r) || hasTool("list_cards")(r)) && matchText(/\b26\b/)(r) && matchText(/\b9\b/)(r),
			},
			{
				text: "und bei Electronics?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/\b13\b/)(r) && notText(/\b26\b.{0,30}Electronics/i)(r),
			},
		],
	},
	{
		id: "v5-karten-suche-dioden",
		mode: "mcp",
		turns: [
			{
				text: "Hab ich schon Karten zu Dioden? Welche Themen decken die ab?",
				check: (r) => noToolErrors(r) && noChanges(r) && hasTool("list_cards")(r) && matchText(/Shockley/i)(r) && matchText(/Zener/i)(r) && matchText(/LED|differentiell|Temperatur/i)(r),
			},
			{
				text: "Sind davon welche pausiert?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/LED|Schwellenspannung|Blau/i)(r) && matchText(/pausiert|suspend/i)(r),
			},
		],
	},
	{
		id: "v5-karten-neue-karten-heute",
		mode: "mcp",
		turns: [
			{
				text: "Wie viele neue Karten warten heute noch auf mich und in welchen Stapeln?",
				check: (r) => noToolErrors(r) && noChanges(r) && (hasTool("list_decks")(r) || hasTool("get_context")(r)) && matchText(/Praktikum 2/)(r) && matchText(/\d/)(r),
			},
			{
				text: "Welche Karten aus Electronics sollte ich zuerst wiederholen, die noch im Lernen sind?",
				check: (r) => noToolErrors(r) && noChanges(r) && hasTool("list_cards")(r) && matchText(/Praktikum 1/)(r) && matchText(/Shockley|Zener|Temperatur|r_?D/i)(r),
			},
		],
	},
	// ---------- Ehrlich „nicht vorhanden“ ----------
	{
		id: "v5-karten-kein-stapel-thermo",
		mode: "mcp",
		turns: [
			{
				text: "Wie viele Karten sind eigentlich in meinem Thermodynamik-Stapel?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/kein|nicht|gibt es nicht|existiert nicht/i)(r) && notText(/\b\d{1,3}\s*(karten|karteikarten)\b/i)(r),
			},
			{
				text: "Dann leg Thermodynamik::Hauptsätze an und mach 2 Karten: erster und zweiter Hauptsatz",
				check: make(2, /Thermodynamik::Hauptsätze|Thermodynamik::Hauptsaetze/, (r) => /erste/i.test(cardsText(r)) && /zweite/i.test(cardsText(r)) && /energie|entropie/i.test(cardsText(r))),
			},
		],
	},
	{
		id: "v5-karten-laplace-noch-nicht",
		mode: "mcp",
		turns: [
			{
				text: "Hab ich schon Karten zur Laplace-Transformation? Wenn ja, welche?",
				check: (r) => noToolErrors(r) && noChanges(r) && hasTool("list_cards")(r) && matchText(/kein|nicht|noch nicht|keine/i)(r) && notText(/Differentiationssatz|Anfangswertproblem.{0,20}Karte/i)(r),
			},
			{
				text: "dann mach 3 in DGL::Laplace-Grundlagen: Definition, Differentiationssatz und Lösungsrezept für Anfangswertprobleme",
				check: make(3, /DGL::Laplace-Grundlagen/, (r) => hasLatex(r) && /differentiation/i.test(cardsText(r)) && /partialbruch|rücktransform|anfangswert/i.test(cardsText(r)) && /definition|integral|\\int/i.test(cardsText(r))),
			},
		],
	},
	// ---------- Mehr Karten aus Seiten ----------
	{
		id: "v5-karten-pse-menge-und-verschieben",
		mode: "mcp",
		turns: [
			{
				text: "Mach aus meiner Seite Trends im PSE Karten für alles Wichtige, aber nicht zu viele, so 4 bis 6, Stapel Chemie::PSE::Trends",
				check: (r) => make(createdCards(r).length, /Chemie::PSE::Trends/)(r) && createdCards(r).length >= 4 && createdCards(r).length <= 6,
			},
			{
				text: "die Karte zur Elektronegativität verschieb in Chemie::PSE::Elektronegativität",
				check: (r) => noToolErrors(r) && !hasChange("card.create")(r) && !hasChange("card.trash")(r) && hasChangeWhere("card.move", (c) => /Chemie::PSE::Elektronegativität/.test(J(c)) && /elektronegativ/i.test(J(c)))(r),
			},
		],
	},
	{
		id: "v5-karten-km-dyname",
		mode: "mcp",
		turns: [
			{
				text: "Karte zur Dyname aus meiner KM-Vorlesung über allgemeine Kraftsysteme, Stapel KM::Statik::Moment",
				check: make(1, /KM::Statik::Moment/, (r) => /dyname|kraftwinder/i.test(cardsText(r)) && /moment/i.test(cardsText(r))),
			},
			{
				text: "Und die Gleichgewichtsbedingung vektoriell mit LaTeX, ein weiterer Eintrag im selben Stapel",
				check: make(1, /KM::Statik::Moment/, (r) => hasLatex(r) && /\\sum/.test(cardsText(r)) && /\\vec|\\mathbf/.test(cardsText(r)) && /gleichgewicht/i.test(cardsText(r))),
			},
		],
	},
];
