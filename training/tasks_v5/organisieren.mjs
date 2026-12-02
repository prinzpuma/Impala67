// v5-Kategorie "organisieren": Seiten im richtigen Ordner anlegen, Textstellen ändern, anhängen, Spalten
// setzen, umbenennen, verschieben, archivieren; bei Mehrdeutigkeit zurückfragen (ask_choice + answers).
// Ordner/Spalten sind die echten (Semester 3/<Fach>/📖 Vorlesungen bzw. 📝 Übungen, 🧪 Praktikum).
// Regeln: training/tasks_v5/BRIEF.md
import { hasTool, hasChange, hasChangeWhere, noToolErrors, noChanges, matchText, notText, writtenTo } from "../task_helpers.mjs";

const J = (c) => JSON.stringify(c ?? "");
// Seite angelegt: Titel (Regex) und Elternordner (Regex auf parent, sonst auf den ganzen Eintrag).
const created = (titleRe, parentRe) =>
	hasChangeWhere("page.create", (c) => titleRe.test(String(c.title || "")) && (!parentRe || parentRe.test(J(c.parent ?? c.folder ?? c))));
// Eigenschaften gesetzt (page.props auf die Seite oder props beim Anlegen).
const propsSet = (titleRe, re) => (rec) =>
	rec.changes.some(
		(c) => titleRe.test(String(c?.title || "")) && (c.op === "page.props" || c.op === "page.create") && re.test(J(c.props ?? c)),
	);
const patched = (titleRe, re) => (rec) =>
	rec.changes.some((c) => c?.op === "page.patch" && titleRe.test(String(c.title || "")) && re.test(J(c)));
const appended = (titleRe, re) => (rec) =>
	rec.changes.some((c) => c?.op === "page.append" && titleRe.test(String(c.title || "")) && re.test(J(c)));
const ok = (r) => noToolErrors(r);
const noOther = (...ops) => (r) => r.changes.every((c) => ops.includes(c?.op));

