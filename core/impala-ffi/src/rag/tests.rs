use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

/// Wortsack-Embedder: eine Dimension je Schlüsselwort.
pub(crate) struct Bag {
    pub words: Vec<&'static str>,
    pub calls: AtomicUsize,
}

impl Bag {
    pub fn new() -> Arc<Bag> {
        Arc::new(Bag { words: vec!["katze", "integral", "hund", "wetter"], calls: AtomicUsize::new(0) })
    }
}

impl TextEmbedder for Bag {
    fn model_key(&self) -> String {
        "test-bag".into()
    }
    fn provider_id(&self) -> String {
        "test".into()
    }
    fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedFailure> {
        self.calls.fetch_add(texts.len(), Ordering::Relaxed);
        Ok(texts
            .iter()
            .map(|t| {
                let lower = t.to_lowercase();
                let mut v: Vec<f32> = self.words.iter().map(|w| lower.matches(w).count() as f32).collect();
                v.push(0.01);
                v
            })
            .collect())
    }
}

#[test]
fn index_nachfuehren_und_suchen() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let katze =
        core.create_page("Haustiere".into(), "Die Katze schläft. Eine Katze jagt Mäuse.".into(), None, None).unwrap();
    let mathe =
        core.create_page("Analysis".into(), "Das Integral einer Funktion ist die Fläche.".into(), None, None).unwrap();
    let bag = Bag::new();
    let search = SemanticSearch::new(core.clone(), bag.clone());

    assert_eq!(search.pending_pages().unwrap(), 2);
    let r = search.update(0).unwrap();
    assert_eq!((r.indexed, r.remaining), (2, 0));
    assert_eq!(search.pending_pages().unwrap(), 0);

    let hits = search.search("Wie groß ist das Integral?".into(), 3).unwrap();
    assert_eq!(hits[0].page_id, mathe);
    let hits = search.search("katze".into(), 3).unwrap();
    assert_eq!(hits[0].page_id, katze);

    // Nur geänderte Seiten werden neu eingebettet; unveränderte Abschnitte behalten den Vektor.
    let calls = bag.calls.load(Ordering::Relaxed);
    core.update_page(katze.clone(), None, Some("Die Katze schläft. Eine Katze jagt Mäuse.\n\nDer Hund bellt.".into()))
        .unwrap();
    assert_eq!(search.pending_pages().unwrap(), 1);
    let r = search.update(0).unwrap();
    assert_eq!(r.indexed, 1);
    assert!(bag.calls.load(Ordering::Relaxed) > calls);
    assert_eq!(search.search("hund".into(), 3).unwrap()[0].page_id, katze);

    // Gelöschte Seiten fallen aus dem Index; ein Neustart (neues Objekt) rechnet nichts neu.
    core.trash_page(mathe).unwrap();
    let r = search.update(0).unwrap();
    assert_eq!(r.removed, 1);
    assert!(search.search("integral".into(), 3).unwrap().iter().all(|h| h.title != "Analysis"));
    let again = SemanticSearch::new(core, bag.clone());
    let calls = bag.calls.load(Ordering::Relaxed);
    assert_eq!(again.update(0).unwrap().indexed, 0);
    assert_eq!(bag.calls.load(Ordering::Relaxed), calls);
    assert_eq!(again.search("katze".into(), 3).unwrap()[0].title, "Haustiere");
}

/// Scheitert an Texten mit „kaputt“ (seitenbezogen) bzw. an allem, wenn `offline`.
struct Picky {
    offline: bool,
}

impl TextEmbedder for Picky {
    fn model_key(&self) -> String {
        "test-picky".into()
    }
    fn provider_id(&self) -> String {
        "test".into()
    }
    fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, EmbedFailure> {
        if self.offline {
            return Err(EmbedFailure::Failed { reason: "offline".into() });
        }
        match texts.iter().find(|t| t.contains("kaputt")) {
            Some(t) => Err(EmbedFailure::Failed { reason: format!("abgelehnt: {}", t.len()) }),
            None => Ok(texts.iter().map(|_| vec![1.0, 0.01]).collect()),
        }
    }
}

