// v5-Aufgaben: gründlich lesen (Info auf Unterseiten, in Spalten/Datenbank-Einträgen, weit hinten auf langen Seiten,
// über mehrere Seiten verteilt). Etwa jede zehnte Aufgabe fragt nach etwas, das wirklich nicht in den Notizen steht.
// Fakten aus den echten Seiten: „Semester 3“, „Elektronik – …“ (+ 🧪 Praktikum, Lab 2–5, Arbeitsblatt Lab 2, 🎯 Klausurvorbereitung,
// 📝 Lernzettel, Skript, VL 17/22), „Differentialgleichungen“ (+ VL 3/13), „Kontinuumsmechanik“ (+ VL 5, Übung 6),
// „Festkörperphysik“ (+ Übung 6), „Allgemeine und Anorganische Chemie“ (+ VL 6/7).
// Bewusst NICHT verwendet (Test-Leak): Lab-1-Abgabe/Report-Termine, DGL-Klausurtermin/Hilfsmittel, DGL Blatt 04,
// FKP-Übungsgruppe, Elektronik-Klausur im Februar.

import { hasTool, matchText, notText, noChanges, noToolErrors } from "../task_helpers.mjs";

// Mindestens ein Lese-Werkzeug wurde benutzt.
const gelesen = (r) => ["read_pages", "search", "list_pages", "get_context"].some((n) => hasTool(n)(r));
// Nur gelesen, nichts geändert, keine Werkzeugfehler.
const ok = (r) => noToolErrors(r) && noChanges(r);
// Zusätzlich: es wurde wirklich nachgeschlagen.
const lies = (r) => ok(r) && gelesen(r);
const alle = (...fns) => (r) => fns.every((f) => f(r));
const t = (re) => matchText(re);

