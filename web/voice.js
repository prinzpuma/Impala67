"use strict";
import { S } from "./state.js";
import { U } from "./util.js";
import { icon } from "./icons.js";

// voice.js — Web Speech API für Eingabe/Ausgabe. WICHTIG (27. Juli): früher griff
// diese Datei auf window.S / window.U / window.CHAT_FULLSCREEN zu — die gibt es in
// dieser Modul-App nicht, das Senden brach also still ab. Jetzt echte Importe und
// das Absenden läuft über den Composer (siehe onresult).
let recognition = null;
let listening = false;
// Sprachausgabe ist zunächst bewusst deaktiviert; der Voice-Modus transkribiert
// nur und nutzt anschließend den vorhandenen Chat. Für späterer Aktivierung
// reicht es, diesen Standardwert bzw. eine Settings-Option auf true zu setzen.
let outputEnabled = false;
let speakNextReply = false;

function toast(message, kind) {
	U.toast(message, kind || "success");
}

// SVG-Icons statt Emoji/Textzeichen — passend zu den übrigen Icons der App.
const MIC_SVG = icon("mic");
const STOP_SVG = icon("stop");

function updateButton() {
	document.querySelectorAll("#btnVoice, #btnVoiceFull").forEach((btn) => {
		btn.classList.toggle("active", listening);
		btn.innerHTML = listening ? STOP_SVG : MIC_SVG;
		btn.title = listening ? "Aufnahme stoppen" : "Spracheingabe starten (Alt+Leertaste)";
	});
}

// Nur die laufende Aufnahme `rec` abschließen: Das späte `onend` einer schon gestoppten beendete sonst
// die Anzeige der inzwischen neu gestarteten.
function clearRecognition(rec) {
	if (recognition !== rec) return;
	recognition = null;
	listening = false;
	updateButton();
}

function speechRecognitionCtor() {
	return window.SpeechRecognition || window.webkitSpeechRecognition;
}

function start(type) {
	// Auch solange der Browser noch nach dem Mikrofon fragt: ein zweiter Klick startet keine zweite Aufnahme.
	if (recognition) return stopListening();

	const handleResult = (text) => {
		if (!text) return;
		const full = (type || "side") === "full";
		const input = document.getElementById(full ? "mainChatInput" : "chatInput");
		const form = document.getElementById(full ? "mainChatForm" : "chatForm");
		if (!input || !form) return toast("Chat-Eingabe ist nicht offen.", "error");
		input.value = input.value.trim() ? input.value.trim() + " " + text : text;
		input.dispatchEvent(new Event("input", { bubbles: true }));
		// Während die KI noch antwortet, bleibt das Gesprochene im Feld stehen, statt verloren zu gehen.
		if (S.aiBusy) {
			toast("Die KI antwortet noch — dein Text steht im Eingabefeld.");
			return;
		}
		speakNextReply = true;
		form.requestSubmit();
	};

	const Recognition = speechRecognitionCtor();
	if (!Recognition) {
		toast("Spracheingabe wird von diesem Browser nicht unterstützt.", "error");
		return false;
	}
	if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
		toast("Mikrofonzugriff ist nicht verfügbar.", "error");
		return false;
	}

	const rec = recognition = new Recognition();
	rec.lang = "de-DE";
	rec.continuous = false;
	rec.interimResults = false;
	rec.maxAlternatives = 1;
	rec.onstart = () => {
		if (recognition !== rec) return;
		listening = true;
		updateButton();
	};
	rec.onresult = (event) => {
		const text = String(event.results[0][0].transcript || "").trim();
		handleResult(text);
	};
	rec.onerror = (event) => {
		if (event.error !== "aborted") toast("Spracheingabe: " + event.error, "error");
	};
	rec.onend = () => clearRecognition(rec);
	try {
		rec.start();
		return true;
	} catch (err) {
		clearRecognition(rec);
		toast("Mikrofon konnte nicht gestartet werden: " + err.message, "error");
		return false;
	}
}

function stopListening() {
	const rec = recognition;
	if (rec) {
		try { listening ? rec.stop() : rec.abort(); } catch { /* bereits beendet */ }
	}
	clearRecognition(rec);
}

function plainText(text) {
	return String(text || "")
		.replace(/```[\s\S]*?```/g, "")
		.replace(/!?(\[[^\]]*\])\([^)]*\)/g, "$1")
		.replace(/[#$*_~`>|]/g, " ")
		.replace(/\$+/g, " ")
		.replace(/\s+/g, " ")
		.trim();
}

function speak(text) {
	if (!window.speechSynthesis) return false;
	const content = plainText(text);
	if (!content) return false;
	window.speechSynthesis.cancel();
	const utterance = new SpeechSynthesisUtterance(content);
	utterance.lang = "de-DE";
	const germanVoice = window.speechSynthesis.getVoices().find((voice) => /^de([_-]|$)/i.test(voice.lang));
	if (germanVoice) utterance.voice = germanVoice;
	window.speechSynthesis.speak(utterance);
	return true;
}

function consumeReply() {
	const shouldSpeak = outputEnabled && speakNextReply;
	speakNextReply = false;
	return shouldSpeak;
}

function stop() {
	stopListening();
	speakNextReply = false;
	if (window.speechSynthesis) window.speechSynthesis.cancel();
}

function isActive() {
	return listening || !!(window.speechSynthesis && window.speechSynthesis.speaking);
}

export const VOICE = { start, toggle: start, stopListening, stop, speak, consumeReply, isActive };