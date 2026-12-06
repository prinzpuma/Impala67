"use strict";

// scheduler.yield() behaelt die Task-Prioritaet bei und ist deshalb der beste
// aktuelle Browser-Pfad. Safari/ältere PWAs fallen auf einen normalen Task zurück.
export function yieldToMain() {
	if (typeof globalThis.scheduler?.yield === "function") return globalThis.scheduler.yield();
	return new Promise((resolve) => setTimeout(resolve, 0));
}
