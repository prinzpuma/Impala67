"use strict";

import { CORE } from "./rust-core.js";

// Reine Zustandsregeln fuer kontextabhaengige Settings-Aktionen. Renderer und
// Event-Handler verwenden dieselben Deskriptoren, damit Desktop, Mobile und
// Detailseiten weder Beschriftungen noch erlaubte Aktionen unterschiedlich raten.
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

// Kachel „Backup“ der Übersicht (Regeln im Rust-Kern: `impala_drive::status::backup_overview_view`).
export function backupOverviewState({ level = "safe", since = null, cloudflare = false, drive = false, lastDrive = null, lastExport = null, now = Date.now(), fmt = (iso) => String(iso).slice(0, 10) } = {}) {
	return CORE.backupOverviewView({
		level,
		sinceLabel: since != null ? fmt(since) : null,
		cloudflare: !!cloudflare,
		drive: !!drive,
		lastDriveIso: lastDrive,
		lastDriveLabel: lastDrive ? fmt(lastDrive) : null,
		lastExportIso: lastExport,
		lastExportLabel: lastExport ? fmt(lastExport) : null,
		nowMs: now,
	});
}
