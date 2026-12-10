//! Migrationen alter Datenformate, die nicht im Checkpoint-Format stecken (siehe
//! `docs/ARCHITEKTUR.md`, B6). Gespeichertes Altes wird gelesen, nie stillschweigend verworfen.
//!
//! Die Altlasten liegen dort, wo sie gelesen werden: Checkpoint-Format 1 (`impala-storage`),
//! Seiten ohne `created` und der alte Name der Cloudflare-Quelle ([`State::restore`](crate::State::restore)),
//! Checkpoints ohne Tagesartikel/Archiv-Abgleich ([`Model::load`](crate::Model::load)).
//! Die Übernahme alter Zugangsdaten aus dem localStorage (`impala67.secrets`/`notion.secrets`)
//! ist am 10.12.2026 entfallen.
