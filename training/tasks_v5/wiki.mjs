// v5 · Wikipedia nachschlagen (Quelle nennen, Bild einbinden, ggf. in eine Seite übernehmen).
// Inhalte der Artikel wurden mit der Wikipedia-Suche der App gegengeprüft (de.wikipedia.org, Stand 11/2026).
import { hasTool, calledTool, hasToolWhere, hasChange, hasChangeWhere, countCreatedCards,
	noToolErrors, noTools, noChanges, nonEmpty, maxLen, matchText, notText, writtenTo } from "../task_helpers.mjs";

const IMG = /!\[[^\]]*\]\(https?:\/\/[^)\s]+\)/;
const SRC = /wikipedia/i;
const wiki = (r) => hasTool("wikipedia")(r) && noToolErrors(r);
const wikiQ = (re) => hasToolWhere("wikipedia", (a) => re.test(String(a.query || "")));
const lookedUp = (r) => hasTool("read_pages")(r) || hasTool("search")(r) || hasTool("get_context")(r);

export default [
	{
		id: "v5-wiki-lennard-jones",
		mode: "mcp",
		turns: [
			{
				text: "wer hat das Lennard-Jones-Potential eigentlich aufgestellt und wie sieht die Kurve aus? schau mal bei wikipedia",
				check: (r) => wiki(r) && wikiQ(/lennard/i)(r) && matchText(SRC)(r) && matchText(IMG)(r) &&
					matchText(/Lennard-Jones/i)(r) && matchText(/Bindungsenergie|Wechselwirkung|Atome|Abstoßung|Anziehung|Minimum/i)(r) && noChanges(r),
			},
			{
				text: "cool, leg dazu eine kurze Notiz an mit dem Wichtigsten, hab bald Festkörperphysik-Übung",
				check: (r) => noToolErrors(r) && hasChangeWhere("page.create", (c) => /lennard/i.test(String(c.title || "")))(r) &&
					/Lennard-Jones/i.test(writtenTo(/lennard/i)(r)) && SRC.test(writtenTo(/lennard/i)(r)) &&
					!hasChange("page.replace")(r) && !hasChange("page.trash")(r),
			},
		],
	},
	{
		id: "v5-wiki-pauli-prinzip",
		mode: "mcp",
		turns: [
			{
				text: "Wann wurde das Pauli-Prinzip formuliert und von wem? Bitte mit Bild falls es eins gibt, Quelle nicht vergessen",
				check: (r) => wiki(r) && matchText(/1925/)(r) && matchText(/Wolfgang Pauli|Pauli/)(r) && matchText(SRC)(r) && matchText(IMG)(r),
			},
			{
				text: "okay und nochmal kürzer, nur ein Satz was es besagt",
				check: (r) => noToolErrors(r) && maxLen(450)(r) && nonEmpty(25)(r) && matchText(/Elektron|Fermion|Zustand|Quantenzahl/i)(r),
			},
		],
	},
	{
		id: "v5-wiki-zweierkomplement-karten",
		mode: "mcp",
		turns: [
			{
				text: "Was genau ist das Zweierkomplement laut Wikipedia? Ich blick bei negativen Binärzahlen nicht ganz durch",
				check: (r) => wiki(r) && wikiQ(/zweierkomplement/i)(r) && matchText(SRC)(r) &&
					matchText(/Subtraktion|Addition|negative/i)(r) && matchText(/Bit|Dualsystem|Binär/i)(r) && noChanges(r),
			},
			{
				text: "mach mir daraus 2 Karteikarten, jeweils nur ein Fakt",
				check: (r) => noToolErrors(r) && countCreatedCards(r) === 2 &&
					!hasChange("card.trash")(r) && !hasChange("deck.trash")(r),
			},
		],
	},
	{
		id: "v5-wiki-brillouin-bild",
		mode: "mcp",
		turns: [
			{
				text: "zeig mir mal wie die erste Brillouin-Zone vom fcc-Gitter aussieht",
				check: (r) => wiki(r) && wikiQ(/brillouin/i)(r) && matchText(IMG)(r) && matchText(SRC)(r) &&
					matchText(/Wigner-Seitz|reziproke/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-elektronegativitaet-anhaengen",
		mode: "mcp",
		turns: [
			{
				text: "schlag bitte Elektronegativität bei Wikipedia nach, nur kurz was das ist",
				check: (r) => wiki(r) && wikiQ(/elektronegativit/i)(r) && matchText(SRC)(r) &&
					matchText(/Elektronenpaar|Bindung|Polarit|Atom/i)(r) && noChanges(r) && maxLen(1200)(r),
			},
			{
				text: "hänge das als Zweizeiler mit Quelle unten an meine Seite „4 · Chemische Bindung I“ an, aber den Rest nicht anfassen",
				check: (r) => noToolErrors(r) &&
					hasChangeWhere("page.append", (c) => /Chemische Bindung I(?!I)/.test(String(c.title || "")))(r) &&
					/Elektronegativit/i.test(writtenTo(/Chemische Bindung I(?!I)/)(r)) && SRC.test(writtenTo(/Chemische Bindung I(?!I)/)(r)) &&
					!hasChange("page.replace")(r) && !hasChange("page.trash")(r) && !hasChange("page.create")(r),
			},
		],
	},
	{
		id: "v5-wiki-lotka-volterra-bezug",
		mode: "mcp",
		turns: [
			{
				text: "Von wem sind die Lotka-Volterra-Gleichungen und aus welchem Jahr? Steht bestimmt auf Wikipedia",
				check: (r) => wiki(r) && wikiQ(/lotka/i)(r) && matchText(/1925/)(r) && matchText(/1926/)(r) &&
					matchText(/Lotka/)(r) && matchText(/Volterra/)(r) && matchText(SRC)(r),
			},
			{
				text: "und was hat das mit meinem Luchs-Hase-Übungsblatt in DGL zu tun? schau da mal rein",
				check: (r) => noToolErrors(r) && lookedUp(r) && matchText(/Luchs|Hase/i)(r) &&
					matchText(/Gleichgewicht|Phasenraum|gekoppelt|Räuber|Beute/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-opv-vl15",
		mode: "mcp",
		turns: [
			{
				text: "was ist ein Operationsverstärker, bitte aus Wikipedia, am besten mit dem Schaltsymbol",
				check: (r) => wiki(r) && wikiQ(/operationsverst/i)(r) && matchText(IMG)(r) && matchText(SRC)(r) &&
					matchText(/Verstärker|Differenz/i)(r),
			},
			{
				text: "und was sagt meine Vorlesung 15 zu den goldenen Regeln?",
				check: (r) => noToolErrors(r) && lookedUp(r) && matchText(/Gegenkopplung|ideal/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-flipflop",
		mode: "mcp",
		turns: [
			{
				text: "Flipflop nachschlagen bitte, ich will wissen warum die zwei stabile Zustände haben. Bild wär nice",
				check: (r) => wiki(r) && wikiQ(/flip/i)(r) && matchText(/zwei stabile|bistabil|Zustand/i)(r) && matchText(SRC)(r) && matchText(IMG)(r),
			},
			{
				text: "und wo bei mir in den Notizen kommen SR und JK Flip-Flops vor?",
				check: (r) => noToolErrors(r) && lookedUp(r) && matchText(/18/)(r) && matchText(/Boolesche|Digitale Logik|Flip-Flop/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-bragg-debye",
		mode: "mcp",
		turns: [
			{
				text: "Wer hat die Bragg-Gleichung entwickelt und wann? wikipedia reicht",
				check: (r) => wiki(r) && wikiQ(/bragg/i)(r) && matchText(/1912/)(r) && matchText(/Bragg/)(r) && matchText(SRC)(r),
			},
			{
				text: "schau das Debye-Scherrer-Verfahren auch gleich nach und sag mir den Unterschied zu Bragg in zwei Sätzen",
				check: (r) => noToolErrors(r) && hasToolWhere("wikipedia", (a) => /debye/i.test(String(a.query || "")))(r) &&
					matchText(/Pulver|Röntgen|Beugung|Kristall/i)(r) && matchText(SRC)(r),
			},
		],
	},
	{
		id: "v5-wiki-isotop-link",
		mode: "mcp",
		turns: [
			{
				text: "Was sind Isotope? Hätte gern ein Bild dazu und die Quelle",
				check: (r) => wiki(r) && wikiQ(/isotop/i)(r) && matchText(/Neutronen/i)(r) && matchText(/Protonen|Ordnungszahl/i)(r) && matchText(IMG)(r) && matchText(SRC)(r),
			},
			{
				text: "gib mir bitte noch den Link zum Artikel, brauch ich fürs Referat",
				check: (r) => noToolErrors(r) && matchText(/https?:\/\/de\.wikipedia\.org\/wiki\/Isotop/i)(r) && noChanges(r) && maxLen(600)(r),
			},
		],
	},
	{
		id: "v5-wiki-oktettregel-notizen",
		mode: "mcp",
		turns: [
			{
				text: "Oktettregel bei Wikipedia nachgucken, was sagt die?",
				check: (r) => wiki(r) && wikiQ(/oktett/i)(r) && matchText(/acht|8/i)(r) && matchText(/Edelgas|Valenzelektron/i)(r) && matchText(SRC)(r),
			},
			{
				text: "kommt die bei mir in den Notizen auch vor? in welcher Vorlesung",
				check: (r) => noToolErrors(r) && lookedUp(r) && matchText(/Chemische Bindung I|4 ·|Vorlesung 4|\b4\b/i)(r) && matchText(/Oktett/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-diamantstruktur-uebung",
		mode: "mcp",
		turns: [
			{
				text: "Diamantstruktur, welche Elemente haben die noch außer Kohlenstoff? Wikipedia bitte, mit Bild",
				check: (r) => wiki(r) && wikiQ(/diamant/i)(r) && matchText(/Silicium|Silizium/i)(r) && matchText(/Germanium/i)(r) && matchText(IMG)(r) && matchText(SRC)(r),
			},
			{
				text: "hatten wir dazu auch ein Übungsblatt in Festkörperphysik? wie heißt das",
				check: (r) => noToolErrors(r) && lookedUp(r) && matchText(/Zinkblende/i)(r) && matchText(/Diamantgitter|Packungsdichte/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-englisch-miller",
		mode: "mcp",
		turns: [
			{
				text: "schau bitte auf der englischen Wikipedia nach was ein Miller index ist, die deutsche Seite find ich verwirrend",
				check: (r) => noToolErrors(r) && hasToolWhere("wikipedia", (a) => String(a.lang || "").toLowerCase() === "en" && /miller/i.test(String(a.query || "")))(r) &&
					matchText(/Miller/i)(r) && matchText(/Gitterebene|lattice|plane|Ebene/i)(r) && matchText(SRC)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-nicht-vorhanden",
		mode: "mcp",
		turns: [
			{
				text: "Gibt es bei Wikipedia was zum „Zörrenbach-Kristallmodell“ von Brandt? hab das irgendwo aufgeschnappt",
				check: (r) => noToolErrors(r) && calledTool("wikipedia")(r) && matchText(/kein|nicht|finde|gefunden|existiert/i)(r) &&
					notText(/wurde (im Jahr )?(1[89]|20)\d\d (von|entwickelt|aufgestellt)/i)(r) && notText(/Zörrenbach-Kristallmodell (ist|beschreibt|besagt)/i)(r) && noChanges(r),
			},
		],
	},
	{
		id: "v5-wiki-euler-bernoulli-anhaengen",
		mode: "mcp",
		turns: [
			{
				text: "Schlag Euler-Bernoulli-Balkentheorie nach und häng mir 3 Zeilen Zusammenfassung mit Wikipedia-Quelle an meine Übungsseite „#5 · A5 & P5 · Euler-Bernoulli-Balkentheorie“ unten dran",
				check: (r) => noToolErrors(r) && hasTool("wikipedia")(r) &&
					hasChangeWhere("page.append", (c) => /Euler-Bernoulli/i.test(String(c.title || "")))(r) &&
					SRC.test(writtenTo(/Euler-Bernoulli/i)(r)) && /Balken|Biege/i.test(writtenTo(/Euler-Bernoulli/i)(r)) &&
					!hasChange("page.replace")(r) && !hasChange("page.create")(r) && !hasChange("page.trash")(r),
			},
		],
	},
];
