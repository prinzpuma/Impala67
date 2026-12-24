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

function clearRecognition() {
	listening = false;
	updateButton();
}

function speechRecognitionCtor() {
	return window.SpeechRecognition || window.webkitSpeechRecognition;
}

function start(type) {
	if (listening) return stopListening();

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

	const mine = recognition = new Recognition();
	recognition.lang = "de-DE";
	recognition.continuous = false;
	recognition.interimResults = false;
	recognition.maxAlternatives = 1;
	recognition.onstart = () => {
		listening = true;
		updateButton();
	};
	recognition.onresult = (event) => {
		const text = String(event.results[0][0].transcript || "").trim();
		handleResult(text);
	};
	recognition.onerror = (event) => {
		if (event.error !== "aborted") toast("Spracheingabe: " + event.error, "error");
	};
	// Ein spätes Ende der vorigen Aufnahme darf die neue nicht abhängen.
	recognition.onend = () => { if (recognition === mine) clearRecognition(); };
	try {
		recognition.start();
		return true;
	} catch (err) {
		clearRecognition();
		toast("Mikrofon konnte nicht gestartet werden: " + err.message, "error");
		return false;
	}
}

function stopListening() {
	if (recognition) {
		try { recognition.stop(); } catch { /* bereits beendet */ }
	}
	clearRecognition();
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