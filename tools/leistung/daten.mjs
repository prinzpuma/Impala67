// Viele erfundene Daten für die Leistungsmessung (tools/leistung): 3.000 Seiten, 8.000 Karten, 30.000 Bewertungen,
// ein Heft mit 24.000 Strichen, eine PDF mit 120 Seiten. Schreibt eine Impala67-Exportdatei.
// Aufruf: node tools/leistung/daten.mjs <ziel.json> [Anteil, z. B. 0.15 für normale Datenmenge]
import fs from "node:fs";

const [target, share = "1"] = process.argv.slice(2);
if (!target) throw new Error("Aufruf: node tools/leistung/daten.mjs <ziel.json> [Anteil]");
const part = (n) => Math.max(1, Math.round(n * Number(share)));
const DAY = 86_400_000;
const NOW = Date.now();
const COUNT = { pages: part(3000), cards: part(8000), reviews: part(30_000), sessions: part(3000), chats: part(200) };
const HEFT = { pages: part(60), strokes: 400 };

// Fester Zufall: Jeder Lauf misst dieselben Daten.
let seed = 67;
const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const WORDS = "Kraft Moment Stab Lager Spannung Dehnung Ableitung Integral Matrix Vektor Eigenwert Sensor Regler Signal Filter Halbleiter Transistor Energie Entropie Wärme Material Stahl Kristall Diffusion Solarzelle Batterie Elektrode Strom und der die das ist mit für auf von zu im".split(" ");
const words = (n) => Array.from({ length: n }, () => WORDS[Math.floor(rnd() * WORDS.length)]).join(" ");
const block = (i) => {
	if (i % 12 === 0) return `## ${words(4)}`;
	if (i % 12 === 5) return `$$\n\\int_0^{${i}} x^2 \\, dx = \\frac{${i}^3}{3}\n$$`;
	if (i % 12 === 7) return `- [ ] ${words(8)}`;
	return i % 12 < 9 ? `${words(30 + Math.floor(rnd() * 30))} **${words(2)}** und $a_{${i}}$` : `- ${words(10)}`;
};
const doc = (n) => Array.from({ length: n }, (_, i) => block(i)).join("\n\n");

const total = 100 + Object.values(COUNT).reduce((a, b) => a + b, 0);
const step = Math.floor((290 * DAY) / total);
let t = NOW - 291 * DAY;
const events = [];
const add = (type, payload) => {
	t += step;
	events.push({ id: `mess-${events.length}`, t: new Date(t).toISOString(), type, payload });
};
const page = (id, title, content, extra = {}) => add("pageCreate", { id, title, parentId: null, content, tags: [], workspaceId: "default", ...extra });

