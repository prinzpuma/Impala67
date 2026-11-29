// v5-Aufgaben: Rechnen mit Werten aus echten Seiten (Arbeitsblatt Lab 2, Praktikum-Bewertung, 📝 Lernzettel,
// DGL VL 3/13, FKP Übung 6, VL 17 Zahlensysteme) und selbst vorgegebenen Zahlen. Sollwerte vorab nachgerechnet.
// Bewusst NICHT verwendet (Test-Leak): Lab-1-Abgabe/Report-Termine, DGL-Klausur/Blatt 04, FKP-Übungsgruppe, Emitterschaltung als Wissenskette.

import { hasTool, matchText, noChanges, noToolErrors } from "../task_helpers.mjs";

const ok = (r) => noToolErrors(r) && noChanges(r);
const alle = (...fns) => (r) => fns.every((f) => f(r));
const t = (re) => matchText(re);
const lesen = hasTool("read_pages");
const rechnen = hasTool("calculate");
// Lese-Werkzeug irgendeiner Art (Suche statt Seitenaufruf ist auch okay).
const gelesen = (r) => ["read_pages", "search", "list_pages"].some((n) => hasTool(n)(r));

export default [
	// 1 · Lab 2, Aufgabe 4: Verstärkung in dB aus Amplituden
	{
		id: "v5-rechnen-lab2-verstaerkung-db",
		mode: "mcp",
		turns: [
			{
				text: "Im Arbeitsblatt zu Lab 2 steht bei Aufgabe 4 die Amplitudenmessung. Rechne mir bitte die Verstärkung in dB für den Fall R48 aus.",
				check: alle(ok, gelesen, rechnen, t(/42[,.]1\d?\s*dB/i)),
			},
			{
				text: "und für R51?",
				check: alle(ok, rechnen, t(/35[,.]3\d?\s*dB/i)),
			},
			{
				text: "Wie groß ist der Unterschied zwischen den beiden in dB?",
				check: alle(ok, t(/6[,.]7\d?\s*dB/i)),
			},
		],
	},

	// 2 · Lab 2, Aufgabe 5: Phase aus Zeitverschiebung
	{
		id: "v5-rechnen-lab2-phase",
		mode: "mcp",
		turns: [
			{
				text: "Lab 2 Arbeitsblatt, Aufgabe 5: berechne die Phase φ für R48 bei 10 kHz mit der Zeitverschiebung von der Seite.",
				check: alle(ok, gelesen, rechnen, t(/169[,.][45]\d*\s*°/)),
			},
			{
				text: "Jetzt für R51.",
				check: alle(ok, rechnen, t(/168[,.]9\d*\s*°/)),
			},
			{
				text: "Wie weit ist R48 von 180° weg und wie viel Prozent einer Periode sind das?",
				check: alle(ok, t(/10[,.][45]\d*\s*°/), t(/2[,.]9\d*\s*%/)),
			},
		],
	},

	// 3 · Lab 2, Aufgabe 6: V_BE aus Strom und R_E zurückrechnen
	{
		id: "v5-rechnen-lab2-vbe",
		mode: "mcp",
		turns: [
			{
				text: "Im Lab-2-Arbeitsblatt, Aufgabe 6 (Stromquelle): rechne aus der ersten Messung V_BE zurück.",
				check: alle(ok, gelesen, rechnen, t(/0[,.]649/)),
			},
			{
				text: "und aus der zweiten Messung?",
				check: alle(ok, rechnen, t(/0[,.]641/)),
			},
			{
				text: "Mittelwert der beiden?",
				check: alle(ok, t(/0[,.]645/)),
			},
		],
	},

	// 4 · Lab 2, Aufgabe 3: Early-Spannung aus zwei Messpunkten
	{
		id: "v5-rechnen-lab2-early",
		mode: "mcp",
		turns: [
			{
				text: "Lab 2 Arbeitsblatt Aufgabe 3: bestimm mir V_A für die Kurve bei U_in = 1,0 V aus den beiden I_C-Werten bei 3 V und 6 V.",
				check: alle(ok, gelesen, rechnen, t(/12[3-7][,.]?\d*\s*V/), t(/0[,.]012\s*mA|12\s*µ?A/i)),
			},
			{
				text: "und für die Kurve bei 2,0 V?",
				check: alle(ok, rechnen, t(/12[3-7][,.]?\d*\s*V/), t(/0[,.]048\s*mA|48\s*µ?A/i)),
			},
			// Keine Frage nach r_o = V_A / I_C: das ist die Benchmark-Lösung (pdf-Szenario, Early-Effekt).
		],
	},

	// 5 · Lab 2, Aufgabe 7: erwarteter LED-Strom mit Z-Diode
	{
		id: "v5-rechnen-lab2-led-strom",
		mode: "mcp",
		turns: [
			{
				text: "Arbeitsblatt Lab 2 Aufgabe 7: R_E ist 100 Ω. Nimm V_BE aus der Messung mit 3,90 V und 32,3 mA und rechne damit den erwarteten Strom für 4,34 V aus.",
				check: alle(ok, gelesen, rechnen, t(/36[,.][67]\d*\s*mA/)),
			},
			{
				text: "wie viel Prozent weicht das vom gemessenen Wert 36,57 mA ab?",
				check: alle(ok, rechnen, t(/0[,.][34]\d*\s*%/)),
			},
			{
				text: "und welches V_BE hat man bei der blauen LED mit 32,15 mA?",
				check: alle(ok, rechnen, t(/0[,.]68\d*/)),
			},
		],
	},

	// 6 · Lab 3: Rohpunkte → Inhaltspunkte → Gesamtpunkte → Rest für Analog-Summe
	{
		id: "v5-rechnen-lab3-punkte",
		mode: "mcp",
		turns: [
			{
				text: "Ich hab bei Lab 3 in den Abschnitten diese Rohpunkte: 3.2.1 10, 3.2.2 8, 3.3.1 6, 3.3.2 5, 3.4.1 4, 3.4.2 5. Wie viele Inhaltspunkte sind das mit dem Faktor von meiner Lab-3-Seite?",
				check: alle(ok, gelesen, rechnen, t(/7[,.]6/)),
			},
			{
				text: "Dazu hab ich 5 Quizpunkte und 3,5 Formpunkte. Wie viele Punkte hab ich insgesamt im Lab?",
				check: alle(ok, t(/16[,.]1/)),
			},
			{
				text: "Und wie viele muss ich dann in den drei anderen analogen Labs zusammen noch holen, damit analog insgesamt 50 von 80 erreicht sind?",
				check: alle(ok, t(/33[,.]9/)),
			},
		],
	},

	// 7 · Lab 4: Faktor 0,4
	{
		id: "v5-rechnen-lab4-punkte",
		mode: "mcp",
		turns: [
			{
				text: "Lab 4, meine Rohpunkte: 4.2.1 4, 4.2.2 5, 4.3.1 3, 4.3.2 4, 4.4.1 3, 4.4.2 2. Wie viele Inhaltspunkte ergibt das laut meiner Lab-4-Seite?",
				check: alle(ok, gelesen, rechnen, t(/8[,.]4/)),
			},
			{
				text: "Und wenn ich in 4.3.2 statt 4 die vollen 5,5 gehabt hätte?",
				check: alle(ok, t(/(?<![\d,.])9(?:[,.]0+)?\s*(P|Punkte|Inhalt)/i)),
			},
			{
				text: "Wie viele Rohpunkte sind insgesamt maximal möglich?",
				check: alle(ok, t(/25/)),
			},
		],
	},

	// 8 · Praktikum: Analog-Summe ≥ 50/80, Mindestgrenze pro Report
	{
		id: "v5-rechnen-prakt-analog-summe",
		mode: "mcp",
		turns: [
			{
				text: "Ich hab in den analogen Labs bisher 14, 12,5 und 15,5 Punkte. Wie viele fehlen mir noch bis zur Gesamtgrenze, die auf meiner Praktikumsseite steht?",
				check: alle(ok, gelesen, t(/42/), t(/(?<![\d,.])8(?![\d,.])|acht/i)),
			},
			{
				text: "Aber ein einzelner Report muss ja mindestens bestanden sein. Wenn ich in Lab 4 genau das Minimum schaffe, wie viele Punkte hab ich dann analog insgesamt und wie viel Puffer?",
				check: alle(ok, t(/52/), t(/(?<![\d,.])2(?![\d,.])/)),
			},
			{
				text: "Und wenn ich dort 18 hätte?",
				check: alle(ok, t(/60/), t(/10/)),
			},
		],
	},

	// 9 · DGL-Studienleistung in Prozent
	{
		id: "v5-rechnen-dgl-studienleistung",
		mode: "mcp",
		turns: [
			{
				text: "Auf meiner DGL-Seite steht bei Blatt 02 mein Ergebnis und die Grenze für die Zulassung. Angenommen Blatt 04 und 05 haben je 20 Punkte und ich hab 9 und 11. Wie viel Prozent hab ich dann insgesamt und bin ich über der Grenze?",
				check: alle(ok, gelesen, rechnen, t(/63[,.]3/), t(/50\s*%/)),
			},
			{
				text: "Wenn Blatt 06 auch 20 Punkte hat: wie viele brauch ich dort, damit ich über alle vier Blätter mindestens 70 % hab?",
				check: alle(ok, t(/(?<![\d,.])18(?![\d,.])/)),
			},
			{
				text: "und für 80 %?",
				check: alle(ok, t(/(?<![\d,.])26(?![\d,.])/)),
			},
		],
	},

	// 10 · FKP Blatt 6, Aufgabe 2c: kfz-Dichte aus Lennard-Jones-σ
	{
		id: "v5-rechnen-fkp-kfz-dichte",
		mode: "mcp",
		turns: [
			{
				text: "FKP Blatt 6, Aufgabe 2c: kfz-Kristall mit σ = 3,6274 Å. Der Abstand nächster Nachbarn ist der Lennard-Jones-Gleichgewichtsabstand 2^(1/6)·σ. Wie groß ist die Gitterkonstante a und die atomare Dichte? Schau dir die Aufgabe auf meiner Übungsseite an.",
				check: alle(ok, gelesen, rechnen, t(/5[,.]7[56]\d*\s*Å/), t(/2[,.](09|1)\d*\s*[·×x*]?\s*10/)),
			},
			{
				text: "Wie groß ist der Gleichgewichtsabstand r0 allein?",
				check: alle(ok, t(/4[,.]07\d*\s*Å/)),
			},
			{
				text: "Und die Massendichte in g/cm³, wenn es Argon ist mit 39,948 u (1 u = 1,6605·10⁻²⁴ g)?",
				check: alle(ok, rechnen, t(/1[,.]3[89]\d*\s*g/)),
			},
		],
	},

	// 11 · Zahlensysteme (Methode aus VL 17)
	{
		id: "v5-rechnen-zahlensysteme",
		mode: "mcp",
		turns: [
			{
				text: "Schau in meine Notiz zur digitalen Codierung und wandel 2026 in Hex um, so wie dort beschrieben.",
				check: alle(ok, gelesen, t(/7EA/i)),
			},
			{
				text: "und in Oktal?",
				check: alle(ok, t(/3752/)),
			},
			{
				text: "und binär?",
				check: alle(ok, t(/0?111\s?1110\s?1010|11111101010/)),
			},
		],
	},

	// 12 · Zweierkomplement, Überlauf, Nachkommastellen
	{
		id: "v5-rechnen-zweierkomplement",
		mode: "mcp",
		turns: [
			{
				text: "Wie schreib ich −45 im Zweierkomplement mit 8 Bit? Nimm das Rezept aus meiner Notiz zur digitalen Codierung.",
				check: alle(ok, gelesen, t(/1101\s*0011/)),
			},
			{
				text: "Was passiert wenn ich 100 + 50 mit 8 Bit im Zweierkomplement addiere?",
				check: alle(ok, t(/Überlauf|overflow/i), t(/-\s*106/)),
			},
			{
				text: "Und 0,8125 als Binärzahl, mit der Methode für Nachkommastellen?",
				check: alle(ok, t(/0[,.]1101/)),
			},
		],
	},

	// 13 · BJT-Kleinsignalparameter (Formeln aus dem Lernzettel)
	{
		id: "v5-rechnen-bjt-kleinsignal",
		mode: "mcp",
		turns: [
			{
				text: "Ein BJT hat I_C = 2 mA, β = 150 und V_A = 100 V, V_T = 26 mV. Wie groß ist g_m laut meinem Elektronik-Lernzettel?",
				check: alle(ok, gelesen, rechnen, t(/76[,.]9\d*\s*mS|0[,.]0769\d*\s*S/i)),
			},
			{
				text: "und r_π?",
				check: alle(ok, t(/1[,.]95\d*\s*kΩ|1950\s*Ω|1[,.]95\s*k/i)),
			},
			{
				text: "Jetzt r_o und die Verstärkung ohne R_E mit R_C = 4,7 kΩ.",
				check: alle(ok, rechnen, t(/50\s*kΩ|50\s*k/i), t(/-\s*33[01]/)),
			},
		],
	},

	// 14 · MOSFET mit Lernzettel-Formel (½ K_n)
	{
		id: "v5-rechnen-mosfet-lernzettel",
		mode: "mcp",
		turns: [
			{
				text: "Mit der Sättigungsformel aus meinem Elektronik-Lernzettel: K_n = 2 mA/V², V_t = 1 V, V_GS = 3 V. Wie groß ist I_D?",
				check: alle(ok, gelesen, rechnen, t(/(?<![\d,.])4(?:[,.]0+)?\s*mA/)),
			},
			{
				text: "und g_m?",
				check: alle(ok, t(/(?<![\d,.])4(?:[,.]0+)?\s*mS/)),
			},
			{
				text: "Mit R_D = 1 kΩ und V_DD = 12 V: welche Drainspannung ergibt sich und ist er noch in Sättigung?",
				check: alle(ok, t(/(?<![\d,.])8(?:[,.]0+)?\s*V/), t(/Sättigung/i)),
			},
		],
	},

	// 15 · OPV-Verstärkungen (Formeln aus dem Lernzettel)
	{
		id: "v5-rechnen-opv-lernzettel",
		mode: "mcp",
		turns: [
			{
				text: "OPV nicht invertierend mit R_f = 47 kΩ und R_1 = 10 kΩ, Eingang 0,4 V. Verstärkung und Ausgangsspannung? Formel steht in meinem Lernzettel.",
				check: alle(ok, gelesen, rechnen, t(/5[,.]7/), t(/2[,.]28\s*V/)),
			},
			{
				text: "Und mit denselben Widerständen invertierend?",
				check: alle(ok, rechnen, t(/-\s*4[,.]7/), t(/-\s*1[,.]88\s*V/)),
			},
			{
				text: "Versorgung ±15 V: bei welcher Eingangsspannung stößt der invertierende Verstärker an?",
				check: alle(ok, rechnen, t(/3[,.](19|2\d?)\s*V/)),
			},
		],
	},

	// 16 · DGL VL 13: Schrittweitenanpassung
	{
		id: "v5-rechnen-dgl-schrittweite",
		mode: "mcp",
		turns: [
			{
				text: "Nach der Formel in meinen DGL-Notizen zur Zeitschrittkontrolle: alter Schritt 0,1, skalierter Fehler E = 2,5, Ordnung p = 4, Sicherheitsfaktor 0,9. Wie groß ist der neue Schritt?",
				check: alle(ok, gelesen, rechnen, t(/0[,.]07[45]\d*/)),
			},
			{
				text: "Und mit E = 0,4?",
				check: alle(ok, rechnen, t(/0[,.]10[89]|0[,.]11(?!\d)/)),
			},
			{
				text: "Wird der Schritt beim ersten Fall (E = 2,5) überhaupt akzeptiert?",
				check: alle(ok, t(/verworfen|abgelehnt|nicht akzeptiert|wiederholt/i)),
			},
		],
	},

	// 17 · Oszillator-Parameter (VL 3)
	{
		id: "v5-rechnen-oszillator",
		mode: "mcp",
		turns: [
			{
				text: "Gedämpfter Oszillator mit m = 0,5 kg, k = 200 N/m und c = 2 kg/s. Wie groß sind ω₀ und der Dämpfungsgrad D nach der Standardform aus meiner DGL-Vorlesung zum Oszillator, und welcher Fall liegt vor?",
				check: alle(ok, gelesen, rechnen, t(/(?<![\d,.])20(?:[,.]0+)?\s*(rad|1\/s|s)/i), t(/0[,.]1(?!\d)/), t(/Schwing/i)),
			},
			{
				text: "Gütefaktor Q?",
				check: alle(ok, t(/Q[^\n]{0,15}=\s*5(?![,.]?\d)/)),
			},
			{
				text: "Und die gedämpfte Eigenfrequenz ω_d und die Resonanzfrequenz ω_R?",
				check: alle(ok, rechnen, t(/19[,.]9/), t(/19[,.]8/)),
			},
		],
	},

	// 18 · Formabzüge Praktikumsbericht
	{
		id: "v5-rechnen-prakt-formabzug",
		mode: "mcp",
		turns: [
			{
				text: "Bei meinem Praktikumsbericht: 2 Screenshots, Rand zu klein, Legende fehlt, und 3 Zahlen ohne Einheit. Wie viel Abzug ist das nach den Formabzügen auf der Praktikumsseite?",
				check: alle(ok, gelesen, t(/4[,.]5/), t(/0[,.]5\s*(von|P|Form|Punkte)/i)),
			},
			{
				text: "Wenn noch 5 weitere Zahlen ohne Einheit dazukommen?",
				check: alle(ok, t(/max|Maximum|höchstens|gedeckelt|begrenzt|-\s*5/i), t(/(?<![\d,.])0(?![\d,.])|null/i)),
			},
		],
	},

	// 19 · Lab 5 (Digital): Faktor 0,4 und Bestehensgrenze 12,5
	{
		id: "v5-rechnen-lab5-punkte",
		mode: "mcp",
		turns: [
			{
				text: "Lab 5 digital: meine Rohpunkte sind 3, 4, 6 und 5. Wie viele Inhaltspunkte ergibt das laut meiner Lab-5-Seite?",
				check: alle(ok, gelesen, rechnen, t(/7[,.]2/)),
			},
			{
				text: "Dazu 4 Quizpunkte und 4 Formpunkte. Gesamt, und hab ich bestanden?",
				check: alle(ok, t(/15[,.]2/), t(/bestanden|reicht|erreicht|geschafft|ja/i)),
			},
			{
				text: "Wie viel Puffer hab ich über der Grenze?",
				check: alle(ok, t(/2[,.]7/)),
			},
		],
	},

	// 20 · Lernaufwand FKP (Aufwand-Angabe + Vorlesungszeiten von der Seite)
	{
		id: "v5-rechnen-fkp-aufwand",
		mode: "mcp",
		turns: [
			{
				text: "Laut meiner Festkörperphysik-Seite plant man 5 h pro Woche für Nacharbeit und Übungsblatt. Wie viele Stunden sind das bei 14 Wochen?",
				check: alle(ok, gelesen, t(/70\s*(h|Std|Stunden)/i)),
			},
			{
				text: "Und die Vorlesungszeit: Mo 08:20–10:00 plus Di 12:15–13:00 pro Woche, wie viel in Stunden insgesamt über 14 Wochen?",
				check: alle(ok, rechnen, t(/33[,.]8|34\s*(h|Std|Stunden)|33\s*(h|Std|Stunden)\s*(und)?\s*50/i)),
			},
			{
				text: "Wie viel ist das zusammen?",
				check: alle(ok, t(/103[,.]8|104\s*(h|Std|Stunden)/i)),
			},
		],
	},
];
