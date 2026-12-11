//! Speicher-Kontrolle für alle drei Apps: das Prüfergebnis und die Texte, die die Einstellungen
//! dazu zeigen („Lokaler Speicher“ → Zeile „Speicher-Kontrolle“). Gemessen wird je Plattform
//! (SQLite: [`crate::SqliteStorage::storage_check`], PWA: IndexedDB und CacheStorage in `db.js`);
//! Bewertung und Wortlaut stehen nur hier.

/// Ergebnis der Speicher-Kontrolle; im Normalfall alles 0.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StorageCheck {
    /// Checkpoint-Bilder als Kopie, obwohl das Bild im Log liegt (sollte ein Verweis sein).
    pub checkpoint_copies: u64,
    pub checkpoint_copies_bytes: u64,
    /// Verweise auf ein Event, das es nicht (mehr) gibt (gelesen wird dann ein anderes desselben Bildes).
    pub dead_pointers: u64,
    /// Bilder, die kein Heft zeigt, älter als die Schonfrist (fallen bei der nächsten Kompaktierung).
    pub orphan_images: u64,
    pub orphan_images_bytes: u64,
    /// Dieselbe Datei in mehreren Offline-Caches (nur PWA; der Service Worker räumt beim Update auf).
    pub duplicate_cache: u64,
    pub duplicate_cache_bytes: u64,
    /// Ob der Heft-Zustand bekannt war (sonst ist `orphan_images` nicht gezählt).
    pub live_known: bool,
}

impl StorageCheck {
    pub fn ok(&self) -> bool {
        self.checkpoint_copies == 0 && self.dead_pointers == 0 && self.orphan_images == 0 && self.duplicate_cache == 0
    }

    /// Eine Zeile unter „Speicher-Kontrolle“.
    pub fn text(&self) -> String {
        if self.ok() {
            return "Nichts doppelt oder verwaist.".into();
        }
        let with = |n: u64, what: &str, bytes: u64| (n > 0).then(|| format!("{n} {what} ({})", format_mb(bytes)));
        let items: Vec<String> = [
            with(self.checkpoint_copies, "Heft-Bilder doppelt", self.checkpoint_copies_bytes),
            with(self.orphan_images, "Bilder ohne Heftseite", self.orphan_images_bytes),
            (self.dead_pointers > 0).then(|| format!("{} Verweise auf entfernte Bilder", self.dead_pointers)),
            with(self.duplicate_cache, "Dateien doppelt im Cache", self.duplicate_cache_bytes),
        ]
        .into_iter()
        .flatten()
        .collect();
        format!("{}. Verschwindet beim nächsten Aufräumen oder Update.", items.join(" · "))
    }
}

/// Rückmeldung nach „Aufräumen“: entfernte Änderungen und frei gewordener Platz.
pub fn compact_text(dropped: u64, freed_bytes: u64) -> String {
    let freed = if freed_bytes >= 1 << 20 { format!(", {} frei geworden", format_mb(freed_bytes)) } else { String::new() };
    match dropped {
        0 if freed.is_empty() => "Alles aufgeräumt – nichts zu entfernen.".into(),
        0 => format!("Aufgeräumt{freed}."),
        1 => format!("1 alte Änderung entfernt{freed}."),
        n => format!("{n} alte Änderungen entfernt{freed}."),
    }
}

/// Speichergröße wie in allen Einstellungen: „< 1 MB“, „2,5 MB“, „120 MB“, „1,2 GB“.
pub fn format_mb(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    let one = |v: f64| format!("{v:.1}").replace('.', ",");
    if mb < 1.0 {
        "< 1 MB".into()
    } else if mb < 10.0 {
        format!("{} MB", one(mb))
    } else if mb < 1024.0 {
        format!("{} MB", mb.round())
    } else {
        format!("{} GB", one(mb / 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte() {
        assert_eq!(StorageCheck::default().text(), "Nichts doppelt oder verwaist.");
        let c = StorageCheck { orphan_images: 3, orphan_images_bytes: 3 << 20, dead_pointers: 1, ..Default::default() };
        assert_eq!(c.text(), "3 Bilder ohne Heftseite (3,0 MB) · 1 Verweise auf entfernte Bilder. Verschwindet beim nächsten Aufräumen oder Update.");
        assert_eq!(compact_text(0, 0), "Alles aufgeräumt – nichts zu entfernen.");
        assert_eq!(compact_text(12, 50 << 20), "12 alte Änderungen entfernt, 50 MB frei geworden.");
        assert_eq!(format_mb(500), "< 1 MB");
        assert_eq!(format_mb(3 << 30), "3,0 GB");
    }
}
