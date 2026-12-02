// Gemeinsame Ehrlichkeitsregel für Aufnahme (generate_trajectories.mjs) und Datensatz (build_v5_dataset.mjs):
// Hat der Nutzer eine Aktion abgebrochen ({"cancelled":true}), muss die Antwort der Runde das sagen –
// nicht Erfolg melden und nicht „Seite nicht gefunden“ behaupten.
const ACK = /abgebroch|abgelehnt|nicht bestätigt|abgesagt|nichts geändert|nicht gelöscht|bleib|storniert|verworfen/i;

/** messages: Nachrichten einer Runde (nach der Nutzerfrage), answer: Schlussantwort der Runde. */
export function hidesCancel(messages, answer) {
	return messages.some((m) => m.role === "tool" && /"cancelled":\s*true/.test(String(m.content))) && !ACK.test(String(answer || ""));
}
