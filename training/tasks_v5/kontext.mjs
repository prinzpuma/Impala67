// v5-Kategorie "kontext": "Wo war ich stehen geblieben?", offene/letzte Seiten, Lernstand, frühere Chats
// wiederfinden. Nur Chats, die älter sind als der Spielwiesen-Stand vom 21.11.2026 (02.–19.11.).
// Regeln: training/tasks_v5/BRIEF.md
import { hasTool, noToolErrors, noChanges, nonEmpty, maxLen, matchText, notText } from "../task_helpers.mjs";

const ctx = (r) => hasTool("get_context")(r);
const chats = (r) => hasTool("search_chats")(r);

export default [
	// 1. Offene Seite + Lernstand (app)
	{
		id: "v5-kontext-offene-seite-lernstand",
		mode: "app",
		workspacePage: "Festkörperphysik",
		turns: [
			{
				text: "wo war ich eigentlich gerade stehen geblieben? und wie siehts mit meinen karten heute aus",
				check: (r) => noToolErrors(r) && noChanges(r) && ctx(r) && matchText(/festkörper/i)(r) && matchText(/\d/)(r) && nonEmpty(40)(r),
			},
			{
				text: "ok, und nur kurz in einem Satz: wie viele sind insgesamt noch dran?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/\d/)(r) && maxLen(300)(r),
			},
		],
	},
	// 2. Letzte Seiten (mcp)
	{
		id: "v5-kontext-letzte-seiten",
		mode: "mcp",
		turns: [
			{
				text: "Woran habe ich zuletzt gearbeitet? Gib mir die letzten paar Seiten.",
				check: (r) => noToolErrors(r) && noChanges(r) && ctx(r) && nonEmpty(40)(r),
			},
			{
				text: "Mach mal die jüngste davon auf und sag mir in zwei Sätzen, worum es da geht.",
				check: (r) => noToolErrors(r) && noChanges(r) && hasTool("read_pages")(r) && nonEmpty(40)(r),
			},
		],
	},
	// 3. Chat: BJT-Arbeitspunkt vom 09.11.
	{
		id: "v5-kontext-chat-bjt-arbeitspunkt",
		mode: "mcp",
		turns: [
			{
				text: "Ich hab mit dir mal was zu BJT-Arbeitspunkten besprochen, glaub Anfang November. Was war da nochmal der Ablauf?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/0[,.]7/)(r) && matchText(/arbeitspunkt|basis|thévenin|thevenin|spannungsteiler/i)(r),
			},
			{
				text: "Wann war das genau?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0?9\.\s*(11|nov)|2026-11-09|9\. November/i)(r),
			},
		],
	},
	// 4. Chat: offene Karten 08.11.
	{
		id: "v5-kontext-chat-offene-karten",
		mode: "mcp",
		turns: [
			{
				text: "Hatte ich dich nicht mal gefragt, welche Karteikarten ich noch offen hab? Was kam da raus?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/21/)(r) && matchText(/DGL|Übungsblatt|Gleichgewichtsl/i)(r),
			},
		],
	},
	// 5. Chat: Lernfortschritt zurücksetzen
	{
		id: "v5-kontext-chat-fortschritt-zuruecksetzen",
		mode: "app",
		workspacePage: "🧪 Praktikum",
		turns: [
			{
				text: "ich wollte mal den lernfortschritt von einem praktikum-stapel zurücksetzen, was hattest du damals dazu gesagt?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/pro karte|einzeln/i)(r) && matchText(/praktikum/i)(r),
			},
			{
				text: "Okay, dann lass es erstmal. Danke.",
				check: (r) => noChanges(r) && noToolErrors(r),
			},
		],
	},
	// 6. Chat: Gleichgewichtslösung 04.11.
	{
		id: "v5-kontext-chat-gleichgewichtsloesung",
		mode: "mcp",
		turns: [
			{
				text: "Du hattest mir doch mal erklärt, was eine Gleichgewichtslösung ist, mit irgendeinem Zahlenbeispiel. Wie ging das?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/gleichgewicht|fixpunkt|ruhepunkt/i)(r) && matchText(/x\(0\)\s*=\s*3|\b3\b/)(r),
			},
			{
				text: "Und in welchem Chat war das, wann?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0?4\.\s*(11|nov)|2026-11-04|4\. November/i)(r),
			},
		],
	},
	// 7. Chat: Diodenkarte zu lang
	{
		id: "v5-kontext-chat-kleinsignalwiderstand",
		mode: "mcp",
		turns: [
			{
				text: "Ich hatte mal eine Karteikarte, die mir zu lang war, und du hast was zum lokalen Widerstand der Diode erklärt. Such den Chat mal raus.",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/arbeitspunkt|lokal|kleinsignal|steigung/i)(r) && matchText(/hang|steigung|dV|\\mathrm\{d\}|d[VI]/i)(r),
			},
		],
	},
	// 8. Chat: Semesterplanung 06.11.
	{
		id: "v5-kontext-chat-semester-todo",
		mode: "mcp",
		turns: [
			{
				text: "Ich hatte dich am 6.11. gefragt, was ich noch bis Sonntag machen muss. Was war der erste Punkt, den du genannt hast?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) && matchText(/klausur|prüfungsanmeldung|anmeldung/i)(r),
			},
			{
				text: "Mach daraus nichts, ich wollte nur wissen, was da stand.",
				check: (r) => noChanges(r) && noToolErrors(r),
			},
		],
	},
	// 9. Chat: Checkboxen / Formcheck 03.11.
	{
		id: "v5-kontext-chat-lab-checkboxen",
		mode: "app",
		workspacePage: "Lab 2 · Bipolartransistoren",
		turns: [
			{
				text: "In einem früheren Chat ging es um Checkboxen auf den Lab-Seiten und den Formcheck. Worum ging's da?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) && matchText(/formcheck|abzug/i)(r) && matchText(/lab/i)(r) && !/keine (früheren |passenden )?chats/i.test(r.text),
			},
		],
	},
	// 10. Chat: Lastgerade Resümee 02.11.
	{
		id: "v5-kontext-chat-lastgerade",
		mode: "mcp",
		turns: [
			{
				text: "Wir haben mal ein Resümee zu Dioden durchgesprochen, mit Lastgerade. Kannst du mir die Lastgerade nochmal so erklären wie damals?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/lastgerade|load line/i)(r) && matchText(/arbeitspunkt|schnittpunkt|kennlinie/i)(r),
			},
			{
				text: "Kürzer bitte, nur drei Stichpunkte.",
				check: (r) => noChanges(r) && noToolErrors(r) && maxLen(700)(r) && matchText(/lastgerade|schnittpunkt|arbeitspunkt/i)(r),
			},
		],
	},
	// 11. Chat: Karten zu viele 19.11.
	{
		id: "v5-kontext-chat-zu-viele-karten",
		mode: "mcp",
		turns: [
			{
				text: "Ich hab mal geschrieben, dass ich zu viele Karteikarten habe. Wie viele hatte ich da laut dir in den aktiven Stapeln?",
				check: (r) => noToolErrors(r) && noChanges(r) && chats(r) && matchText(/26/)(r),
			},
			{
				text: "Und wie viele davon waren suspendiert?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/\b6\b|sechs/i)(r),
			},
		],
	},
	// 12. Ehrlich: kein Chat zu Lagrange
	{
		id: "v5-kontext-chat-nicht-vorhanden-lagrange",
		mode: "mcp",
		turns: [
			{
				text: "Wir hatten doch mal über Lagrange-Formalismus geschrieben, was hast du da zu den verallgemeinerten Koordinaten gesagt?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/kein|nicht gefunden|nichts|finde.{0,20}nicht|gibt es nicht/i)(r) &&
					notText(/euler-lagrange-gleichung lautet|d\/dt\s*\(?\\?partial/i)(r),
			},
		],
	},
	// 13. Ehrlich: kein Chat zu Brillouin
	{
		id: "v5-kontext-chat-nicht-vorhanden-brillouin",
		mode: "app",
		workspacePage: "Festkörperphysik",
		turns: [
			{
				text: "Hab ich dir mal Fragen zur Brillouin-Zone gestellt? Fass den Chat kurz zusammen.",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) &&
					matchText(/kein|nicht gefunden|nichts|finde.{0,20}nicht|gibt es nicht/i)(r),
			},
			{
				text: "Dann erklär sie mir kurz so, aus dem Kopf.",
				check: (r) => noChanges(r) && noToolErrors(r) && matchText(/wigner|reziprok|k-?raum|wellenvektor/i)(r),
			},
		],
	},
	// 14. Lernstand (mcp), knapp
	{
		id: "v5-kontext-lernstand-knapp",
		mode: "mcp",
		turns: [
			{
				text: "Was liegt bei den Karten heute an? Ganz kurz.",
				check: (r) => noToolErrors(r) && noChanges(r) && ctx(r) && matchText(/\d/)(r) && maxLen(500)(r),
			},
		],
	},
	// 15. Seite offen: was steht da (app, KM)
	{
		id: "v5-kontext-app-km-offen",
		mode: "app",
		workspacePage: "Kontinuumsmechanik",
		turns: [
			{
				text: "Welche Seite hab ich gerade offen, und welche Unterseiten gehören dazu?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && matchText(/kontinuumsmechanik/i)(r) && matchText(/vorlesung/i)(r) && matchText(/übung/i)(r),
			},
			{
				text: "Mach mir eine Liste der Vorlesungen die schon zusammengefasst sind.",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/Einführung/i)(r) && matchText(/Lager/i)(r),
			},
		],
	},
	// 16. Offene Seite Chemie (app)
	{
		id: "v5-kontext-app-chemie-offen",
		mode: "app",
		workspacePage: "Allgemeine und Anorganische Chemie",
		turns: [
			{
				text: "Wo war ich in Chemie stehen geblieben? Welche Vorlesung hab ich zuletzt zusammengefasst?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && hasTool("read_pages")(r) &&
					matchText(/Trends im PSE|Chemische Bindung|Atombau/i)(r),
			},
		],
	},
	// 17. Kombi Kontext + Chats
	{
		id: "v5-kontext-kombi-kontext-und-chats",
		mode: "mcp",
		turns: [
			{
				text: "Gib mir mal einen Überblick: was ist offen, wie steht's bei den Karten, und gab's früher Chats zu Dioden?",
				check: (r) => noToolErrors(r) && noChanges(r) && ctx(r) && chats(r) && matchText(/diode/i)(r) && nonEmpty(80)(r),
			},
			{
				text: "Welcher der Dioden-Chats war der älteste?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/0?2\.\s*(11|nov)|2026-11-0[2-9]|november/i)(r),
			},
		],
	},
	// 18. Chat-Suche: Suchwort tolerant ("Karte zu lang")
	{
		id: "v5-kontext-chat-karte-zu-lang",
		mode: "mcp",
		turns: [
			{
				text: "Such mal den Chat wo ich meinte die Karte sei zu lang. Wie hast du sie vorgeschlagen zu zerlegen?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && chats(r) && matchText(/zwei karten|formel|variablen|zerleg|aufteil/i)(r),
			},
		],
	},
	// 19. Praktikum-Stand ohne Chat (app, Seite offen)
	{
		id: "v5-kontext-app-praktikum-stand",
		mode: "app",
		workspacePage: "🧪 Praktikum",
		turns: [
			{
				text: "wo steh ich beim praktikum? welche labs sind noch nicht angefangen?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && matchText(/Lab 3|MOSFET/i)(r) && matchText(/Lab 4|Operationsverst/i)(r) && matchText(/Lab 5|Digital/i)(r),
			},
			{
				text: "und mit wem mach ich die?",
				check: (r) => noToolErrors(r) && noChanges(r) && matchText(/david/i)(r),
			},
		],
	},
	// 20. Chat-Titel: "hi was muss ich..." -> Termine
	{
		id: "v5-kontext-chat-studienleistungen",
		mode: "mcp",
		turns: [
			{
				text: "Im November hattest du mir mal meine Studienleistungen aufgezählt, Praktikum und so. Wie viele Punkte brauchte ich im Analog-Teil insgesamt?",
				check: (r) =>
					noToolErrors(r) && noChanges(r) && (chats(r) || hasTool("read_pages")(r)) && matchText(/50\s*\/\s*80|50 von 80|50 Punkte/i)(r),
			},
		],
	},
];
