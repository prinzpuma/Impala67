"use strict";

// Reine Zustandsregeln fuer kontextabhaengige Settings-Aktionen. Renderer und
// Event-Handler verwenden dieselben Deskriptoren, damit Desktop, Mobile und
// Detailseiten weder Beschriftungen noch erlaubte Aktionen unterschiedlich raten.
export function driveActionState({ hasClient = false, connected = false, needsLogin = false } = {}) {
	if (!hasClient) return { action: "setup", label: "Drive einrichten" };
	if (needsLogin) return { action: "sync", label: "Jetzt sichern" };
	if (connected) return { action: "sync", label: "Drive synchronisieren" };
	return { action: "sync", label: "Mit Google anmelden & synchronisieren" };
}

export function cloudflareActionState({ status = "disconnected", configured = false } = {}) {
	if (status === "syncing") return { action: "sync", label: "Cloudflare synchronisiert…", disabled: true };
	if (status === "connecting") return { action: "connect", label: "Cloudflare verbindet…", disabled: true };
	if (status === "connected") return { action: "sync", label: "Cloudflare synchronisieren" };
	if (status === "error" && configured) return { action: "connect", label: "Cloudflare erneut verbinden" };
	if (configured) return { action: "connect", label: "Cloudflare verbinden & synchronisieren" };
	return { action: "setup", label: "Cloudflare einrichten" };
}

export function backupActionState({ hasBackup = false, busy = false } = {}) {
	if (busy) return { label: "Backup wird erstellt…", disabled: true };
	return { label: hasBackup ? "Backup erneut erstellen" : "Backup erstellen" };
}

export function updateActionState(mode = "check", version = "") {
	if (mode === "checking") return { mode, label: "Prüfe…", disabled: true };
	if (mode === "install") return { mode, label: version ? "Update v" + version + " installieren" : "Update installieren" };
	if (mode === "reload") return { mode, label: "App neu laden" };
	if (mode === "installing") return { mode, label: "Update wird geladen…", disabled: true };
	return { mode: "check", label: "Nach Updates suchen" };
}

// Ab diesem Alter gilt die letzte eigenständige Sicherung (Drive oder Datei) als alt.
export const BACKUP_SNAPSHOT_OLD_MS = 14 * 24 * 3600e3;

// Kachel „Backup“ der Übersicht. level/since aus backup-status.js (liegt Ungesichertes nur hier?),
// dazu das Alter der jüngsten eigenständigen Sicherung: Der Live-Sync gleicht auch Löschungen ab
// und ersetzt deshalb kein Backup. action: now (Sync + Drive, Drive darf neu anmelden) ·
// export (JSON-Datei) · manage (nur Verweis auf Sync & Backup).
export function backupOverviewState({ level = "safe", since = null, cloudflare = false, drive = false, lastDrive = null, lastExport = null, now = Date.now(), fmt = (iso) => String(iso).slice(0, 10) } = {}) {
	const live = cloudflare ? " · Live-Sync aktiv" : "";
	const fresh = drive ? { action: "now", label: "Jetzt sichern" } : { action: "export", label: "Backup erstellen" };
	if (level === "stale") return { tone: "warn", text: "Ungesichert seit " + fmt(since), action: "now", label: "Jetzt sichern" };
	// Ohne Sync zählt eine exportierte Datei; deren Alter bewertet der Rest unten.
	if (level === "local" && !lastExport) return { tone: "warn", text: "Daten liegen nur auf diesem Gerät", ...fresh };
	const latest = [["Google Drive", lastDrive], ["Datei", lastExport]]
		.map(([source, iso]) => ({ source, iso, t: Date.parse(iso) }))
		.filter((s) => Number.isFinite(s.t))
		.sort((a, b) => b.t - a.t)[0];
	if (!latest) return { tone: "idle", text: (cloudflare ? "Live-Sync aktiv · noch keine eigene Sicherung" : "Noch kein Backup"), ...fresh };
	const days = Math.floor((now - latest.t) / 864e5);
	if (now - latest.t >= BACKUP_SNAPSHOT_OLD_MS) return { tone: "warn", text: "Letzte Sicherung vor " + days + " Tagen (" + latest.source + ")" + live, ...fresh };
	return { tone: "ok", text: "Gesichert " + fmt(latest.iso) + " (" + latest.source + ")" + live, action: "manage" };
}
