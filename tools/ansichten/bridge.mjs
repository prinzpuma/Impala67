// Gegenstelle der Entwickler-Bridge der iPad-App (App/DevBridge.swift): Dieses Modul spielt den MCP-Server.
// Gemeinsam für tools/ansichten (Bilder) und tools/leistung (Messung).
import { execFileSync } from "node:child_process";
import { WebSocketServer } from "ws";
import { sleep } from "./gemeinsam.mjs";

export const PKG = "org.impala67.app";
const PORT = 8767;
export const BRIDGE_URL = `ws://127.0.0.1:${PORT}/?token=ansichten`;
export const sim = (...args) => execFileSync("xcrun", ["simctl", ...args], { encoding: "utf8", maxBuffer: 64 << 20 });

let socket = null;
let calls = 0;
const open = new Map();
const server = new WebSocketServer({ port: PORT, host: "127.0.0.1" });
server.on("connection", (ws) => {
	socket = ws;
	ws.on("message", (raw) => {
		const msg = JSON.parse(raw);
		if (msg.callId == null) return;
		open.get(msg.callId)?.(msg.result);
		open.delete(msg.callId);
	});
	ws.on("close", () => { if (socket === ws) socket = null; });
});
export async function call(tool, args = {}) {
	for (let i = 0; !socket && i < 60; i++) await sleep(500);
	if (!socket) throw new Error("App verbindet sich nicht mit der Bridge");
	const callId = ++calls;
	const result = await new Promise((resolve, reject) => {
		open.set(callId, resolve);
		setTimeout(() => reject(new Error(`${tool}: keine Antwort`)), 60_000);
		socket.send(JSON.stringify({ callId, tool, args }));
	});
	if (result?.error) throw new Error(result.error);
	return result;
}
export async function tap(label, { last = false, wait = 1000 } = {}) {
	const { elements } = await call("impala_ui_tree", { limit: 800 });
	let hits = elements.filter((e) => e.label === label);
	if (!hits.length) hits = elements.filter((e) => e.label.startsWith(label));
	if (!hits.length) throw new Error(`„${label}“ nicht gefunden. Sichtbar: ${[...new Set(elements.map((e) => e.label).filter(Boolean))].join(" | ").slice(0, 1500)}`);
	const hit = hits.filter((e) => e.traits.includes("button"));
	const el = (hit.length ? hit : hits).at(last ? -1 : 0);
	const result = await call("impala_tap", { index: el.index });
	if (!result.ok) throw new Error(`„${label}“ nahm den Tipp nicht an`);
	await sleep(wait);
}
export const page = async (id) => { await call("impala_run_ui_action", { action: "open_page", target: id }); await sleep(2000); };

/** Vor einem Neustart der App: Die alte Verbindung zählt nicht mehr. */
export const forget = () => { socket = null; };
export function closeBridge() {
	server.close();
	for (const ws of server.clients) ws.terminate();
}
