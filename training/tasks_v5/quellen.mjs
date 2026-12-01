// v5 · Wissensquellen im Netz (Stand 12/2026): wikidata für exakte Werte, search_papers für Forschung,
// wikipedia mit section (Details) und site=wikibooks (Lehrbuch). Dazu Gegenproben: Grundlagen ohne Fachartikel.
// Werte: CODATA-2018-Konstanten (exakt seit SI-Reform 2019) und gut belegte Lebensdaten – Regexe lassen Schreibweisen offen.
import { hasTool, calledTool, hasToolWhere, hasChangeWhere, countCreatedCards,
	noToolErrors, noChanges, nonEmpty, maxLen, matchText } from "../task_helpers.mjs";

const wd = (r) => hasTool("wikidata")(r) && noChanges(r);
const papers = (r) => hasTool("search_papers")(r) && noChanges(r);
const DOI = /10\.\d{4,9}\/\S+|doi\.org/i;
const doiCount = (r) => (String(r.text || "").match(/10\.\d{4,9}\/[^\s)\]]+/g) || []).length;
const noPapers = (r) => !calledTool("search_papers")(r);
const section = (re) => hasToolWhere("wikipedia", (a) => re.test(String(a.section || "")));
const books = hasToolWhere("wikipedia", (a) => a.site === "wikibooks");
const SRC = /wikipedia|wikibooks/i;