/** Kleinste gültige PDF mit Text auf jeder Seite. */
function pdf(pages) {
	const objects = ["<< /Type /Catalog /Pages 2 0 R >>", "", "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"];
	const kids = [];
	for (let p = 0; p < pages; p++) {
		const lines = Array.from({ length: 45 }, () => `(${words(11).normalize("NFKD").replace(/[^\x20-\x7e]/g, "")}) Tj T*`).join("\n");
		const stream = `BT /F1 11 Tf 15 TL 50 780 Td (Seite ${p + 1}) Tj T*\n${lines}\nET`;
		objects.push(`<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`);
		objects.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents ${objects.length} 0 R /Resources << /Font << /F1 3 0 R >> >> >>`);
		kids.push(`${objects.length} 0 R`);
	}
	objects[1] = `<< /Type /Pages /Count ${pages} /Kids [${kids.join(" ")}] >>`;
	let out = "%PDF-1.4\n";
	const at = objects.map((body, i) => {
		const start = out.length;
		out += `${i + 1} 0 obj\n${body}\nendobj\n`;
		return start;
	});
	const xref = out.length;
	out += `xref\n0 ${at.length + 1}\n0000000000 65535 f \n${at.map((n) => `${String(n).padStart(10, "0")} 00000 n \n`).join("")}`;
	return `${out}trailer\n<< /Size ${at.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF`;
}

// Die gemessenen Seiten zuerst: Sie stehen damit oben im Seitenbaum.
page("m-mittel", "Messnotiz mittel", doc(120));
page("m-lang", "Messnotiz lang", doc(1000));
page("m-pdf", "Messskript PDF", "", { pdfId: "file:mess-pdf" });
page("m-heft", "Messheft", "", { kind: "heft" });
for (let p = 0; p < HEFT.pages; p++) {
	const ops = [{ t: "pg+", at: p, page: { id: `hp${p}`, paper: "lined" } }];
	for (let s = 0; s < HEFT.strokes; s++) {
		const x = 100 + (s % 20) * 50, y = 100 + Math.floor(s / 20) * 45;
		const pts = Array.from({ length: 25 }, (_, k) => [Math.round((x + k * 1.6) * 10) / 10, Math.round((y + Math.sin(k + s) * 12) * 10) / 10, 0.5]);
		ops.push({ t: "s+", p: `hp${p}`, o: { id: `s${p}_${s}`, tool: "pen", color: "#1a1a1a", width: 3, pts } });
	}
	add("heftOps", { pageId: "m-heft", ops });
}
const ROOTS = 40;
for (let i = 0; i < COUNT.pages; i++) {
	const parent = i < ROOTS ? null : `p${i % 7 ? Math.floor(i / 8) : i % ROOTS}`;
	page(`p${i}`, `${words(3)} ${i}`, doc(5 + Math.floor(rnd() * 25)) + (i % 3 ? `\n\n[[p${i >> 1}]]` : ""), { parentId: parent, tags: [`t${i % 20}`] });
}
for (let i = 0; i < COUNT.cards; i++) {
	add("cardCreate", { id: `c${i}`, front: `${words(8)} $x_${i}$?`, back: words(25), pageId: `p${i % COUNT.pages}`, deck: `Fach ${i % 12}::Kapitel ${i % 84}`, type: "basic" });
}
for (let i = 0; i < COUNT.reviews; i++) {
	const days = 1 + Math.floor(rnd() * 60);
	const now = new Date(t).toISOString(), due = new Date(t + days * DAY).toISOString();
	add("cardReview", {
		id: `c${Math.floor(rnd() * COUNT.cards * 0.7)}`, grade: ["hard", "good", "easy"][Math.floor(rnd() * 3)], reviewId: `r${i}`, first: false, deck: "Fach 1", intervalDays: days,
		srs: { state: "review", reps: 3, lapses: 0, step: 0, stability: days, difficulty: 5, due, last: now },
	});
}
for (let i = 0; i < COUNT.sessions; i++) {
	const end = new Date(t + 900_000).toISOString();
	add("learningSessionUpsert", { id: `l${i}`, durationSeconds: 900, startedAt: new Date(t).toISOString(), endedAt: end, updated: end, category: ["notes", "cards", "heft"][i % 3], subject: `Fach ${i % 8}`, sourceId: `p${i % COUNT.pages}` });
}
for (let i = 0; i < COUNT.chats; i++) {
	const now = new Date(t).toISOString();
	add("chatUpsert", { id: `ch${i}`, title: words(3), created: now, updated: now, messages: Array.from({ length: i ? 10 : 120 }, (_, k) => ({ mid: `m${i}-${k}`, role: k % 2 ? "assistant" : "user", content: k % 2 ? doc(12) : words(20) })) });
}
const file = Buffer.from(pdf(120), "latin1");
const blobs = { "file:mess-pdf": { meta: { name: "Messskript.pdf", size: file.length, type: "application/pdf" }, b64: file.toString("base64") } };
fs.writeFileSync(target, JSON.stringify({ app: "impala67", version: 1, exportedAt: new Date(NOW).toISOString(), events, blobs }));
console.log(`${events.length} Events, ${(fs.statSync(target).size / 1e6).toFixed(0)} MB → ${target}`);