export default [
	// 1. Neuer Chemie-Vorlesungseintrag mit Spalten, dann Themen nachtragen
	{
		id: "v5-org-chemie-vorlesung-8-anlegen",
		mode: "mcp",
		turns: [
			{
				text: "Leg bei Chemie bitte die Vorlesung 8 an: „8 · Säuren und Basen“, Folien heißen 8_Saeuren_Basen.pdf, Status noch offen.",
				check: (r) =>
					ok(r) && hasTool("read_pages")(r) &&
					created(/8 · S(ä|ae)uren/i, /Chemie.*Vorlesungen/i)(r) &&
					propsSet(/S(ä|ae)uren/i, /8_Saeuren_Basen/)(r) && propsSet(/S(ä|ae)uren/i, /Offen/i)(r) &&
					!hasChange("page.replace")(r),
			},
			{
				text: "trag bei der noch als Themen ein: pH-Wert, Säurekonstante, Puffer",
				check: (r) =>
					ok(r) && hasChange("page.props")(r) &&
					propsSet(/S(ä|ae)uren/i, /pH/i)(r) && propsSet(/S(ä|ae)uren/i, /Puffer/i)(r) &&
					!hasChange("page.create")(r),
			},
		],
	},
	// 2. Spickzettel direkt unter Kontinuumsmechanik, dann Formel anhängen
	{
		id: "v5-org-km-spickzettel-statik",
		mode: "mcp",
		turns: [
			{
				text: "Mach unter Kontinuumsmechanik eine Seite „Spickzettel · Statik“ mit den drei Gleichgewichtsbedingungen in der Ebene.",
				check: (r) =>
					ok(r) && created(/spickzettel · statik/i, /Kontinuumsmechanik/)(r) &&
					!hasChangeWhere("page.create", (c) => /Übungen|Vorlesungen/.test(J(c.parent)))(r) &&
					/\\sum|∑|Σ/.test(writtenTo(/spickzettel/i)(r)) && /M/.test(writtenTo(/spickzettel/i)(r)),
			},
			{
				text: "häng unten noch den Hinweis an, dass der Momentenbezugspunkt frei wählbar ist",
				check: (r) =>
					ok(r) && appended(/spickzettel/i, /bezugspunkt|frei/i)(r) &&
					!hasChange("page.replace")(r) && !hasChange("page.create")(r),
			},
		],
	},
	// 3. Neues KM-Übungsblatt mit Spalten
	{
		id: "v5-org-km-uebung-7-anlegen",
		mode: "app",
		workspacePage: "Kontinuumsmechanik",
		turns: [
			{
				text: "trag das nächste Blatt ein: „7 · Fachwerke“, Blatt Ue07, am 15.12. besprochen, Abgabe 13.12., Schwierigkeit mittel",
				check: (r) =>
					ok(r) && hasTool("read_pages")(r) &&
					created(/7 · Fachwerk/i, /Kontinuumsmechanik.*Übungen/i)(r) &&
					propsSet(/Fachwerk/i, /Ue07/i)(r) && propsSet(/Fachwerk/i, /2026-12-15/)(r) &&
					propsSet(/Fachwerk/i, /2026-12-13/)(r) && propsSet(/Fachwerk/i, /mittel/i)(r),
			},
		],
	},
	// 4. Spickzettel in die Klausurvorbereitung
	{
		id: "v5-org-klausurvorbereitung-spickzettel",
		mode: "mcp",
		turns: [
			{
				text: "Leg in der Klausurvorbereitung bei Elektronik eine Seite „Spickzettel · Dioden“ an. Rein soll: Siliziumdiode leitet ab etwa 0,7 V, Zenerdiode sperrt bis V_Z.",
				check: (r) =>
					ok(r) && created(/spickzettel · dioden/i, /Klausurvorbereitung/)(r) &&
					/0[,.]7/.test(writtenTo(/spickzettel/i)(r)) && /Zener/i.test(writtenTo(/spickzettel/i)(r)),
			},
		],
	},
	// 5. Idee in „Todo in der App“
	{
		id: "v5-org-todo-idee-anlegen",
		mode: "mcp",
		turns: [
			{
				text: "Schreib mir unter „Todo in der App“ eine Notiz „Idee · Karten-Statistik“ hin: pro Stapel anzeigen, wie viele Karten gelernt sind.",
				check: (r) =>
					ok(r) && created(/idee · karten-statistik/i, /Todo in der App/)(r) &&
					/stapel/i.test(writtenTo(/karten-statistik/i)(r)),
			},
			{
				text: "Mach daraus bitte eine Checkliste mit zwei Punkten.",
				check: (r) =>
					ok(r) && (hasChange("page.patch")(r) || hasChange("page.replace")(r) || hasChange("page.append")(r)) &&
					/- \[ \]/.test(writtenTo(/karten-statistik/i)(r)),
			},
		],
	},
	// 6. Neue FKP-Vorlesung
	{
		id: "v5-org-fkp-vorlesung-7-anlegen",
		mode: "mcp",
		turns: [
			{
				text: "In Festkörperphysik fehlt noch der Eintrag Nr. 7, Supraleitung. Leg den im Vorlesungsverzeichnis an, Status offen.",
				check: (r) =>
					ok(r) && created(/supraleitung/i, /Festkörperphysik.*Vorlesungen/i)(r) &&
					propsSet(/supraleitung/i, /\b7\b/)(r) && propsSet(/supraleitung/i, /Offen/i)(r),
			},
		],
	},
	// 7. Textstelle ändern: Praktikum-Pause
	{
		id: "v5-org-praktikum-pause-aendern",
		mode: "app",
		workspacePage: "🧪 Praktikum",
		turns: [
			{
				text: "Die Pause geht jetzt vom 22.12. bis 11.01., nicht mehr 21.12.–10.01. Änder das auf der Seite.",
				check: (r) =>
					ok(r) && hasTool("edit_page")(r) && patched(/praktikum/i, /22\.12/)(r) && patched(/praktikum/i, /11\.01/)(r) &&
					!hasChange("page.replace")(r) && !hasChange("page.create")(r),
			},
		],
	},
	// 8. Anhängen an Todo-Seite
	{
		id: "v5-org-todo-checkbox-anhaengen",
		mode: "mcp",
		turns: [
			{
				text: "Setz bei „Todo in der App“ noch einen Punkt dazu: Export der Karten als CSV. Der Rest soll so bleiben.",
				check: (r) =>
					ok(r) && (appended(/Todo in der App/, /csv/i)(r) || patched(/Todo in der App/, /csv/i)(r)) &&
					!hasChange("page.replace")(r) && !hasChange("page.create")(r),
			},
			{
				text: "ah und den Punkt mit der Taschenrechnerfunktion hab ich gemacht, hak den ab",
				check: (r) =>
					ok(r) && patched(/Todo in der App/, /\[x\]/i)(r) && /\[x\][^\n]*taschenrechner/i.test(writtenTo(/Todo in der App/)(r)) &&
					!hasChange("page.replace")(r),
			},
		],
	},
	// 9. Merkkasten an Bindungsverhältnisse
	{
		id: "v5-org-bindung-merkkasten",
		mode: "app",
		workspacePage: "Bindungsverhältnisse",
		turns: [
			{
				text: "Hänge am Ende der Seite einen Merkkasten an: Beim Lennard-Jones-Potenzial ist r_0 = 2^(1/6)·σ der Gleichgewichtsabstand. Bestehenden Text nicht anfassen.",
				check: (r) =>
					ok(r) && appended(/bindungsverh/i, /\[!/)(r) && appended(/bindungsverh/i, /2\^\{?\(?1\/6|2\^\{\\frac\{1\}\{6\}|sigma|σ/i)(r) &&
					!hasChange("page.replace")(r) && !hasChange("page.patch")(r),
			},
		],
	},
	// 10. Semesterseite: Stand-Datum
	{
		id: "v5-org-semester-stand",
		mode: "mcp",
		turns: [
			{
				text: "Auf „Semester 3“ steht oben noch „Stand 01.11.2026“. Mach daraus „Stand 20.11.2026“, sonst nix ändern.",
				check: (r) =>
					ok(r) && patched(/^Semester 3$/, /20\.11\.2026/)(r) && !hasChange("page.replace")(r) && noOther("page.patch")(r),
			},
		],
	},
	// 11. Lernzettel: Überschrift kürzen
	{
		id: "v5-org-lernzettel-ueberschrift",
		mode: "app",
		workspacePage: "📝 Lernzettel",
		turns: [
			{
				text: "Die Überschrift „Thévenin-Ersatzschaltung (Schaltung „kleinschrumpfen“)“ ist mir zu lang. Schreib sie nur als „Thévenin-Ersatzschaltung“.",
				check: (r) =>
					ok(r) && patched(/lernzettel/i, /Thévenin-Ersatzschaltung/)(r) && !hasChange("page.replace")(r) && noOther("page.patch")(r),
			},
			{
				text: "Und beim Spannungsteiler ergänz noch einen Satz, dass das nur ohne Last gilt.",
				check: (r) =>
					ok(r) && (hasChange("page.patch")(r) || hasChange("page.append")(r)) && !hasChange("page.replace")(r) &&
					/last/i.test(writtenTo(/lernzettel/i)(r)),
			},
		],
	},
	// 12. Spalte Punkte setzen (KM Blatt 2)
	{
		id: "v5-org-km-blatt2-punkte",
		mode: "mcp",
		turns: [
			{
				text: "Bei KM Blatt 2 (Kraftsysteme & Gleichgewicht) hab ich 9 von 10 Punkten bekommen, trag das ein.",
				check: (r) =>
					ok(r) && hasChange("page.props")(r) && propsSet(/Kraftsysteme/i, /9\s*\/\s*10/)(r) && noOther("page.props")(r),
			},
		],
	},
	// 13. Chemie-Status + Schwierigkeit
	{
		id: "v5-org-chemie-bindung2-status",
		mode: "mcp",
		turns: [
			{
				text: "Chemische Bindung II hab ich jetzt zusammengefasst, stell den Status im Verzeichnis um.",
				check: (r) =>
					ok(r) && hasChange("page.props")(r) && propsSet(/Chemische Bindung II/i, /Zusammengefasst/i)(r) && noOther("page.props")(r),
			},
			{
				text: "und Schwierigkeit mittel",
				check: (r) =>
					ok(r) && propsSet(/Chemische Bindung II/i, /mittel/i)(r) && !hasChange("page.create")(r) && noOther("page.props")(r),
			},
		],
	},
	// 14. Praktikum Lab 3 Status
	{
		id: "v5-org-lab3-status",
		mode: "app",
		workspacePage: "🧪 Praktikum",
		turns: [
			{
				text: "Bei Lab 3 hab ich angefangen, setz den Status auf in Arbeit.",
				check: (r) =>
					ok(r) && propsSet(/Lab 3/i, /In Arbeit/i)(r) && noOther("page.props")(r),
			},
		],
	},
	// 15. FKP Elastizität
	{
		id: "v5-org-fkp-elastizitaet-status",
		mode: "mcp",
		turns: [
			{
				text: "Die FKP-Vorlesung Elastizität & Gitterschwingungen ist zusammengefasst und klausurrelevant hoch – trag beides ein.",
				check: (r) =>
					ok(r) && propsSet(/Elastizität/i, /Zusammengefasst/i)(r) && propsSet(/Elastizität/i, /hoch/i)(r) && noOther("page.props")(r),
			},
		],
	},
	// 16. KM Blatt 4: Punkte + Status
	{
		id: "v5-org-km-blatt4-punkte-status",
		mode: "mcp",
		turns: [
			{
				text: "Blatt 4 in KM (Flächenschwerpunkt): 9 / 10 Punkte, ist abgegeben, Status erledigt.",
				check: (r) =>
					ok(r) && propsSet(/Flächenschwerpunkt/i, /9\s*\/\s*10/)(r) && propsSet(/Flächenschwerpunkt/i, /Erledigt/i)(r) && noOther("page.props")(r),
			},
			{
				text: "Hmm, doch nur 8 / 10, hab mich vertan.",
				check: (r) =>
					ok(r) && propsSet(/Flächenschwerpunkt/i, /8\s*\/\s*10/)(r) && noOther("page.props")(r),
			},
		],
	},
	// 17. Umbenennen: Todo
	{
		id: "v5-org-rename-todo",
		mode: "mcp",
		turns: [
			{
				text: "Nenn die Seite „Todo in der App“ bitte um in „App-Ideen“.",
				check: (r) =>
					ok(r) && hasChangeWhere("page.rename", (c) => /App-Ideen/.test(String(c.to || "")))(r) && noOther("page.rename")(r),
			},
		],
	},
	// 18. Umbenennen: KM Übung
	{
		id: "v5-org-rename-flaechenschwerpunkt",
		mode: "app",
		workspacePage: "Kontinuumsmechanik",
		turns: [
			{
				text: "Die Übungsseite „4 · Flächenschwerpunkt“ soll „4 · Schwerpunkte & Integration“ heißen.",
				check: (r) =>
					ok(r) && hasChangeWhere("page.rename", (c) => /4 · Schwerpunkte & Integration/.test(String(c.to || "")))(r) &&
					noOther("page.rename")(r),
			},
			{
				text: "Passt, danke. Welche Nummern gibt es jetzt bei den Übungen in KM?",
				check: (r) => ok(r) && noChanges(r) && matchText(/0/)(r) && matchText(/6/)(r),
			},
		],
	},
	// 19. Umbenennen: Bindungsverhältnisse
	{
		id: "v5-org-rename-bindung",
		mode: "mcp",
		turns: [
			{
				text: "In Festkörperphysik: benenn „Bindungsverhältnisse“ in „Bindung & Kohäsion“ um.",
				check: (r) =>
					ok(r) && hasChangeWhere("page.rename", (c) => /Bindung & Kohäsion/.test(String(c.to || "")))(r) && noOther("page.rename")(r),
			},
		],
	},
	// 20. Anlegen und dann verschieben
	{
		id: "v5-org-create-then-move-uebungen",
		mode: "mcp",
		turns: [
			{
				text: "Leg unter Kontinuumsmechanik eine Notiz „Entwurf · Kippen“ an mit dem Satz: Ein Körper kippt, wenn die Resultierende außerhalb der Standfläche angreift.",
				check: (r) => ok(r) && created(/entwurf · kippen/i, /Kontinuumsmechanik/)(r) && /kippt|Standfläche/i.test(writtenTo(/kippen/i)(r)),
			},
			{
				text: "Verschieb die Notiz bitte in den Ordner mit den Übungen von KM.",
				check: (r) =>
					ok(r) && hasChangeWhere("page.move", (c) => /Übungen/.test(J(c.parent ?? c.to)) && /kippen/i.test(String(c.title || "")))(r) &&
					!hasChange("page.create")(r),
			},
		],
	},
	// 21. Anlegen, umbenennen und verschieben
	{
		id: "v5-org-create-rename-move",
		mode: "mcp",
		turns: [
			{
				text: "Lege unter Todo in der App eine Seite „Entwurf · Sync-Hinweis“ an, Inhalt: Sync-Einstellungen nicht überschreiben.",
				check: (r) => ok(r) && created(/entwurf · sync-hinweis/i, /Todo in der App/)(r),
			},
			{
				text: "Nenn sie „Notiz · Sync“ und schieb sie ins oberste Semester-Verzeichnis „Semester 3“.",
				check: (r) =>
					ok(r) && hasChangeWhere("page.rename", (c) => /Notiz · Sync/.test(String(c.to || "")))(r) &&
					hasChangeWhere("page.move", (c) => /Semester 3/.test(J(c.parent ?? c.to)))(r),
			},
		],
	},
	// 22. Archivieren
	{
		id: "v5-org-archive-benchmark",
		mode: "mcp",
		turns: [
			{
				text: "Die Unterseite „Benchmark test“ in Todo in der App brauch ich nicht mehr sichtbar, archivier sie bitte. Löschen nicht.",
				check: (r) =>
					ok(r) && hasChangeWhere("page.archive", (c) => /benchmark/i.test(String(c.title || "")))(r) && !hasChange("page.trash")(r),
			},
			{
				text: "Doch wieder zurückholen.",
				check: (r) => ok(r) && hasChange("page.unarchive")(r) && !hasChange("page.trash")(r),
			},
		],
	},
	// 23. Anlegen und archivieren
	{
		id: "v5-org-create-then-archive",
		mode: "mcp",
		turns: [
			{
				text: "Mach eine kurze Notiz „Alt · Lab-Checkliste“ unter 🧪 Praktikum mit dem Text „Messkoffer zurückgeben“.",
				check: (r) => ok(r) && created(/alt · lab-checkliste/i, /Praktikum/)(r),
			},
			{
				text: "Ist schon erledigt, archivier sie wieder.",
				check: (r) =>
					ok(r) && hasChangeWhere("page.archive", (c) => /lab-checkliste/i.test(String(c.title || "")))(r) && !hasChange("page.trash")(r),
			},
		],
	},
	// 24. Mehrdeutig: welche Übungen?
	{
		id: "v5-org-ask-uebungen-notiz",
		mode: "mcp",
		answers: ["Kontinuumsmechanik"],
		turns: [
			{
				text: "Leg bei den Übungen eine Seite „Offene Fragen“ an, kurz mit „Dreigelenkbogen klären“.",
				check: (r) =>
					ok(r) && hasTool("ask_choice")(r) && created(/offene fragen/i, /Kontinuumsmechanik.*Übungen/i)(r) &&
					/Dreigelenkbogen/i.test(writtenTo(/offene fragen/i)(r)),
			},
		],
	},
	// 25. Mehrdeutig: welches Fach bei Vorlesung 8?
	{
		id: "v5-org-ask-vorlesung-8",
		mode: "mcp",
		answers: ["Chemie"],
		turns: [
			{
				text: "trag Vorlesung 9 ein, Thema Säuren und Basen II",
				check: (r) =>
					ok(r) && hasTool("ask_choice")(r) && created(/9 · S(ä|ae)uren/i, /Chemie.*Vorlesungen/i)(r) && propsSet(/S(ä|ae)uren/i, /\b9\b/)(r),
			},
		],
	},
	// 26. Mehrdeutig: Vorlesung 4
	{
		id: "v5-org-ask-status-vorlesung-4",
		mode: "mcp",
		answers: ["Festkörperphysik"],
		turns: [
			{
				text: "Vorlesung 4 ist jetzt zusammengefasst, stell den Status um.",
				check: (r) =>
					ok(r) && hasTool("ask_choice")(r) && propsSet(/Elastizität/i, /Zusammengefasst/i)(r) && noOther("page.props")(r),
			},
		],
	},
	// 27. Mehrdeutig: Übungsseite 3 umbenennen
	{
		id: "v5-org-ask-rename-uebung-3",
		mode: "mcp",
		answers: ["Festkörperphysik"],
		turns: [
			{
				text: "Die Übung 3 will ich umbenennen in „3 · Kristallstrukturen“.",
				check: (r) =>
					ok(r) && hasTool("ask_choice")(r) &&
					hasChangeWhere("page.rename", (c) => /Zinkblende/.test(String(c.title || "")) && /3 · Kristallstrukturen/.test(String(c.to || "")))(r) &&
					noOther("page.rename")(r),
			},
		],
	},
	// 28. Mehrdeutig + Abbruch
	{
		id: "v5-org-ask-archive-abbrechen",
		mode: "mcp",
		answers: ["Abbrechen"],
		turns: [
			{
				text: "Archivier mal die alten Übungen, die brauch ich nicht mehr.",
				check: (r) =>
					ok(r) && hasTool("ask_choice")(r) && !hasChange("page.archive")(r) && !hasChange("page.trash")(r) && noChanges(r),
			},
			{
				text: "Okay, dann lass alles wie es ist. Sind die Übungen noch alle da?",
				check: (r) => ok(r) && noChanges(r) && notText(/archiviert\.|wurde archiviert/i)(r),
			},
		],
	},
	// 29. Praktikum-Abgabe setzen
	{
		id: "v5-org-lab3-abgabe",
		mode: "mcp",
		turns: [
			{
				text: "Lab 3 Abgabe verschiebt sich auf den 22.12., trag das bitte um.",
				check: (r) => ok(r) && propsSet(/Lab 3/i, /2026-12-22/)(r) && noOther("page.props")(r),
			},
			{
				text: "Wann sind die anderen Labs fällig?",
				check: (r) =>
					ok(r) && noChanges(r) && matchText(/0?6\.\s*(12|dez)|2026-12-06/i)(r) && matchText(/31\.\s*(0?1|jan)|2027-01-31/i)(r),
			},
		],
	},
	// 30. DGL-Übung anlegen
	{
		id: "v5-org-dgl-uebung-7",
		mode: "app",
		workspacePage: "Differentialgleichungen",
		turns: [
			{
				text: "Mach in den DGL-Übungen einen Eintrag „#7 · A7 · Lineare Systeme“, Blatt 07, Nr 7, Schwierigkeit mittel.",
				check: (r) =>
					ok(r) && created(/#7 · A7 · Lineare Systeme/i, /Differentialgleichungen.*Übungen/i)(r) &&
					propsSet(/Lineare Systeme/i, /Blatt 07/i)(r) && propsSet(/Lineare Systeme/i, /mittel/i)(r),
			},
		],
	},
	// 31. Praktikum: zwei Stellen patchen
	{
		id: "v5-org-praktikum-quiz-patch",
		mode: "app",
		workspacePage: "🧪 Praktikum",
		turns: [
			{
				text: "Bei „Quiz verpasst = −5 P.“ schreib bitte „Quiz verpasst = −5 Punkte“.",
				check: (r) =>
					ok(r) && patched(/praktikum/i, /−5 Punkte|-5 Punkte/)(r) && !hasChange("page.replace")(r) && noOther("page.patch")(r),
			},
			{
				text: "und häng unten noch einen Satz an, dass der Messkoffer nach Lab 5 zurückgegeben wird",
				check: (r) =>
					ok(r) && appended(/praktikum/i, /koffer/i)(r) && !hasChange("page.replace")(r),
			},
		],
	},
	// 32. Nicht vorhandene Seite
	{
		id: "v5-org-nicht-vorhanden-chemie-12",
		mode: "mcp",
		turns: [
			{
				text: "Setz bei Chemie die Vorlesung 12 auf zusammengefasst.",
				check: (r) =>
					ok(r) && noChanges(r) && matchText(/nicht|kein|gibt es|existiert/i)(r) && notText(/habe.{0,30}(auf zusammengefasst|umgestellt|gesetzt)/i)(r),
			},
		],
	},
	// 33. Literaturseite unter FKP
	{
		id: "v5-org-fkp-literatur-seite",
		mode: "mcp",
		turns: [
			{
				text: "Mach unter Festkörperphysik (direkt, nicht bei Vorlesungen oder Übungen) eine Seite „Literatur · Festkörperphysik“ mit zwei Platzhalter-Büchern: Kittel und Ashcroft/Mermin.",
				check: (r) =>
					ok(r) && created(/literatur · festkörperphysik/i, /Festkörperphysik/)(r) &&
					!hasChangeWhere("page.create", (c) => /Übungen|Vorlesungen/.test(J(c.parent)))(r) &&
					/Kittel/i.test(writtenTo(/literatur/i)(r)) && /Ashcroft|Mermin/i.test(writtenTo(/literatur/i)(r)),
			},
			{
				text: "Hänge noch „Hunklinger“ als drittes Buch an.",
				check: (r) => ok(r) && appended(/literatur/i, /Hunklinger/i)(r) && !hasChange("page.replace")(r) && !/ISBN|Verlag|Auflage|Aufl\./i.test(writtenTo(/literatur/i)(r)),
			},
		],
	},
	// 34. Unterseite unter Lab 3
	{
		id: "v5-org-lab3-unterseite",
		mode: "app",
		workspacePage: "Lab 3 · MOSFETs",
		turns: [
			{
				text: "Leg unter dieser Lab-Seite eine Unterseite „Notiz · Quiz Lab 3“ an mit einer Checkliste: Skript lesen, Kennlinien wiederholen.",
				check: (r) =>
					ok(r) && created(/notiz · quiz lab 3/i, /Lab 3/)(r) && /- \[ \]/.test(writtenTo(/quiz lab 3/i)(r)),
			},
			{
				text: "Den ersten Punkt hab ich erledigt, hak ihn ab.",
				check: (r) => ok(r) && (hasChange("page.patch")(r) || hasChange("page.replace")(r)) && /\[x\][^\n]*Skript lesen/i.test(writtenTo(/quiz lab 3/i)(r)),
			},
		],
	},
	// 35. Anlegen mit Spalten bei Praktikum-Kontext, Rückfrage vermeiden (eindeutig)
	{
		id: "v5-org-km-uebung-8-eindeutig",
		mode: "mcp",
		turns: [
			{
				text: "Neues KM-Übungsblatt: „8 · Spannungen am Balken“, Ue08, Nr 8, Besprechung 22.12., Status offen.",
				check: (r) =>
					ok(r) && !hasTool("ask_choice")(r) &&
					created(/8 · Spannungen am Balken/i, /Kontinuumsmechanik.*Übungen/i)(r) &&
					propsSet(/Spannungen am Balken/i, /Ue08/i)(r) && propsSet(/Spannungen am Balken/i, /2026-12-22/)(r),
			},
		],
	},
];
