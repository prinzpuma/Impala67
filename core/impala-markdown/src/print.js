// Formeln und Diagramme setzen, auf Bilder und Schriften warten; danach ist `printReady` erfüllt.
window.printReady = new Promise((done) => addEventListener("load", done)).then(async () => {
	const within = (work, ms) => Promise.race([work, new Promise((done) => setTimeout(done, ms))]);
	if (window.katex) for (const el of document.querySelectorAll("[data-tex]")) {
		try { katex.render(el.dataset.tex, el, { displayMode: el.localName === "div", throwOnError: false }); } catch { /* TeX bleibt stehen */ }
	}
	const diagrams = [...document.querySelectorAll(".diagram-source")];
	if (window.mermaid && diagrams.length) {
		mermaid.initialize({ startOnLoad: false, theme: "default", securityLevel: "strict", suppressErrorRendering: true });
		for (const [i, el] of diagrams.entries()) {
			// Fehlerhaftes Diagramm: Der Quelltext bleibt stehen.
			try { el.innerHTML = (await mermaid.render("print" + i, el.textContent)).svg; el.className = "diagram"; } catch { document.getElementById("dprint" + i)?.remove(); }
		}
	}
	await within(Promise.all([...document.images].map((img) => img.complete || new Promise((done) => { img.onload = img.onerror = done; }))), 8000);
	for (const img of document.querySelectorAll("figure img")) if (!img.naturalWidth) {
		const note = document.createElement("div");
		note.className = "file";
		note.textContent = "Bild nicht verfügbar" + (img.alt ? ": " + img.alt : "");
		img.closest("figure").replaceWith(note);
	}
	if (document.fonts) await within(document.fonts.ready, 4000);
	// Zu breite Formeln kleiner setzen (Breite steht erst mit den Schriften fest): Auf Papier lässt sich nicht schieben.
	for (const el of document.querySelectorAll("div.tex")) {
		if (el.clientWidth && el.scrollWidth > el.clientWidth) el.style.fontSize = Math.max(45, 98 * el.clientWidth / el.scrollWidth) + "%";
	}
}).catch((err) => console.warn("Druckansicht:", err)).then(() => {
	window.Impala?.ready?.();
	window.webkit?.messageHandlers?.ready?.postMessage(1);
});
