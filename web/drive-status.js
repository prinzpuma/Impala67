"use strict";

// Anmeldezustände des Kerns (`impala_drive::status`); dort entstehen auch die Statuszeilen.
export const DRIVE_AUTH_STATE = Object.freeze({
	DISCONNECTED: "disconnected",
	CONNECTING: "connecting",
	CONNECTED: "connected",
	RENEWAL_REQUIRED: "renewal-required",
});

export function isCurrentDriveAuthRequest(requestGeneration, currentGeneration) {
	return requestGeneration === currentGeneration;
}