#[test]
fn scheiternde_seite_haelt_den_index_nicht_auf() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let bad = core.create_page("A".into(), "kaputt".into(), None, None).unwrap();
    for i in 0..3 {
        core.create_page(format!("Seite {i}"), "Text".into(), None, None).unwrap();
    }
    let search = SemanticSearch::new(core.clone(), Arc::new(Picky { offline: false }));
    let r = search.update(0).unwrap();
    assert_eq!(r.indexed, 3);
    // Bis zur nächsten Änderung übersprungen; danach wieder versucht.
    assert_eq!(search.pending_pages().unwrap(), 0);
    core.update_page(bad, None, Some("jetzt gut".into())).unwrap();
    assert_eq!(search.update(0).unwrap().indexed, 1);

    // Scheitert alles gleich (Netz, Einrichtung): Fehler und nichts gemerkt.
    core.create_page("B".into(), "Neu".into(), None, None).unwrap();
    core.create_page("C".into(), "Neu".into(), None, None).unwrap();
    let offline = SemanticSearch::new(core, Arc::new(Picky { offline: true }));
    assert!(offline.update(0).is_err());
    assert!(offline.pending_pages().unwrap() >= 2);
}

#[test]
fn leere_seiten_halten_den_index_nicht_auf() {
    let core = ImpalaCore::open_in_memory().unwrap();
    for _ in 0..3 {
        let id = core.create_page("x".into(), String::new(), None, None).unwrap();
        core.update_page(id, Some(String::new()), None).unwrap();
    }
    let page = core.create_page("Haustiere".into(), "Katze".into(), None, None).unwrap();
    let search = SemanticSearch::new(core.clone(), Bag::new());
    // Die App ruft in kleinen Stücken, bis nichts mehr offen ist: Das muss enden.
    let runs = (0..10).take_while(|_| search.update(2).unwrap().remaining > 0).count();
    assert!(runs < 10);
    assert_eq!(search.pending_pages().unwrap(), 0);
    assert_eq!(search.search("katze".into(), 1).unwrap()[0].page_id, page);
}

#[test]
fn heft_text_wird_indexiert() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let heft = core.create_heft("Skizzen".into(), None, None).unwrap();
    let bag = Bag::new();
    let search = SemanticSearch::new(core, bag);
    let r = search.update(0).unwrap();
    // Nur der Titel („Skizzen“) – trotzdem ein Eintrag.
    assert_eq!(r.indexed, 1);
    assert_eq!(search.search("skizzen".into(), 1).unwrap()[0].page_id, heft);
}

#[test]
fn pdf_text_auch_hinter_seite_40_wird_gefunden() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let page = core.import_pdf_page("Skript.pdf".into(), vec![1]).unwrap();
    let search = SemanticSearch::new(core.clone(), Bag::new());
    search.update(0).unwrap();
    let ids = search.pdfs_without_text().unwrap();
    assert_eq!(ids.len(), 1);
    assert!(search.pdfs_without_text().unwrap().is_empty());

    // Alte PWA-Fassung: nach 40 Seiten abgeschnitten. Kommt als Blob an und gilt als unvollständig.
    let old: Vec<String> = (1..=40).map(|i| format!("[Seite {i}] Hund")).collect();
    let blob = Blob { bytes: old.join("\n\n").into_bytes(), meta: Some(json!({ "type": "text/plain" })) };
    guard(&core.shared()).storage.apply(vec![Write::PutBlob(pdf_text_key(&ids[0]), blob)]).unwrap();
    let after_restart = SemanticSearch::new(core, Bag::new());
    assert_eq!(after_restart.pdfs_without_text().unwrap(), ids);

    let mut pages = vec!["Hund ".repeat(300); 199];
    pages.push("Katze".into());
    after_restart.store_pdf_pages(ids[0].clone(), pages).unwrap();
    assert_eq!(after_restart.update(0).unwrap().indexed, 1);
    let hit = &after_restart.search("katze".into(), 1).unwrap()[0];
    assert_eq!(hit.page_id, page);
    assert!(hit.snippet.contains("[Seite 200]"));
}