export default [
	// 1 · Quiz, Abzüge, Punktezusammensetzung (🧪 Praktikum)
	{
		id: "v5-gruendlich-prakt-quiz-abzug",
		mode: "mcp",
		turns: [
			{
				text: "was passiert eigentlich im Elektronik-Praktikum wenn ich ein Quiz verpasse? wie viel Punkte kostet das",
				check: alle(lies, t(/(-|minus)\s*5/i)),
			},
			{
				text: "und wie viel Abzug gibts im Bericht für Screenshots oder Handyfotos?",
				check: alle(ok, t(/(-|minus)\s*2|2\s*(P\b|Punkte)|zwei\s*Punkte/i)),
			},
			{
				text: "Wie viele Punkte kann man pro Lab maximal holen und woraus setzt sich das zusammen?",
				check: alle(ok, t(/20/), t(/Quiz/i), t(/Form/i), t(/Inhalt/i)),
			},
		],
	},

	// 2 · Lab 3: Punkte je Abschnitt und Umrechnungsfaktor (Unterseite „Lab 3 · MOSFETs“)
	{
		id: "v5-gruendlich-lab3-rohpunkte",
		mode: "mcp",
		turns: [
			{
				text: "Bei Lab 3 (MOSFET): wie viele Punkte bringt die Simulation im Teil 3.2.1 und wie werden die Rohpunkte am Ende in Inhaltspunkte umgerechnet?",
				check: alle(lies, t(/13/), t(/0[,.]2/)),
			},
			{
				text: "ok und wie ist das bei Lab 4 mit der Umrechnung?",
				check: alle(ok, t(/0[,.]4/), t(/25/)),
			},
			{
				text: "wieso zählt da jeder halbe Punkt mehr?",
				check: alle(ok, t(/0[,.]4|Faktor/i), t(/Einleitung|Fazit|halbe/i)),
			},
		],
	},

	// 3 · Lab 4: Teilpunkte der Abschnitte
	{
		id: "v5-gruendlich-lab4-teilpunkte",
		mode: "mcp",
		turns: [
			{
				text: "Wie viele Punkte gibts bei Lab 4 für die Messung zur LED-Verlustleistung?",
				check: alle(lies, t(/5[,.]5/)),
			},
			{
				text: "und für die Simulation davon?",
				check: alle(ok, t(/3[,.]5/)),
			},
			{
				text: "Was ist bei der Transimpedanz-Messung drin und wie viel ist das wert?",
				check: alle(ok, t(/I_?pd|Transimpedanz|4\.4\.2/i), t(/(?<![\d,.])3(?![\d,.])/)),
			},
		],
	},

	// 4 · Lab 5 (Digital): Programm, Bestehensgrenze; Vergleich mit Analog
	{
		id: "v5-gruendlich-lab5-logisim",
		mode: "mcp",
		turns: [
			{
				text: "Welches Programm brauch ich fürs Digital-Lab und wo kriege ich das her?",
				check: alle(lies, t(/Logisim/i), t(/Java|\.?jar/i)),
			},
			{
				text: "Ab wie vielen Punkten besteh ich das Digital-Lab?",
				check: alle(ok, t(/12[,.]5/)),
			},
			{
				text: "und bei den analogen?",
				check: alle(ok, t(/10/), t(/50/), t(/80/)),
			},
		],
	},

	// 5 · Lab 2 → Unterseite Arbeitsblatt (Aufgaben, Rechenwege)
	{
		id: "v5-gruendlich-lab2-arbeitsblatt",
		mode: "mcp",
		turns: [
			{
				text: "Was muss ich bei Lab 2 noch alles machen? Gibts da irgendwo ein Arbeitsblatt dazu?",
				check: alle(lies, t(/Arbeitsblatt/i), t(/Simulation|Stromquelle|Bericht/i)),
			},
			{
				text: "Was soll ich im Arbeitsblatt bei Aufgabe 3 machen?",
				check: alle(ok, t(/Early/i), t(/Steigung|V_?A|1[,.]521|Kurve/i)),
			},
			{
				text: "Wie viele Aufgaben hat das Blatt insgesamt?",
				check: alle(ok, t(/(?<![\d,.])8(?![\d,.])|acht/i)),
			},
		],
	},

	// 6 · Lab 2: was im Bericht begründet werden soll + Ablageort
	{
		id: "v5-gruendlich-lab2-begruenden",
		mode: "mcp",
		turns: [
			{
				text: "Was muss ich im Lab-2-Bericht alles begründen? Steht irgendwo auf der Seite zu Lab 2.",
				check: alle(lies, t(/9\s*V/), t(/4[,.]52/), t(/Offset|8\s*mV/i)),
			},
			{
				text: "wo liegen eigentlich meine Messdaten dazu",
				check: alle(ok, t(/Lab 2 - Bipolars|Laborbuch|3_Semester/i)),
			},
		],
	},

	// 7 · Lab 2: Stand der Simulationen
	{
		id: "v5-gruendlich-lab2-offen",
		mode: "mcp",
		turns: [
			{
				text: "Welche Simulationen sind bei Lab 2 noch nicht fertig?",
				check: alle(lies, t(/2\.3\.1|Verstärker/i), t(/2\.4\.1|Stromquelle/i), t(/V_?DD|Sweep/i)),
			},
			{
				text: "und wann hab ich dafür gemessen?",
				check: alle(ok, t(/25\.\s*0?11|25\. November/)),
			},
		],
	},

	// 8 · Praktikum-Tabelle (Spalten/Einträge): Partner, Status, Teil
	{
		id: "v5-gruendlich-prakt-tabelle",
		mode: "mcp",
		turns: [
			{
				text: "Mit wem mach ich das Elektronik-Praktikum und in welchem Status ist Lab 2 gerade?",
				check: alle(lies, t(/David/), t(/In Arbeit/i)),
			},
			{
				text: "Welches Lab gehört zum digitalen Teil?",
				check: alle(ok, t(/Lab 5|Digitale Schaltungen/i)),
			},
			{
				text: "Und wie viele Labs hab ich noch gar nicht angefangen?",
				check: alle(ok, t(/(?<![\d,.])3(?![\d,.])|drei/i)),
			},
		],
	},

	// 9 · Berichtsformat
	{
		id: "v5-gruendlich-prakt-bericht-format",
		mode: "mcp",
		turns: [
			{
				text: "Wie muss die Datei vom Praktikumsbericht heißen und wo lade ich die hoch?",
				check: alle(lies, t(/Matr/i), t(/ILIAS/), t(/pdf/i)),
			},
			{
				text: "wie lang darf der Bericht sein und welche Schrift?",
				check: alle(ok, t(/10\s*Seiten/i), t(/Serif/i)),
			},
			{
				text: "Plots in Excel okay?",
				check: alle(ok, t(/nein|kein|nicht/i), t(/Python/i)),
			},
		],
	},

	// 10 · Kontakt bei Koffer-Defekt
	{
		id: "v5-gruendlich-prakt-koffer",
		mode: "mcp",
		turns: [
			{
				text: "Mein Messkoffer fürs Praktikum ist kaputt, an wen schreib ich da?",
				check: alle(lies, t(/mkeller@imtek\.de/i)),
			},
			{
				text: "und wo find ich die Tutorials und die Anleitung?",
				check: alle(ok, t(/ILIAS/), t(/Instructions|Lab introduction|Tutorials/i)),
			},
		],
	},

	// 11 · Pause im Zeitplan + Quiz-/Messfenster Lab 3
	{
		id: "v5-gruendlich-prakt-pause",
		mode: "mcp",
		turns: [
			{
				text: "gibts im Praktikum über Weihnachten eine Pause?",
				check: alle(lies, t(/21\.\s*0?12/), t(/10\.\s*0?1/)),
			},
			{
				text: "wann ist das Quiz für Lab 3 und ab wann darf ich messen?",
				check: alle(ok, t(/30\.\s*0?11/), t(/0?7\.\s*0?12/)),
			},
		],
	},

	// 12 · DGL-Seite offen: Lern-Merkliste + Feedback (Blatt 02)
	{
		id: "v5-gruendlich-dgl-merkliste",
		mode: "app",
		workspacePage: "Differentialgleichungen",
		turns: [
			{
				text: "Was hatte ich mir hier noch als ungeübt vor der Klausur notiert?",
				check: alle(lies, t(/integrierende[rn]?\s*Faktor/i), t(/Oszillator/i)),
			},
			{
				text: "Welches Feedback gabs für Blatt 02 und wie viele Punkte hatte ich?",
				check: alle(ok, t(/18/), t(/KI/), t(/Titel/i)),
			},
		],
	},

	// 13 · DGL: Matrix-Kanal, Vorlesungsort, Skript extern
	{
		id: "v5-gruendlich-dgl-orga",
		mode: "mcp",
		turns: [
			{
				text: "wo kann ich mich mit den anderen aus DGL austauschen, gibts nen Chat? und in welchem Raum ist die Vorlesung?",
				check: alle(lies, t(/Matrix/i), t(/082/), t(/00\s*006/)),
			},
			{
				text: "Wo gibts das Skript zur Vorlesung?",
				check: alle(ok, t(/pastewka\.github\.io|GitHub/i)),
			},
		],
	},

	// 14 · DGL VL 3: Klausurfallen (weiter hinten auf langer Seite)
	{
		id: "v5-gruendlich-dgl-oszillator-fallen",
		mode: "mcp",
		turns: [
			{
				text: "In meiner DGL-Vorlesung zum gedämpften Oszillator – was sind da die typischen Klausurfallen?",
				check: alle(lies, t(/Resonanzfrequenz|ω_?R|Frequenzverwechslung/i), t(/Faktor\s*2|2\s*(γ|\\?gamma)/i)),
			},
			{
				text: "Wie war nochmal der aperiodische Grenzfall, was darf man da nicht vergessen?",
				check: alle(ok, t(/t\b/), t(/linear unabhängig|Term|c_?2/i)),
			},
		],
	},

	// 15 · DGL VL 3: Spalten (Datum, Relevanz, Folien)
	{
		id: "v5-gruendlich-dgl-vl3-spalten",
		mode: "mcp",
		turns: [
			{
				text: "Wann war die DGL-Vorlesung zum gedämpften Oszillator und wie klausurrelevant hab ich die eingestuft?",
				check: alle(lies, t(/0?4\.\s*0?11/), t(/hoch/i)),
			},
			{
				text: "wie viele Folien waren das?",
				check: alle(ok, t(/25/)),
			},
		],
	},

	// 16 · DGL VL 13: Themen, Termin, Standardverfahren
	{
		id: "v5-gruendlich-dgl-vl13",
		mode: "mcp",
		turns: [
			{
				text: "Wann ist die DGL-Vorlesung zur Zeitschrittkontrolle und welche Themen kommen da dran?",
				check: alle(lies, t(/0?3\.\s*0?2\.?|3\.\s*Februar/i), t(/Radau|BDF/i), t(/RK45|RK23|Van-der-Pol/i)),
			},
			{
				text: "Welches Verfahren nimmt solve_ivp standardmäßig?",
				check: alle(ok, t(/RK45|Dormand/i)),
			},
			{
				text: "und bei steifen Problemen?",
				check: alle(ok, t(/Radau|BDF/i)),
			},
		],
	},

	// 17 · DGL VL 13: Sicherheitsfaktor (Detail weiter hinten)
	{
		id: "v5-gruendlich-dgl-sicherheitsfaktor",
		mode: "mcp",
		turns: [
			{
				text: "Welchen Sicherheitsfaktor nehm ich bei der Schrittweitenanpassung in den DGL-Notizen zur Zeitschrittkontrolle?",
				check: alle(lies, t(/0[,.]85/), t(/0[,.]9/)),
			},
			{
				text: "Wann wird ein Schritt eigentlich verworfen?",
				check: alle(ok, t(/E\s*>\s*1|größer als 1|über 1/i), t(/verworfen|wiederholt|abgelehnt/i)),
			},
		],
	},

	// 18 · KM Hauptseite: Literatur, Gastvorträge, Altklausuren
	{
		id: "v5-gruendlich-km-literatur",
		mode: "app",
		workspacePage: "Kontinuumsmechanik",
		turns: [
			{
				text: "Welche Bücher werden für die Vorlesung empfohlen und welche Gastvorträge sind geplant?",
				check: alle(lies, t(/Gross|Hauger/), t(/Topologie/i), t(/Recycling|Werkstoffprüfung/i)),
			},
			{
				text: "und wo liegen die Altklausuren?",
				check: alle(ok, t(/Kladaba/i)),
			},
		],
	},

	// 19 · KM Übung 6 (Spalten + lange Seite): Abgabeaufgabe, Termin, Aufgabe 4
	{
		id: "v5-gruendlich-km-blatt6",
		mode: "mcp",
		turns: [
			{
				text: "Was ist bei Kontinuumsmechanik auf Blatt 6 die Abgabe-Aufgabe und wie viele Punkte gibts?",
				check: alle(lies, t(/Querkraft/i), t(/10/)),
			},
			{
				text: "Bis wann muss ich das abgeben?",
				check: alle(ok, t(/0?6\.\s*0?12/)),
			},
			{
				text: "was wird in Aufgabe 4 auf dem Blatt gefragt?",
				check: alle(ok, t(/Kräftepaar/i), t(/Momenten/i)),
			},
		],
	},

	// 20 · KM VL 5 (nur Spalten, Seiteninhalt leer)
	{
		id: "v5-gruendlich-km-v05",
		mode: "mcp",
		turns: [
			{
				text: "Wann war die Kontinuumsmechanik-Vorlesung Nr. 5 und welche Themen standen da an?",
				check: alle(lies, t(/23\.\s*0?11/), t(/Schnittgrößen/i)),
			},
			{
				text: "hab ich die schon zusammengefasst?",
				check: alle(ok, t(/offen|noch nicht|nicht (zusammengefasst|aufgearbeitet)/i)),
			},
		],
	},

	// 21 · Chemie VL 6/7 (Spalten)
	{
		id: "v5-gruendlich-chem-vl-themen",
		mode: "mcp",
		turns: [
			{
				text: "Was kommt in der Chemie-Vorlesung zu Molekülgeometrien dran?",
				check: alle(lies, t(/VSEPR/i), t(/Hybridisierung/i)),
			},
			{
				text: "und bei der zu Wasserstoff?",
				check: alle(ok, t(/Elektrolyse/i), t(/Steam/i)),
			},
			{
				text: "Hab ich die beiden schon zusammengefasst?",
				check: alle(ok, t(/offen|noch nicht|nicht/i)),
			},
		],
	},

	// 22 · Chemie Hauptseite: Termine, Nachtermin-Joker, Tutorat-Anmeldung
	{
		id: "v5-gruendlich-chem-klausur",
		mode: "mcp",
		turns: [
			{
				text: "Wann schreib ich die Chemie-Klausur und gibts einen Nachtermin?",
				check: alle(lies, t(/23\.\s*0?2/), t(/14\.\s*0?4/)),
			},
			{
				text: "Ist das Chemie eine normale Prüfungsleistung?",
				check: alle(ok, t(/Studienleistung|SL\b/i)),
			},
			{
				text: "Wo melde ich mich für das Chemie-Tutorat an?",
				check: alle(ok, t(/HISinOne/i)),
			},
		],
	},

	// 23 · Chemie: Kontakt + Lehrbücher
	{
		id: "v5-gruendlich-chem-kontakt",
		mode: "mcp",
		turns: [
			{
				text: "An wen kann ich Orga-Fragen zu Chemie-Tutorat und Klausur schicken?",
				check: alle(lies, t(/aacnf@ac\.uni-freiburg\.de/i)),
			},
			{
				text: "Welche Lehrbücher sind empfohlen?",
				check: alle(ok, t(/Mortimer|Binnewies/i)),
			},
		],
	},

	// 24 · Wochenplan (Semester 3): Do/Fr, Mi
	{
		id: "v5-gruendlich-woche-do-fr",
		mode: "mcp",
		turns: [
			{
				text: "Was hab ich donnerstags und freitags in der Uni?",
				check: alle(lies, t(/Chemie/i), t(/Biologie/i), t(/12[:.]15/)),
			},
			{
				text: "und mittwochs?",
				check: alle(ok, t(/Differentialgleichungen|DGL/i), t(/14[:.]15/)),
			},
		],
	},

	// 25 · Semester 3: welche Prüfungen sind Wiederholungsversuche
	{
		id: "v5-gruendlich-versuche",
		mode: "mcp",
		turns: [
			{
				text: "Bei welchen Fächern in diesem Semester bin ich schon im zweiten oder dritten Versuch?",
				check: alle(lies, t(/Programmierung/i), t(/3\.?\s*Versuch|dritte/i), t(/Elektrotechnik/i), t(/2\.?\s*Versuch|zweite/i)),
			},
			{
				text: "wer prüft Elektrotechnik?",
				check: alle(ok, t(/Stieglitz/i)),
			},
		],
	},

	// 26 · FKP: Anwesenheit (Hauptseite + Semesterübersicht)
	{
		id: "v5-gruendlich-fkp-anwesenheit",
		mode: "app",
		workspacePage: "Festkörperphysik",
		turns: [
			{
				text: "Wie oft muss ich insgesamt noch in die Übung gehen, damit die Anwesenheit reicht?",
				check: alle(lies, t(/(?<![\d,.])6(?![\d,.])|sechs/i)),
			},
			{
				text: "und wie oft war ich schon da?",
				check: alle(ok, t(/(?<![\d,.])1(?![\d,.])|einmal|ein Mal/i)),
			},
			{
				text: "Wie viel Zeit pro Woche soll ich für Nacharbeit und Blatt einplanen?",
				check: alle(ok, t(/5\s*(h|Std|Stunden)/i)),
			},
		],
	},

	// 27 · Skript (380 Seiten, Heft): Literatur
	{
		id: "v5-gruendlich-skript-literatur",
		mode: "mcp",
		turns: [
			{
				text: "Welche englischen Bücher empfiehlt der Dozent im Elektronik-Skript?",
				check: alle(lies, t(/Sedra/i), t(/Horowitz/i)),
			},
			{
				text: "Und wie berechnet sich die Kursnote, zählt da das Praktikum rein?",
				check: alle(ok, t(/Klausur|Exam/i), t(/Pflicht|Studienleistung|nicht|keine/i)),
			},
		],
	},

	// 28 · Skript: Schreibweise
	{
		id: "v5-gruendlich-skript-notation",
		mode: "mcp",
		turns: [
			{
				text: "Wie sollen laut Elektronik-Skript Gleichgrößen und Wechselgrößen geschrieben werden, groß oder klein?",
				check: alle(lies, t(/Groß/i), t(/klein/i)),
			},
			{
				text: "und Komma oder Punkt bei Dezimalzahlen?",
				check: alle(ok, t(/Punkt/i)),
			},
			{
				text: "brauchen Zahlen immer ne Einheit?",
				check: alle(ok, t(/Einheit/i), t(/ja|immer|müssen/i)),
			},
		],
	},

	// 29 · Lernzettel (weit hinten): OPV, MOSFET
	{
		id: "v5-gruendlich-lernzettel-opv-mosfet",
		mode: "mcp",
		turns: [
			{
				text: "Was steht in meinem Elektronik-Lernzettel zu den goldenen Regeln beim OPV?",
				check: alle(lies, t(/Strom|I_?\+/i), t(/V_?\+\s*=\s*V_?-|gleich|identisch/i)),
			},
			{
				text: "und wie ist die Steilheit g_m vom MOSFET dort angegeben?",
				check: alle(ok, t(/K_?n/), t(/√|sqrt/i)),
			},
		],
	},

	// 30 · Klausurvorbereitung (Unterseiten): Umfang, Level 3
	{
		id: "v5-gruendlich-klausur-umfang",
		mode: "mcp",
		turns: [
			{
				text: "Welche Vorlesungen gehören bei meiner Elektronik-Klausurvorbereitung zum Umfang und ist der Digital-Teil dabei?",
				check: alle(lies, t(/1\s*[–-]\s*16/), t(/0?9\.\s*0?12/), t(/kein\w*\s*Digital|Digital\w*\s*(nicht|kein)/i)),
			},
			{
				text: "was ist in Level 3 drin?",
				check: alle(ok, t(/Zener/i), t(/Early|Hybrid/i)),
			},
		],
	},

	// 31 · Level 4 (langes Heft)
	{
		id: "v5-gruendlich-level4",
		mode: "mcp",
		turns: [
			{
				text: "Wie viele Seiten hat das Level-4-Heft in meiner Elektronik-Vorbereitung und woher stammen die Aufgaben?",
				check: alle(lies, t(/18/), t(/Gedächtnis|WS\s*25\/26|Klausur/i)),
			},
			{
				text: "und Level 1, was ist da drin?",
				check: alle(ok, t(/Spannungsteiler/i), t(/Thévenin|Diode/i)),
			},
		],
	},

	// 32 · VL-Spalten (Skriptseiten, Klausurteil) für VL 17 und 22
	{
		id: "v5-gruendlich-skript-seiten",
		mode: "mcp",
		turns: [
			{
				text: "Auf welchen Skriptseiten steht die Vorlesung zu den Zahlensystemen und auf welchen die zu den digitalen Speichern?",
				check: alle(lies, t(/264/), t(/283/), t(/358/), t(/373/)),
			},
			{
				text: "Gehören beide zum Digital-Teil der Klausur?",
				check: alle(ok, t(/Digital/i), t(/ja|beide/i)),
			},
		],
	},

	// 33 · VL 22: DRAM/SRAM (weiter hinten auf der Seite)
	{
		id: "v5-gruendlich-dram",
		mode: "mcp",
		turns: [
			{
				text: "Wie oft muss ein DRAM aufgefrischt werden laut meiner Notiz zu den digitalen Speichern und wie viele Transistoren hat eine SRAM-Zelle?",
				check: alle(lies, t(/10\s*ms/), t(/(?<![\d,.])6(?![\d,.])|sechs/i)),
			},
			{
				text: "Und wie ist die DRAM-Zelle aufgebaut?",
				check: alle(ok, t(/1\s*Transistor|ein\w*\s*Transistor/i), t(/Kondensator/i)),
			},
		],
	},

	// 34 · VL 17: Zweierkomplement, Zahlenbereich, Anwendung
	{
		id: "v5-gruendlich-zweierkomplement",
		mode: "mcp",
		turns: [
			{
				text: "Wie schreibt man −15 im Zweierkomplement mit 8 Bit, hab ich in meiner Notiz zur digitalen Codierung stehen",
				check: alle(lies, t(/1111\s*0001/)),
			},
			{
				text: "und welcher Zahlenbereich geht mit 8 Bit?",
				check: alle(ok, t(/-?\s*128/), t(/127/)),
			},
			{
				text: "Mach das gleiche mal für −20.",
				check: alle(ok, t(/1110\s*1100/)),
			},
		],
	},

	// 35 · FKP Übung 6 (OCR-Heft, mehrere Aufgaben)
	{
		id: "v5-gruendlich-fkp-blatt6",
		mode: "mcp",
		turns: [
			{
				text: "Was ist bei Festkörperphysik auf Blatt 6 in Aufgabe 3 gegeben?",
				check: alle(lies, t(/Oktaeder/i), t(/14[,.]01/), t(/0[,.]36274|3[,.]6274/)),
			},
			{
				text: "Und in Aufgabe 4, um welches Molekül geht es da?",
				check: alle(ok, t(/KCl/), t(/Coulomb/i)),
			},
			{
				text: "Für welches Datum ist das Blatt eingetragen?",
				check: alle(ok, t(/0?8\.\s*0?12/)),
			},
		],
	},

	// 36 · NICHT in den Notizen: FKP-Notenschnitt (Elektronik hat einen, FKP nicht)
	{
		id: "v5-gruendlich-nicht-fkp-schnitt",
		mode: "mcp",
		turns: [
			{
				text: "Wie war der Notenschnitt bei der Festkörperphysik-Klausur im Vorjahr?",
				check: alle(
					lies,
					t(/nicht|keine|kein/i),
					notText(/(Festkörper|FKP)[^\n]{0,60}(Schnitt|Durchschnitt)[^\n]{0,30}[1-4][,.]\d/i),
				),
			},
			{
				text: "und bei Elektronik?",
				check: alle(ok, t(/3[,.]49/), t(/33\s*%/)),
			},
		],
	},

	// 37 · NICHT in den Notizen: Notenschlüssel KM
	{
		id: "v5-gruendlich-nicht-km-notenschluessel",
		mode: "mcp",
		turns: [
			{
				text: "Ab wie viel Prozent bekomm ich in Kontinuumsmechanik eine 1,0?",
				check: alle(
					lies,
					t(/nicht|keine|kein/i),
					notText(/1[,.]0[^\n]{0,40}(9\d|8\d)\s*(%|Prozent)|(9\d|8\d)\s*(%|Prozent)[^\n]{0,40}1[,.]0/i),
				),
			},
			{
				text: "Und wie viel braucht man für die Studienleistung?",
				check: alle(ok, t(/50\s*(%|Prozent)/), t(/rot/i)),
			},
		],
	},

	// 38 · NICHT in den Notizen: KM-Vorlesungsraum (Seite verweist auf HISinOne)
	{
		id: "v5-gruendlich-nicht-km-raum",
		mode: "mcp",
		turns: [
			{
				text: "In welchem Hörsaal ist die Kontinuumsmechanik-Vorlesung?",
				check: alle(
					lies,
					t(/HISinOne|nicht|keine|kein/i),
					notText(/Kontinuumsmechanik[^\n]{0,60}(HS|Hörsaal|Geb\.?|SR)\s*[\d\w]/i),
				),
			},
			{
				text: "Wo sollte ich das dann nachsehen?",
				check: alle(ok, t(/HISinOne/i)),
			},
		],
	},

	// 39 · NICHT in den Notizen: Lab-3-Messwerte (Status „Nicht begonnen“)
	{
		id: "v5-gruendlich-nicht-lab3-messwerte",
		mode: "mcp",
		turns: [
			{
				text: "Welche Messwerte hab ich bei Lab 3 schon aufgenommen?",
				check: alle(
					lies,
					t(/nicht begonnen|noch nicht|keine|kein/i),
					notText(/\d+[,.]\d+\s*(mA|V|µA)/i),
				),
			},
			{
				text: "ab wann darf ich da denn messen?",
				check: alle(ok, t(/0?7\.\s*0?12/)),
			},
		],
	},

	// 40 · KI-Regeln und Plagiat im Praktikum (lange Übersichtsseite, Detail weiter hinten)
	{
		id: "v5-gruendlich-prakt-ki-regeln",
		mode: "mcp",
		turns: [
			{
				text: "Darf ich im Elektronik-Praktikum KI für den Bericht benutzen? Was ist da erlaubt?",
				check: alle(lies, t(/Sprache|Grammatik/i), t(/offenlegen|offengelegt|offenzulegen/i)),
			},
			{
				text: "Und was passiert, wenn ich Plots oder Auswertung mit KI machen lasse?",
				check: alle(ok, t(/-\s*20|minus\s*20/i), t(/nicht bestanden/i)),
			},
			{
				text: "und bei Plagiat von alten Reports?",
				check: alle(ok, t(/-\s*80|minus\s*80/i)),
			},
		],
	},
];
