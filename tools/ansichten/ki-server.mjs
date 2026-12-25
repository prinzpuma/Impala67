// Nachgestellte KI (OpenAI-kompatibel) für Bilder ohne Schlüssel: Auf die erste Frage ruft sie
// `create_worksheet` auf, danach bestätigt sie kurz. Sie hört auf dem Port der Quelle „Lokal (LM Studio)“.
// Beide Bilder-Skripte starten sie selbst.
import http from "node:http";

export const KI_PORT = 1234;
export const KI_MODELL = "local-model";

const BLATT = {
	title: "Übung: Ableitungen", subject: "Mathematik", duration: "20 Min", badge: "Übung", accent: "blue", include_solutions: true,
	blocks: [
		{ type: "merksatz", label: "Merke", text: "Produktregel: $(u \\cdot v)' = u' \\cdot v + u \\cdot v'$" },
		{ type: "rechenbox", title: "Produktregel", points: 4, prompt: "Leite ab: $f(x) = x^2 \\cdot e^x$", solution: "$f'(x) = (2x + x^2) \\cdot e^x$", hint: "Setze $u = x^2$ und $v = e^x$.", paper: "grid", height: "md" },
		{ type: "rechenbox", title: "Kettenregel", points: 3, prompt: "Bestimme $\\frac{d}{dx} \\sqrt{1 + x^2}$", solution: "$\\frac{x}{\\sqrt{1 + x^2}}$", paper: "lined", height: "sm" },
		{ type: "lueckentext", title: "Begriffe", points: 3, wordbank: true, text: "Eine Funktion ist {{differenzierbar}}, wenn der {{Grenzwert}} des Differenzenquotienten existiert. Dann ist sie auch {{stetig}}." },
		{ type: "zuordnung", title: "Funktion und Ableitung", points: 3, pairs: [{ left: "$\\sin x$", right: "$\\cos x$" }, { left: "$\\ln x$", right: "$\\frac{1}{x}$" }, { left: "$e^x$", right: "$e^x$" }] },
		{ type: "matrix", title: "Werte", points: 2, headers: ["$f(0)$", "$f'(0)$"], rows: [{ label: "$x^2$", cells: ["0", "0"] }, { label: "$e^x$", cells: [{ value: "1", given: true }, "1"] }] },
		{ type: "kurzcheck", title: "Wahr oder falsch", points: 2, items: [{ q: "Jede stetige Funktion ist differenzierbar.", a: "F" }, { q: "$(x^3)' = 3x^2$", a: "W" }] },
	],
};

export function startKi() {
	const server = http.createServer(async (req, res) => {
		let body = "";
		for await (const part of req) body += part;
		if (req.method !== "POST") {
			res.setHeader("content-type", "application/json");
			res.end(JSON.stringify({ data: [{ id: KI_MODELL }] }));
			return;
		}
		const { stream, messages = [], tools = [] } = JSON.parse(body || "{}");
		const results = messages.filter((m) => m.role === "tool");
		for (const m of results.slice(-1)) console.log(`  KI: Antwort des Werkzeugs: ${JSON.stringify(m.content).slice(0, 400)}`);
		const call = !results.length && tools.some((t) => t.function?.name === "create_worksheet");
		const message = call
			? { role: "assistant", tool_calls: [{ index: 0, id: "blatt-1", type: "function", function: { name: "create_worksheet", arguments: JSON.stringify(BLATT) } }] }
			: { role: "assistant", content: "Dein Arbeitsblatt **Übung: Ableitungen** ist fertig. Die Lösungen liegen auf der letzten Seite." };
		const finish = call ? "tool_calls" : "stop";
		console.log(`  KI: Anfrage mit ${tools.length} Werkzeugen, Antwort: ${finish}`);
		if (stream) {
			res.setHeader("content-type", "text/event-stream");
			res.end([{ delta: message, finish_reason: null }, { delta: {}, finish_reason: finish }].map((c) => `data: ${JSON.stringify({ choices: [{ index: 0, ...c }] })}\n\n`).join("") + "data: [DONE]\n\n");
		} else {
			res.setHeader("content-type", "application/json");
			res.end(JSON.stringify({ choices: [{ index: 0, message, finish_reason: finish }] }));
		}
	});
	server.listen(KI_PORT, "127.0.0.1");
	return server;
}
