"use strict";
// anki-stats.js — Statistik-Tab der Karteikarten.
// Reine Auswertung: Eingaben sind Kennzahlen aus dem Rust-Kern (STATE.learningStats),
// samt fertiger Texte (`d.texts`, impala-model stats_text.rs), Ausgabe ist Markup. Styles: css/anki.css („Statistik“).
import { U } from "./util.js";

const esc = (s) => U.esc(s);

// Kennzahl-Karte und Abschnittstitel: auch Übersicht und Archiv (render-anki.js) nutzen diese Form.
export function statHtml({ label, value, note = "", tag = "div", cls = "", valueCls = "", attrs = "" }) {
	return "<" + tag + ' class="anki-stat ' + cls + '"' + (attrs ? " " + attrs : "") + "><small>" + label + '</small><b class="' + valueCls + '">' + value + "</b>" +
		(note ? "<span>" + note + "</span>" : "") + "</" + tag + ">";
}
const sec = (h) => ankiSec(esc(h.title), esc(h.note));
export function ankiSec(title, note = "") {
	return '<div class="anki-sec"><h2>' + title + "</h2>" + (note ? '<p class="anki-note">' + note + "</p>" : "") + "</div>";
}

// PERF: ein Formatter für alle Balken statt eines neuen pro Aufruf (gleiche Ausgabe).
const SHORT_DATE_FMT = new Intl.DateTimeFormat("de-DE", { day: "numeric", month: "short" });
const shortDate = (k) => {
	if (!k) return "";
	const [y, m, d] = String(k).split("-").map(Number);
	return Number.isFinite(y) && Number.isFinite(m) && Number.isFinite(d)
		? SHORT_DATE_FMT.format(new Date(y, m - 1, d))
		: "";
};

// ---------- Markup ----------

const kpisHtml = (d) => d.texts.tiles.map((k) => statHtml({ label: esc(k.label), value: esc(k.value), note: esc(k.note) })).join("");

function bestandHtml(d) {
	if (!d.n) return "";
	const parts = [["neu", "Neu"], ["lernen", "Lernen"], ["wiederholen", "Wiederholen"], ["ausgesetzt", "Ausgesetzt"]];
	const bar = parts.filter(([k]) => d.bestand?.[k]).map(([k, l]) => '<i class="st-' + k + '" style="flex:' + d.bestand[k] + '" title="' + l + ": " + d.bestand[k] + '"></i>').join("");
	const legend = parts.map(([k, l]) => '<span><i class="st-' + k + '"></i>' + l + " <b>" + (d.bestand?.[k] || 0) + "</b></span>").join("");
	return sec(d.texts.stock) +
		'<div class="anki-stack">' + bar + '</div><div class="anki-legend">' + legend + "</div>";
}

function activityHtml(d) {
	const series = d.series || [];
	const max = Math.max(1, ...series.map((s) => s.n));
	const bars = series.map((s) => {
		const key = s.date || s.k || "";
		return '<div class="bar-wrap" title="' + shortDate(key) + ": " + s.n + '"><div class="bar" style="height:' + Math.round(s.n / max * 100) + '%"></div><div class="bar-label">' + Number(key.slice(8)) + "</div></div>";
	}).join("");
	return sec(d.texts.activity) + '<div class="bar-chart">' + bars + "</div>";
}

function forecastHtml(d) {
	if (!d.forecast?.length) return "";
	const max = Math.max(1, ...d.forecast.map((x) => x.n));
	const bars = d.forecast.map((x, i) => {
		const label = d.texts.forecastDays[i];
		return '<div class="bar-wrap" title="' + label + ": " + x.n + '"><div class="bar" style="height:' + Math.round(x.n / max * 100) + '%"></div><div class="bar-label"><b>' + x.n + "</b>" + label + "</div></div>";
	}).join("");
	return sec(d.texts.forecast) + '<div class="bar-chart forecast">' + bars + "</div>";
}

function decksHtml(d) {
	if (!d.decks || d.decks.length < 2) return "";
	const rows = d.decks.map((r, i) => {
		const t = d.texts.deckRows[i];
		const meter = r.rate == null ? "" : '<span class="anki-meter"><i style="width:' + Math.round(r.rate * 100) + '%"></i></span>';
		return "<tr><td>" + esc(t.name) + "</td><td>" + r.n + "</td><td>" + r.due + "</td><td>" + t.mature + "</td><td>" + meter + t.rate + "</td></tr>";
	}).join("");
	return sec(d.texts.decks) +
		'<table class="lib-table anki-decks"><thead><tr><th>Stapel</th><th>Karten</th><th>Fällig</th><th>Sicher</th><th>Trefferquote</th></tr></thead><tbody>' + rows + "</tbody></table>";
}

function hardHtml(d) {
	if (!d.hard || !d.hard.length) return "";
	const rows = d.hard.map((c, i) => {
		const t = d.texts.hardCards[i];
		return '<div class="anki-row"><span><b>' + esc(t.title) + "</b><small>" + esc(t.note) + "</small></span>" +
			'<button class="btn-sm" data-ankiedit="' + esc(c.id) + '">Bearbeiten</button></div>';
	}).join("");
	return sec(d.texts.hard) + '<div class="anki-rows">' + rows + "</div>";
}

function retentionHtml(d) {
	const rows = d.texts.retentionRows.map((r) => "<tr><td>" + r.label + "</td><td>" + r.reviews + "</td><td>" + r.correct + "</td></tr>").join("");
	return sec(d.texts.retention) +
		'<table class="lib-table retention-table"><thead><tr><th>Abstand</th><th>Wiederholungen</th><th>Richtig</th></tr></thead><tbody>' + rows + "</tbody></table>";
}

// GitHub-artige Heatmap: 53 Wochen × 7 Tage, Farbstufe = Wiederholungen pro Tag
function heatmapHtml(d) {
	const cells = d.heatmap.map((c) => '<div class="heat-cell l' + c.level + '" title="' + c.date + ": " + c.n + ' Wiederholungen"></div>').join("");
	return sec(d.texts.year) + '<div class="heatmap-wrap"><div class="heatmap">' + cells + "</div></div>";
}

// Seite zusammensetzen. analyseHtml ist die bestehende Lern-Analyse (lernmuster.js) — Beobachtungen, keine Regeln.
export function statsPageHtml(d, analyseHtml = "") {
	return '<p class="anki-lead">' + esc(d.texts.lead) + "</p>" + heatmapHtml(d) +
		'<div class="anki-kpis">' + kpisHtml(d) + "</div>" +
		'<div class="anki-pair"><section>' + activityHtml(d) + "</section><section>" + forecastHtml(d) + "</section></div>" +
		bestandHtml(d) + hardHtml(d) + decksHtml(d) + retentionHtml(d) + analyseHtml;
}
