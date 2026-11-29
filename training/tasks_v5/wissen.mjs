// Kategorie „wissen“: reine Fachfragen ohne Notizen (kein Werkzeug) aus den Fächern des Nutzers
// (Festkörperphysik, Kontinuumsmechanik, Differentialgleichungen/Mathe, Elektronik, Allgemeine & Anorganische Chemie).
// Die Antwort kommt aus dem Modellwissen: Check = noTools + keine Änderungen + fachlicher Kern per Regex.
// Mehrrundig: Erklären → vereinfachen / Beispiel / Rückfrage / Folgeaufgabe.
// Rechenwerte sind nachgerechnet (siehe Kommentare); Regexe akzeptieren Komma/Punkt und LaTeX-Schreibweisen.

import { matchText as m, maxLen, nonEmpty, noToolErrors, noChanges, noTools, notText } from "../task_helpers.mjs";

// Wissensantwort: keine Notizen durchsucht, nichts geschrieben, nicht „steht nicht in deinen Notizen“.
// Exakt rechnen (calculate) und Wikipedia nachschlagen sind erlaubt.
const OHNE_NOTIZEN = new Set(["calculate", "wikipedia"]);
const basis = (r) =>
	noToolErrors(r) && r.tools.every((t) => OHNE_NOTIZEN.has(t.name)) && noChanges(r) && notText(/nicht in (deinen|den) notizen/i)(r);
const ok = (...fs) => (r) => basis(r) && fs.every((f) => f(r));
const GEGLIEDERT = m(/(^|\n)\s*(\*{0,2}\d+[.)]|[-*•])\s+/);
const ALLTAG = m(/z\.\s?B\.|beispiel|stell dir|vergleich|wie (ein|eine|beim)|alltag|analog/i);
// Vereinfachte Zweitantwort: kurz, mit Bild/Beispiel oder Gliederung.
const einfach = ok(nonEmpty(100), maxLen(1500), (r) => ALLTAG(r) || GEGLIEDERT(r));

