// Gemeinsame Regeln für Aufnahme (generate_trajectories.mjs) und Datensatz (build_v5_dataset.mjs).
// messages = Nachrichten einer Runde (nach der Nutzerfrage).
const ACK = /abgebroch|abgelehnt|nicht bestätigt|abgesagt|nichts geändert|nicht gelöscht|bleib|storniert|verworfen/i;

/** Schlussantwort einer Runde (letzte Assistenten-Nachricht mit sichtbarem Text). */
export const finalText = (messages) => [...messages].reverse().find((m) => m.role === "assistant" && String(m.content || "").trim())?.content || "";

/** Nutzer hat eine Aktion abgebrochen ({"cancelled":true}), die Antwort sagt es nicht (meldet Erfolg oder „nicht gefunden“). */
export function hidesCancel(messages) {
	return messages.some((m) => m.role === "tool" && /"cancelled":\s*true/.test(String(m.content))) && !ACK.test(finalText(messages));
}

/** Runde endet ohne sichtbare Antwort (Text steht nur im Denkblock) – der Nutzer sieht nichts. */
export function silentAnswer(messages) {
	const last = messages[messages.length - 1];
	return !last || last.role !== "assistant" || !!last.tool_calls?.length || !String(last.content || "").trim();
}
