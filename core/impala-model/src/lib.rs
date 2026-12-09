//! Datenmodell der App: Event-Typen, Reducer (Event → Zustand), Laden aus Checkpoint und Log,
//! Event-Reihenfolge, 3-Wege-Merge und Sync-Konflikte, Abfragen und Lernwarteschlange.
//!
//! Maßstab ist `web/state.js` (mit `event-order.js`, `db.js` merge3/Import-Konflikte,
//! `conflict-ui.js`): Derselbe Log ergibt in Rust denselben gespeicherten Zustand wie in JS
//! (Golden-Tests in `tests/`), Checkpoints sind in beide Richtungen austauschbar.

pub mod analysis;
pub mod card_transfer;
pub mod changes;
pub mod conflict;
pub mod conflict_text;
pub mod db_view;
pub mod duplicate;
pub mod fach_pages;
pub mod event;
pub mod js;
pub mod jsmap;
pub mod kleinteile;
pub mod learning_time;
pub mod mastery;
pub mod library;
pub mod merge;
pub mod migrate;
pub mod model;
pub mod order;
pub mod query;
mod record;
pub mod reduce;
pub mod relative_time;
pub mod review_log;
pub mod search;
pub mod settings_view;
pub mod stats;
pub mod study;
pub mod study_hints;
pub mod tree;
pub mod types;

pub use card_transfer::{
    ParsedCards, PlainCard, card_key, duplicate_count, export_csv, export_txt, parse_card_text, parse_csv,
    parse_impala_txt, parse_table_cards, strip_html,
};
pub use changes::{Ids, Touched, touched};
pub use event::{Event, LogEvent};
pub use jsmap::JsMap;
pub use merge::{Merge3, merge3};
pub use model::{CheckpointSave, Dispatched, HeftMeta, LoadReport, Model};
pub use order::{OrderTimes, order_keys, reorder_safe};
pub use reduce::{Effects, Live};
pub use types::{
    Card, ChatSession, Deck, GnFolder, Grade, HomeArticle, LearningSession, Page, Review, Settings, State, Telemetry,
    Workspace,
};