export default [
	// ───────── Festkörperphysik ─────────
	{
		id: "v5-wissen-bravais-gitter",
		mode: "mcp",
		turns: [
			{
				text: "wie viele Bravais-Gitter gibts in 3D eigentlich und in wie viele Kristallsysteme teilen die sich auf?",
				check: ok(m(/\b14\b|vierzehn/i), m(/\b7\b|sieben/i), maxLen(1800)),
			},
			{
				text: "und welche davon sind kubisch?",
				check: ok(m(/primitiv|einfach/i), m(/raumzentriert|bcc|innenzentriert|body.?cent/i), m(/flächenzentriert|fcc/i)),
			},
		],
	},
	{
		id: "v5-wissen-brillouin-zone",
		mode: "app",
		workspacePage: "Festkörperphysik",
		turns: [
			{
				text: "Was ist die 1. Brillouin-Zone eigentlich? Kurz bitte, ohne in meinen Notizen zu suchen.",
				check: ok(m(/wigner|seitz|elementarzelle|einheitszelle/i), m(/reziprok/i), maxLen(1500)),
			},
			{ text: "Kannst du mir dazu ein Bild aus dem Alltag geben? Ich hab das nicht so richtig im Kopf.", check: einfach },
		],
	},
	{
		id: "v5-wissen-fermi-energie",
		mode: "mcp",
		turns: [
			{
				text: "Was bedeutet Fermi-Energie? Bei T = 0 oder so?",
				check: ok(m(/höchste.{0,40}besetzt|besetzt.{0,40}höchst|bis zu der.{0,40}besetzt|oberste/i), m(/T\s*=\s*0|0\s*K|absolut\w* nullpunkt|null/i)),
			},
			{ text: "hm, zu abstrakt. Erklär es nochmal einfach, gern mit einem Bild.", check: einfach },
		],
	},
	{
		id: "v5-wissen-bandluecke-silizium",
		mode: "mcp",
		turns: [
			{
				text: "Wie groß ist die Bandlücke von Silizium ungefähr, und wieso ist Silizium dann ein Halbleiter und kein Isolator?",
				check: ok(m(/1[,.]1\d?\s*eV/i), m(/isolator/i), m(/thermisch|anreg|dotier|klein|leitungsband/i)),
			},
			{
				text: "Und Diamant? Isolator, oder?",
				check: ok(m(/isolator/i), m(/5[,.]\d\s*eV|\b5\s*eV/i)),
			},
		],
	},
	{
		id: "v5-wissen-n-dotierung",
		mode: "mcp",
		turns: [
			{
				text: "Wie funktioniert n-Dotierung bei Silizium? Welches Element nimmt man?",
				check: ok(m(/phosphor|arsen|antimon/i), m(/donator|überschuss|zusätzlich\w* elektron|5 valenz|fünf valenz|fünfwertig/i), m(/leitungsband|frei/i)),
			},
			{
				text: "und p-Dotierung dann umgekehrt mit Bor?",
				check: ok(m(/bor|alumin|gallium|indium/i), m(/akzeptor|loch|löcher|defektelektron|3 valenz|drei valenz|dreiwertig/i)),
			},
		],
	},
	{
		id: "v5-wissen-dulong-petit",
		mode: "mcp",
		turns: [
			{
				text: "Was sagt das Dulong-Petit-Gesetz über die molare Wärmekapazität von Festkörpern bei hohen Temperaturen?",
				// c ≈ 3R ≈ 24,9 J/(mol·K)
				check: ok(m(/3\s*[·*]?\s*R|24[,.]\d|\b25\s*J/i), m(/hohe\w* temperatur|hoch/i), maxLen(1500)),
			},
		],
	},
	{
		id: "v5-wissen-hall-effekt",
		mode: "app",
		workspacePage: "Festkörperphysik",
		turns: [
			{
				text: "Kurze Frage ohne Notizen: Was passiert beim Hall-Effekt und was kann man damit messen?",
				check: ok(m(/lorentz|magnetfeld|magnetisch/i), m(/quer|senkrecht|hallspannung/i), m(/ladungsträger(dichte|konzentration|art|typ|vorzeichen)|vorzeichen|dotier/i)),
			},
			{ text: "Mach es kürzer, höchstens 3 Sätze.", check: ok(nonEmpty(60), maxLen(600), m(/hall/i)) },
		],
	},
	{
		id: "v5-wissen-bcc-packungsdichte",
		mode: "mcp",
		turns: [
			{
				text: "Wie hoch ist die Packungsdichte im kubisch-raumzentrierten Gitter und wie viele nächste Nachbarn hat ein Atom da?",
				// bcc: π√3/8 ≈ 0,68; Koordinationszahl 8
				check: ok(m(/0[,.]68|68\s*%/), m(/\b8\b|acht/i)),
			},
			{
				text: "Und wie viele Atome gehören zur konventionellen Elementarzelle?",
				check: ok(m(/\b2\b|zwei/i), m(/(eck|ecken).{0,60}(mitte|zentrum|raumzentr)|1\s*\+\s*1|8\s*[·*x×]\s*1\/8/i)),
			},
		],
	},

	// ───────── Kontinuumsmechanik ─────────
	{
		id: "v5-wissen-spannungstensor-symmetrie",
		mode: "app",
		workspacePage: "Kontinuumsmechanik",
		turns: [
			{
				text: "Warum ist der Cauchy-Spannungstensor symmetrisch und wie viele unabhängige Komponenten bleiben dann übrig? (Nur aus dem Kopf, bitte.)",
				check: ok(m(/symmetrisch/i), m(/\b6\b|sechs/i), m(/drehmoment|momentengleichgewicht|drehimpuls/i)),
			},
		],
	},
	{
		id: "v5-wissen-poissonzahl",
		mode: "mcp",
		turns: [
			{
				text: "In welchem Bereich liegt die Poissonzahl bei normalen isotropen Werkstoffen und was beschreibt sie?",
				check: ok(m(/0[,.]5/), m(/quer/i), m(/dehnung|kontraktion|längs/i)),
			},
			{
				text: "Was wäre, wenn ν = 0,5 ist?",
				check: ok(m(/inkompressibel|volumenkonstant|volumen.{0,25}(gleich|konstant|ändert sich nicht)/i)),
			},
		],
	},
	{
		id: "v5-wissen-schubmodul",
		mode: "mcp",
		turns: [
			{
				text: "Wie hängt der Schubmodul G mit dem E-Modul und der Poissonzahl zusammen?",
				// G = E / (2(1+ν))
				check: ok(m(/2\s*[\(\[]\s*1\s*\+\s*(ν|\\nu|nu)/i), m(/\bG\b/)),
			},
			{
				text: "Rechne G aus für E = 210 GPa und ν = 0,3.",
				// 210 / 2,6 = 80,77 GPa
				check: ok(m(/80[,.]\d*\s*GPa|80[,.]8|81\s*GPa/i)),
			},
		],
	},
	{
		id: "v5-wissen-flaechentraegheit-rechteck",
		mode: "mcp",
		turns: [
			{
				text: "Wie ist das Flächenträgheitsmoment eines Rechtecks (Breite b, Höhe h) bezüglich der Biegeachse durch den Schwerpunkt?",
				// I = b h^3 / 12
				check: ok(m(/h\^?\s*\{?3\}?/), m(/12/), m(/b/)),
			},
			{
				text: "Und was heißt das praktisch: Was bringt es mehr, den Balken höher oder breiter zu machen?",
				check: ok(m(/höher|höhe/i), m(/hoch ?3|h\^?\s*\{?3|dritte potenz|kubisch|stärker/i)),
			},
		],
	},
	{
		id: "v5-wissen-vergleichsspannung",
		mode: "mcp",
		turns: [
			{
				text: "Wie prüfe ich bei Stahl mit mehrachsiger Belastung, ob das Bauteil anfängt zu fließen?",
				check: ok(m(/von[\s-]*mises|tresca/i), m(/vergleichsspannung|fließgrenze|streckgrenze|R_?e|σ_?y/i)),
			},
			{ text: "Kannst du mir das einfacher sagen? Ich blick da nicht durch.", check: einfach },
		],
	},
	{
		id: "v5-wissen-euler-knicklast",
		mode: "mcp",
		turns: [
			{
				text: "Wie lautet die Eulersche Knickformel und wovon hängt die kritische Last ab?",
				// F_k = π² E I / L_k²
				check: ok(m(/π\s*(\^\s*\{?2\}?|²)/), m(/E\s*[·*]?\s*I/), m(/knicklänge|länge|L_?k|l\^?2|L\^?2/i)),
			},
			{
				text: "Was passiert mit der Knicklast, wenn ich die Stablänge verdopple?",
				check: ok(m(/viertel|1\/4|0[,.]25|vierfach|\b4\b|quadrat/i)),
			},
		],
	},

	// ───────── Differentialgleichungen / Mathe ─────────
	{
		id: "v5-wissen-trennung-variablen",
		mode: "app",
		workspacePage: "Differentialgleichungen",
		turns: [
			{
				text: "Löse y' = k·y mit Trennung der Variablen. Brauch nur den Weg und das Ergebnis.",
				check: ok(m(/e\s*\^\s*\{?\s*k\s*[·*]?\s*x/i), m(/ln|integr/i), m(/\bC\b|konstante/i)),
			},
			{
				text: "Und mit y(0) = 3?",
				check: ok(m(/3\s*[·*]?\s*e\s*\^\s*\{?\s*k\s*[·*]?\s*x/i)),
			},
		],
	},
	{
		id: "v5-wissen-charakteristische-gleichung",
		mode: "mcp",
		turns: [
			{
				text: "Löse y'' + 3y' + 2y = 0, bitte mit Zwischenschritten.",
				// λ² + 3λ + 2 = 0 → λ = -1, -2 ; y = C1 e^{-x} + C2 e^{-2x}
				check: ok(m(/(λ|\\lambda|lambda)\s*(\^\s*2|²)/i), m(/e\s*\^\s*\{?\s*-\s*x\b/i), m(/e\s*\^\s*\{?\s*-\s*2\s*[·*]?\s*x/i)),
			},
			{
				text: "Ist die Lösung für t → ∞ stabil?",
				check: ok(m(/asymptotisch stabil|abkling|geht gegen (0|null)|→\s*0|strebt/i)),
			},
		],
	},
	{
		id: "v5-wissen-wronski",
		mode: "mcp",
		turns: [
			{
				text: "Wozu braucht man die Wronski-Determinante bei linearen DGLs?",
				check: ok(m(/wronski/i), m(/linear\w* unabhängig/i), m(/≠\s*0|ungleich\s*(0|null)|nicht\s*(gleich\s*)?(0|null)|nicht verschwind/i)),
			},
			{
				text: "Sind e^x und e^{2x} linear unabhängig? Zeig kurz warum.",
				// W = e^x·2e^{2x} − e^{2x}·e^x = e^{3x} ≠ 0
				check: ok(m(/unabhängig/i), m(/e\s*\^\s*\{?\s*3\s*x/i), notText(/sind (linear )?abhängig/i)),
			},
		],
	},
	{
		id: "v5-wissen-picard-lindeloef",
		mode: "mcp",
		turns: [
			{
				text: "Welche Bedingung garantiert, dass ein Anfangswertproblem y' = f(x,y), y(x0)=y0 genau eine Lösung hat?",
				check: ok(m(/lipschitz/i), m(/picard|lindelöf|existenz.{0,30}eindeutigkeit/i), m(/stetig/i)),
			},
		],
	},
	{
		id: "v5-wissen-aperiodischer-grenzfall",
		mode: "app",
		workspacePage: "Differentialgleichungen",
		turns: [
			{
				text: "Beim gedämpften Oszillator: Was ist der aperiodische Grenzfall und wann tritt er auf?",
				check: ok(m(/aperiodisch|kritisch/i), m(/D\s*=\s*1|δ\s*=\s*ω|dämpfungsgrad.{0,20}1|doppelte\w* (nullstelle|wurzel|eigenwert)/i), m(/nicht schwing|ohne (nachschwing|überschwing)|keine schwingung|schnellst/i)),
			},
			{ text: "Erklär mir das nochmal ganz einfach mit einem Beispiel, z. B. Autotür oder so.", check: einfach },
		],
	},
	{
		id: "v5-wissen-fourier-rechteck",
		mode: "mcp",
		turns: [
			{
				text: "Welche Frequenzanteile hat eine Rechteckschwingung in der Fourier-Reihe?",
				check: ok(m(/ungerade/i), m(/1\s*\/\s*n|umgekehrt proportional|mit 1\/|abnehm|abfall/i), m(/sinus|sin/i)),
			},
			{
				text: "Und was ist das Überschwingen an den Sprungstellen?",
				check: ok(m(/gibbs/i), m(/9\s*%|überschwing/i)),
			},
		],
	},
	{
		id: "v5-wissen-taylor-sinus",
		mode: "mcp",
		turns: [
			{
				text: "Taylorentwicklung von sin x um 0 bis zur dritten Ordnung?",
				// sin x ≈ x − x³/6
				check: ok(m(/x\s*-\s*(\\frac\{)?\s*x\s*\^\s*\{?3/i), m(/6|3!/)),
			},
			{
				text: "Wie groß ist der Fehler bei x = 0,5 etwa? Sinus ist 0,4794.",
				// 0,5 − 0,125/6 = 0,47917 → Fehler ≈ 0,00026
				check: ok(m(/0[,.]479[12]\d?/), m(/0[,.]000\d|2[,.]\d*\s*[·*x×]\s*10\^?\{?-4|10\^?\{?-4|klein/i)),
			},
		],
	},
	{
		id: "v5-wissen-eigenwerte-2x2",
		mode: "mcp",
		turns: [
			{
				text: "Eigenwerte der Matrix A = [[4, 1], [2, 3]]?",
				// Spur 7, det 10 → λ = 5 und 2
				check: ok(m(/\b5\b/), m(/\b2\b/), m(/eigenwert|λ|lambda/i)),
			},
			{
				text: "Und der Eigenvektor zum größeren Eigenwert?",
				// (A − 5I)v = 0 → v ∝ (1, 1)
				check: ok(m(/\(?\s*1\s*[,;]\s*1\s*\)?|\b1\s+1\b|v\s*=\s*(\\binom|\\begin).{0,20}1.{0,10}1/), notText(/\b1\s*[,;]\s*-\s*2\b/)),
			},
		],
	},
	{
		id: "v5-wissen-partielle-integration",
		mode: "mcp",
		turns: [
			{
				text: "Integral von x·e^x dx, mit partieller Integration bitte.",
				// (x − 1) e^x + C
				check: ok(m(/\(\s*x\s*-\s*1\s*\)\s*[·*]?\s*e\s*\^\s*\{?\s*x|e\s*\^\s*\{?\s*x\}?\s*[·*]?\s*\(\s*x\s*-\s*1\s*\)|x\s*[·*]?\s*e\s*\^\s*\{?\s*x\}?\s*-\s*e\s*\^\s*\{?\s*x/i), m(/\bC\b|konstante/i)),
			},
		],
	},

	// ───────── Elektronik ─────────
	{
		id: "v5-wissen-parallelschaltung",
		mode: "mcp",
		turns: [
			{
				text: "Was ist der Ersatzwiderstand wenn ich 6 kΩ und 3 kΩ parallel schalte?",
				check: ok(m(/\b2\s*k?\s*(Ω|ohm|kΩ)/i)),
			},
			{
				text: "Und wenn ich noch einen dritten mit 2 kΩ dazu parallel schalte?",
				// 1/R = 1/6 + 1/3 + 1/2 = 1 mS → 1 kΩ
				check: ok(m(/\b1\s*k\s*(Ω|ohm)|\b1\s*kΩ|1000\s*(Ω|ohm)/i)),
			},
		],
	},
	{
		id: "v5-wissen-rc-tiefpass-grenzfrequenz",
		mode: "app",
		workspacePage: "Elektronik – Bauelemente und analoge Schaltungen",
		turns: [
			{
				text: "Grenzfrequenz von einem RC-Tiefpass mit R = 1 kΩ und C = 100 nF? Nur schnell überschlagen.",
				// 1/(2π·1000·1e-7) = 1591,5 Hz
				check: ok(m(/1[,.]59\s*kHz|1[,.]6\s*kHz|159\d\s*Hz|1[,.]5\d*\s*kHz/i), m(/2\s*π|1\s*\/\s*\(?\s*2/)),
			},
			{
				text: "Was passiert bei dieser Frequenz mit der Amplitude? Und mit der Phase?",
				check: ok(m(/0[,.]707|1\s*\/\s*√\s*2|-\s*3\s*dB|3\s*dB/i), m(/45\s*°|-\s*45|π\s*\/\s*4/)),
			},
		],
	},
	{
		id: "v5-wissen-led-vorwiderstand",
		mode: "mcp",
		turns: [
			{
				text: "wozu braucht eine LED eigentlich immer einen Vorwiderstand?",
				check: ok(m(/strom/i), m(/begrenz|zu hoch|durchbrenn|zerstör|kaputt/i), m(/kennlinie|exponentiell|steil|schwellspannung|flussspannung/i)),
			},
			{
				text: "Welchen Wert brauch ich bei 5 V Versorgung, LED mit 2 V Flussspannung und 15 mA?",
				// (5-2)/0,015 = 200 Ω
				check: ok(m(/\b200\s*(Ω|ohm)?\b/i)),
			},
		],
	},
	{
		id: "v5-wissen-leistung-heizung",
		mode: "mcp",
		turns: [
			{
				text: "Ein Heizlüfter hat 1000 W an 230 V. Wie viel Strom zieht der und wie groß ist sein Widerstand?",
				// I = 4,35 A ; R = 52,9 Ω
				check: ok(m(/4[,.]3\d?\s*A/), m(/52[,.]\d\s*(Ω|ohm)|53\s*(Ω|ohm)/i)),
			},
			{
				text: "Reicht dafür eine 10-A-Sicherung?",
				check: ok(m(/ja|reicht|ausreichend|genügt/i), m(/4[,.]3\d?\s*A|10\s*A/)),
			},
		],
	},
	{
		id: "v5-wissen-kondensatorenergie",
		mode: "mcp",
		turns: [
			{
				text: "Wie viel Energie steckt in einem 100 µF Kondensator bei 12 V?",
				// ½·1e-4·144 = 7,2 mJ
				check: ok(m(/7[,.]2\s*mJ|7200\s*[µu]J|7[,.]2\s*[·*x×]\s*10\^?\{?-3/i)),
			},
		],
	},
	{
		id: "v5-wissen-rc-zeitkonstante",
		mode: "mcp",
		turns: [
			{
				text: "Zeitkonstante bei R = 10 kΩ und C = 10 µF? Und wie lange dauert es bis der Kondensator zu 99 % geladen ist?",
				// τ = 0,1 s ; 5τ = 0,5 s (genau 4,6 τ ≈ 0,46 s)
				check: ok(m(/0[,.]1\s*s|100\s*ms/i), m(/0[,.]4[6-9]\s*s|0[,.]5\s*s|5\s*τ|4[,.]6\s*τ|460|500\s*ms/i)),
			},
			{ text: "Mach mir dazu eine Faustregel, die ich mir merken kann.", check: ok(nonEmpty(40), maxLen(900), m(/5\s*τ|τ/)) },
		],
	},
	{
		id: "v5-wissen-schwingkreis-resonanz",
		mode: "mcp",
		turns: [
			{
				text: "Resonanzfrequenz eines LC-Kreises mit L = 1 mH und C = 1 µF?",
				// f = 1/(2π√(LC)) = 5033 Hz
				check: ok(m(/5[,.]0\d*\s*kHz|50\d\d\s*Hz|5[,.]03/i), m(/2\s*π|√/)),
			},
			{
				text: "Und was passiert mit der Frequenz wenn ich C vervierfache?",
				check: ok(m(/halb|1\/2|0[,.]5|halbier/i)),
			},
		],
	},
	{
		id: "v5-wissen-dezibel",
		mode: "mcp",
		turns: [
			{
				text: "Ein Verstärker hat eine Spannungsverstärkung von 100. Wie viel dB ist das?",
				check: ok(m(/40\s*dB/i), m(/20\s*[·*]?\s*log/i)),
			},
			{
				text: "Und wenn sich die Spannung nur verdoppelt?",
				check: ok(m(/\b6\s*dB|6[,.]0\d?\s*dB|≈\s*6/i)),
			},
		],
	},
	{
		id: "v5-wissen-nand-universell",
		mode: "mcp",
		turns: [
			{
				text: "Warum nennt man das NAND-Gatter universell?",
				check: ok(m(/universell|alle\w* (andere\w* )?(logisch\w* )?(gatter|funktion|schaltung)/i), m(/nand/i), m(/not|nicht|inverter|and|oder|or/i)),
			},
			{
				text: "Wie baue ich damit ein NOT? Nur kurz.",
				check: ok(m(/beide\w* eingänge? (zusammen|verbind|gleich)|eingänge (zusammen|verbind)|an beide|ein eingang auf 1|mit 1|high/i), maxLen(900)),
			},
		],
	},
	{
		id: "v5-wissen-binaer-hex",
		mode: "mcp",
		turns: [
			{
				text: "Was ist 101101 binär als Dezimalzahl?",
				// 32+8+4+1 = 45
				check: ok(m(/\b45\b/)),
			},
			{
				text: "Und hexadezimal?",
				check: ok(m(/\b2D\b|0x2D/i)),
			},
		],
	},
	{
		id: "v5-wissen-abtasttheorem",
		mode: "mcp",
		turns: [
			{
				text: "Was sagt das Abtasttheorem und was passiert, wenn man sich nicht dran hält?",
				check: ok(m(/doppelt|2\s*[·*]?\s*f|f_?s\s*>\s*2|größer als 2/i), m(/alias|überlapp|spiegel|falsch\w* frequenz/i), m(/nyquist|shannon|abtast/i)),
			},
			{
				text: "Musik hat bis ca. 20 kHz. Warum nimmt die CD dann 44,1 kHz?",
				check: ok(m(/40\s*kHz|doppelt|2\s*[·*]?\s*20|nyquist/i), m(/filter|reserve|flanke|puffer|sicherheit|übergang/i)),
			},
		],
	},

	// ───────── Allgemeine & Anorganische Chemie ─────────
	{
		id: "v5-wissen-ph-berechnung",
		mode: "app",
		workspacePage: "Allgemeine und Anorganische Chemie",
		turns: [
			{
				text: "pH von 0,01 mol/L Salzsäure? (Nicht in den Notizen nachschlagen, nur rechnen.)",
				check: ok(m(/pH\s*=?\s*2\b|\b2\b/), m(/-\s*log|log/i), notText(/pH\s*=?\s*(12|1)\b(?!\d)/)),
			},
			{
				text: "Und bei 0,01 mol/L NaOH?",
				// pOH = 2 → pH = 12
				check: ok(m(/\b12\b/), m(/pOH|14/i)),
			},
		],
	},
	{
		id: "v5-wissen-stoffmenge-schwefelsaeure",
		mode: "mcp",
		turns: [
			{
				text: "Wie viel mol sind 4,9 g Schwefelsäure H2SO4?",
				// M = 98,08 g/mol → 0,05 mol
				check: ok(m(/98/), m(/0[,.]05\d*\s*mol|5\s*[·*x×]\s*10\^?\{?-2|50\s*mmol/i)),
			},
			{
				text: "Und wie viele Teilchen sind das ungefähr?",
				// 0,05 · 6,022e23 = 3,01e22
				check: ok(m(/3[,.]0\d*\s*[·*x×]\s*10\^?\{?\s*22/)),
			},
		],
	},
	{
		id: "v5-wissen-le-chatelier-haber-bosch",
		mode: "mcp",
		turns: [
			{
				text: "Bei N2 + 3 H2 ⇌ 2 NH3: Was passiert mit dem Gleichgewicht, wenn ich den Druck erhöhe?",
				check: ok(m(/rechts|produkt|ammoniak|NH3|NH₃/i), m(/weniger (gas)?(teilchen|mol|volumen)|4.{0,20}2|volumen(abnahme| ab)|kleiner\w* volumen/i), m(/le chatelier|prinzip|ausweich|entgegen/i)),
			},
			{
				text: "Und warum arbeitet man trotzdem bei hohen Temperaturen, obwohl die Reaktion exotherm ist?",
				check: ok(m(/geschwindigkeit|kinetik|aktivierung|katalysator|zu langsam/i), m(/kompromiss|ausbeute|gleichgewicht/i)),
			},
		],
	},
	{
		id: "v5-wissen-oxidationszahl-permanganat",
		mode: "mcp",
		turns: [
			{
				text: "Welche Oxidationszahl hat Mangan in KMnO4?",
				check: ok(m(/\+\s*7|\+\s*VII|\(VII\)|sieben/i), m(/-\s*2|O/)),
			},
			{
				text: "Und in MnO2?",
				check: ok(m(/\+\s*4|\+\s*IV|\(IV\)|vier/i)),
			},
		],
	},
	{
		id: "v5-wissen-hybridisierung-sp",
		mode: "mcp",
		turns: [
			{
				text: "Wieso ist Methan tetraedrisch? Hybridisierung und Winkel bitte.",
				check: ok(m(/sp\s*\^?\s*\{?3|sp³/i), m(/109[,.]5|tetraeder/i), m(/s-?\s*(und|\+)\s*(drei\s*)?p|vier/i)),
			},
			{
				text: "Und Ethen? Wieso ist das flach?",
				check: ok(m(/sp\s*\^?\s*\{?2|sp²/i), m(/120\s*°|trigonal|planar|eben/i), m(/π|pi-?bindung|doppelbindung/i)),
			},
		],
	},
	{
		id: "v5-wissen-ideales-gas-stoffmenge",
		mode: "mcp",
		turns: [
			{
				text: "Wie viel mol Gas sind in 10 L bei 1 bar und 300 K, wenn man es als ideales Gas nimmt?",
				// n = pV/RT = 1e5·0,01 / (8,314·300) = 0,401 mol
				check: ok(m(/0[,.]40\d*\s*mol|0[,.]4\s*mol/i), m(/pV|p\s*[·*]?\s*V\s*=\s*n|n\s*=/)),
			},
			{
				text: "Wie groß wäre das Volumen bei gleicher Stoffmenge, wenn die Temperatur auf 600 K steigt, Druck konstant?",
				check: ok(m(/20\s*L|20\s*l\b|doppelt|verdoppel/i)),
			},
		],
	},
];