export default [
	// ───────── wikidata: exakte Werte ─────────
	{
		id: "v5-quellen-wd-elementarladung",
		mode: "mcp",
		turns: [
			{
				text: "wie groß ist die Elementarladung genau? brauch den exakten Wert fürs Protokoll",
				check: (r) => wd(r) && matchText(/1[,.]602\s*176\s*634/)(r) && matchText(/C\b|Coulomb/)(r),
			},
			{
				text: "und die Elektronenmasse?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/9[,.]109\s*383/)(r) && matchText(/kg|Kilogramm/i)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-boltzmann",
		mode: "mcp",
		turns: [
			{
				text: "Boltzmann-Konstante, exakter Wert mit Einheit bitte",
				check: (r) => wd(r) && matchText(/1[,.]380\s*649/)(r) && matchText(/J\s*\/\s*K|J·K|J\s*K\^?\{?-1|Joule pro Kelvin/i)(r),
			},
			{
				text: "rechne mir damit kT bei 300 K in eV aus",
				// 1,380649e-23 · 300 / 1,602176634e-19 ≈ 0,02585 eV
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0[,.]025[89]|25[,.][89]\s*meV|0[,.]026/)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-avogadro",
		mode: "mcp",
		turns: [
			{
				text: "Avogadro-Konstante, was ist der aktuelle exakte Wert?",
				check: (r) => wd(r) && matchText(/6[,.]022\s*140\s*76/)(r) && matchText(/mol/)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-planck-karte",
		mode: "mcp",
		turns: [
			{
				text: "Plancksches Wirkungsquantum, genauer Wert?",
				check: (r) => wd(r) && matchText(/6[,.]626\s*070\s*15/)(r) && matchText(/J\s*·?\s*s|Js|Joulesekunde/i)(r),
			},
			{
				text: "mach mir dazu eine Karteikarte",
				check: (r) => noToolErrors(r) && countCreatedCards(r) === 1 &&
					hasChangeWhere("card.create", (c) => /6[,.]626/.test(JSON.stringify(c.cards || c)))(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-lichtgeschwindigkeit",
		mode: "mcp",
		turns: [
			{
				text: "Lichtgeschwindigkeit im Vakuum exakt in m/s?",
				check: (r) => wd(r) && matchText(/299\s*792\s*458|299[.,]792[.,]458/)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-euler-geburt",
		mode: "mcp",
		turns: [
			{
				text: "an welchem Tag wurde Leonhard Euler geboren und wo?",
				check: (r) => wd(r) && matchText(/15\.\s*(April|0?4\.)[^\n]{0,20}1707/i)(r) && matchText(/Basel/)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-pauli-geburt",
		mode: "mcp",
		turns: [
			{
				text: "Wolfgang Pauli – Geburtsdatum und Geburtsort?",
				check: (r) => wd(r) && matchText(/25\.\s*(April|0?4\.)[^\n]{0,20}1900/i)(r) && matchText(/Wien/)(r),
			},
			{
				text: "und wofür hat er den Nobelpreis bekommen?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/Ausschlie(ß|ss)ungsprinzip|Pauli-Prinzip|Pauli-Verbot/i)(r) && matchText(/1945/)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-cauchy",
		mode: "mcp",
		turns: [
			{
				text: "Wann haben Augustin-Louis Cauchy gelebt? Geburts- und Todesjahr reicht",
				check: (r) => wd(r) && matchText(/1789/)(r) && matchText(/1857/)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-silizium-schmelz",
		mode: "mcp",
		turns: [
			{
				text: "Schmelzpunkt von Silizium? genaue Zahl",
				check: (r) => wd(r) && matchText(/141[0-4]\s*°?\s*C|168[0-7]\s*K/)(r),
			},
		],
	},
	{
		id: "v5-quellen-wd-vs-wiki",
		mode: "mcp",
		turns: [
			{
				text: "Was ist eigentlich die Feinstrukturkonstante, anschaulich erklärt? Kein Zahlenwert nötig",
				// Erklärung → wikipedia oder Wissen, kein wikidata nötig
				check: (r) => noToolErrors(r) && noChanges(r) && !calledTool("wikidata")(r) && !calledTool("search_papers")(r) &&
					matchText(/elektromagnetisch|Wechselwirkung|Kopplung/i)(r) && nonEmpty(150)(r),
			},
			{
				text: "und jetzt doch den genauen Wert",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0[,.]007\s*297|1\s*\/\s*137[,.]03/)(r),
			},
		],
	},

	// ───────── search_papers: Forschung ─────────
	{
		id: "v5-quellen-papers-perowskit",
		mode: "mcp",
		turns: [
			{
				text: "für mein Seminar: such mir 3 neuere Fachartikel zur Langzeitstabilität von Perowskit-Solarzellen, mit DOI",
				check: (r) => papers(r) && hasToolWhere("search_papers", (a) => /perovskite|perowskit/i.test(String(a.query || "")))(r) &&
					doiCount(r) >= 3,
			},
			{
				text: "fass mir den ersten in 3 Sätzen zusammen",
				check: (r) => noToolErrors(r) && noChanges(r) && nonEmpty(120)(r) && maxLen(1200)(r) && matchText(/perovskit|perowskit|stabil/i)(r),
			},
		],
	},
	{
		id: "v5-quellen-papers-2d-materialien",
		mode: "mcp",
		turns: [
			{
				text: "Gibt es Forschung zu Graphen-Transistoren ab 2020? zwei Paper mit Jahr und Link reichen",
				check: (r) => papers(r) && hasToolWhere("search_papers", (a) => /graphene|graphen/i.test(String(a.query || "")) && Number(a.year_from) >= 2019)(r) &&
					matchText(/20(2\d)/)(r) && matchText(DOI)(r),
			},
		],
	},
	{
		id: "v5-quellen-papers-runge-kutta",
		mode: "mcp",
		turns: [
			{
				text: "ich schreib eine Hausarbeit über adaptive Schrittweitensteuerung bei Runge-Kutta-Verfahren, finde mir wissenschaftliche Quellen",
				check: (r) => papers(r) && hasToolWhere("search_papers", (a) => /runge|adaptive|step\s*size/i.test(String(a.query || "")))(r) &&
					matchText(DOI)(r) && nonEmpty(150)(r),
			},
			{
				text: "leg mir eine Seite „Quellen Hausarbeit RK“ mit den Titeln und DOIs an",
				check: (r) => noToolErrors(r) && hasChangeWhere("page.create", (c) => /quellen/i.test(String(c.title || "")) && /10\.\d{4,9}\//.test(String(c.content || "")))(r),
			},
		],
	},
	{
		id: "v5-quellen-papers-freies-pdf",
		mode: "mcp",
		turns: [
			{
				text: "suche aktuelle Forschungsartikel zu Festkörperbatterien, am liebsten welche mit frei verfügbarem PDF",
				check: (r) => papers(r) && hasToolWhere("search_papers", (a) => /solid.?state|festkörper/i.test(String(a.query || "")))(r) &&
					matchText(/pdf|frei|open access/i)(r) && matchText(DOI)(r),
			},
		],
	},
	{
		id: "v5-quellen-papers-nicht-grundlagen",
		mode: "mcp",
		turns: [
			{
				text: "Was ist das ohmsche Gesetz? kurz bitte",
				check: (r) => noToolErrors(r) && noChanges(r) && noPapers(r) && !calledTool("wikidata")(r) &&
					matchText(/U\s*=\s*R\s*·?\s*I|U\s*=\s*R\s*\\cdot\s*I|U = RI|R\s*=\s*U\s*\/\s*I/i)(r) && maxLen(900)(r),
			},
		],
	},
	{
		id: "v5-quellen-papers-nicht-pn",
		mode: "mcp",
		turns: [
			{
				text: "erklär mir nochmal wie ein pn-Übergang funktioniert, Raumladungszone und so",
				check: (r) => noToolErrors(r) && noChanges(r) && noPapers(r) &&
					matchText(/Raumladungszone|Verarmungszone/i)(r) && matchText(/Diffusion|Rekombination/i)(r),
			},
		],
	},

	// ───────── wikipedia: Abschnitte und Wikibooks ─────────
	{
		id: "v5-quellen-wiki-transistor-geschichte",
		mode: "mcp",
		turns: [
			{
				text: "Was steht bei Wikipedia zur Geschichte des Transistors? Wer hat den ersten gebaut?",
				check: (r) => hasTool("wikipedia")(r) && noChanges(r) && section(/geschicht|histor/i)(r) &&
					matchText(/Bardeen|Brattain|Shockley|Bell/i)(r) && matchText(/194[78]/)(r) && matchText(SRC)(r),
			},
		],
	},
	{
		id: "v5-quellen-wiki-hall-anwendungen",
		mode: "mcp",
		turns: [
			{
				text: "Wofür wird der Hall-Effekt in der Praxis eingesetzt? schau in den Anwendungen bei Wikipedia nach",
				check: (r) => hasTool("wikipedia")(r) && noChanges(r) && section(/anwend|verwend|nutz/i)(r) &&
					matchText(/Sensor|Magnetfeld|Strommess/i)(r) && matchText(SRC)(r),
			},
		],
	},
	{
		id: "v5-quellen-wiki-bloch-abschnitt",
		mode: "mcp",
		turns: [
			{
				text: "Was ist das Bloch-Theorem? Erst kurz die Einleitung, dann will ich die Details aus dem passenden Abschnitt",
				check: (r) => hasTool("wikipedia")(r) && noChanges(r) && section(/.+/)(r) &&
					matchText(/periodisch|Gitter|Blochwelle|Bloch-Welle/i)(r) && matchText(SRC)(r),
			},
		],
	},
	{
		id: "v5-quellen-wikibooks-laplace",
		mode: "mcp",
		turns: [
			{
				text: "Gibt es bei Wikibooks ein Lehrbuch zur Laplace-Transformation? Zeig mir, welche Kapitel es hat",
				check: (r) => books(r) && noChanges(r) && matchText(/Kapitel|Abschnitt|Inhalt/i)(r) && matchText(/wikibooks/i)(r),
			},
		],
	},
	{
		id: "v5-quellen-wikibooks-dgl-uebung",
		mode: "mcp",
		turns: [
			{
				text: "such mir auf Wikibooks Übungsaufgaben zu linearen Differentialgleichungen erster Ordnung",
				check: (r) => books(r) && noChanges(r) && matchText(/Differentialgleichung|DGL/i)(r) && matchText(/wikibooks/i)(r),
			},
			{
				text: "nimm eine davon und rechne sie mir Schritt für Schritt vor",
				check: (r) => noToolErrors(r) && noChanges(r) && nonEmpty(250)(r) && matchText(/e\^|exp|Integrat|homogen|Variation/i)(r),
			},
		],
	},
];
