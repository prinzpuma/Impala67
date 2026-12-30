//! Vektorsuche und RAG-Ranking für die PWA. Die Daten gehen einmal in den WASM-Speicher
//! (`RagIndex`), jede Anfrage übergibt nur den Abfragevektor.

use std::collections::HashMap;

use impala_search::store::ChunkVec;
use impala_search::vector::rows;
use impala_search::{ChatSearchDoc, EmbeddingIdentity, PageMeta, SettingsPlatform, VecRecord};
use serde_json::json;
use wasm_bindgen::prelude::*;

/// Hybrid-Suchindex (`rankRag`): Chunk-Vektoren, -Texte und Seitenangaben bleiben im Kern.
#[wasm_bindgen]
pub struct RagIndex {
    index: impala_search::VectorIndex,
    page_ids: Vec<String>,
    pages: HashMap<String, PageMeta>,
}

/// Teilt einen mit `\0` verbundenen String; leer ergibt keine Teile.
fn split0(s: &str) -> Vec<&str> {
    if s.is_empty() { Vec::new() } else { s.split('\0').collect() }
}

#[wasm_bindgen]
impl RagIndex {
    /// `page_ids` und `texts` mit `\0` verbunden; `chunk_counts[i]` Chunks gehören zur Seite i,
    /// ihre Vektoren stehen in dieser Reihenfolge zeilenweise in `matrix`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        page_ids: &str,
        chunk_counts: &[u32],
        texts: &str,
        matrix: &[f32],
        dim: usize,
    ) -> Result<RagIndex, JsError> {
        let page_ids: Vec<String> = split0(page_ids).into_iter().map(str::to_owned).collect();
        let texts = split0(texts);
        let n = rows(matrix, dim).map_err(|e| JsError::new(&e.to_string()))?;
        let total: usize = chunk_counts.iter().map(|&c| c as usize).sum();
        if page_ids.len() != chunk_counts.len() || texts.len() != n || total != n {
            return Err(JsError::new("Seiten, Chunk-Zahlen, Texte und Matrix passen nicht zusammen"));
        }
        let id = EmbeddingIdentity { model: "m".into(), provider_id: String::new() };
        let mut rows = matrix.chunks_exact(dim).zip(texts);
        let records: Vec<VecRecord> = chunk_counts
            .iter()
            .map(|&c| VecRecord {
                updated: None,
                model: Some(id.model.clone()),
                provider_id: None,
                chunks: rows
                    .by_ref()
                    .take(c as usize)
                    .map(|(v, t)| ChunkVec { text: t.to_owned(), vec: Some(v.to_vec()), norm: None })
                    .collect(),
            })
            .collect();
        let index = impala_search::VectorIndex::build(page_ids.iter().map(String::as_str).zip(&records), &id);
        Ok(RagIndex { index, page_ids, pages: HashMap::new() })
    }

    /// Titel (mit `\0` verbunden) und Flags (Bit 0 Papierkorb, Bit 1 Archiv) je Seite in
    /// Bau-Reihenfolge. Nur nach Änderungen an Seiten nötig, nicht je Anfrage.
    #[wasm_bindgen(js_name = setPages)]
    pub fn set_pages(&mut self, titles: &str, flags: &[u8]) -> Result<(), JsError> {
        let titles = split0(titles);
        if titles.len() != self.page_ids.len() || flags.len() != self.page_ids.len() {
            return Err(JsError::new("Seitenangaben passen nicht zum Index"));
        }
        self.pages = self
            .page_ids
            .iter()
            .zip(titles.into_iter().zip(flags))
            .map(|(id, (t, &f))| {
                (id.clone(), PageMeta { title: t.to_owned(), trashed: f & 1 != 0, archived: f & 2 != 0 })
            })
            .collect();
        Ok(())
    }

    /// Inhaltlich ähnliche Seiten (ohne Papierkorb/Archiv) als JSON-Array `[{ id, score }]`.
    /// Braucht vorher [`RagIndex::set_pages`].
    pub fn related(&self, page_id: &str, k: usize) -> String {
        let hits = impala_search::related(&self.index, &self.pages, page_id, k);
        let hits: Vec<_> = hits.iter().map(|h| json!({ "id": h.page_id, "score": h.score })).collect();
        serde_json::Value::Array(hits).to_string()
    }

    /// Treffer wie `rankRag` als JSON-Array (`pageId`, `title`, `snippet`, `score`, …).
    pub fn rank(&self, query: &str, qv: &[f32], k: usize) -> String {
        let hits = impala_search::rank_rag(&self.index, &self.pages, query, qv, k);
        let hits: Vec<_> = hits
            .iter()
            .map(|h| {
                json!({
                    "pageId": h.page_id, "title": h.title, "snippet": h.snippet, "score": h.score,
                    "semanticScore": h.semantic_score, "lexicalScore": h.lexical_score, "archived": h.archived,
                })
            })
            .collect();
        serde_json::Value::Array(hits).to_string()
    }
}

/// Abschnitte für die Einbettung (Überschriften beginnen neue, Nachbarn überlappen leicht).
#[wasm_bindgen(js_name = ragChunk)]
pub fn rag_chunk(text: &str) -> Vec<String> {
    impala_search::chunk(text)
}

/// Gesamttext einer Seite für [`rag_chunk`]: Titel, Inhalt, PDF-Volltexte und Handschrift.
/// `heft_pages`: JSON `[{ texts: [..], ocrText }]` (leer: kein Heft-Dokument geladen).
#[wasm_bindgen(js_name = ragIndexText)]
pub fn rag_index_text(
    title: &str,
    content: &str,
    pdf_text: Option<String>,
    inline_pdf_texts: Vec<String>,
    heft_pages: &str,
    heft_meta_ocr: Option<String>,
) -> String {
    let heft_pages = match serde_json::from_str::<serde_json::Value>(heft_pages) {
        Ok(serde_json::Value::Array(pages)) => pages
            .iter()
            .map(|p| impala_search::HeftPageText {
                texts: p["texts"]
                    .as_array()
                    .map(|t| t.iter().filter_map(|x| x["text"].as_str().map(str::to_owned)).collect())
                    .unwrap_or_default(),
                ocr_text: p["ocrText"].as_str().map(str::to_owned),
            })
            .collect(),
        _ => Vec::new(),
    };
    impala_search::index_text(&impala_search::IndexSource {
        title: title.to_owned(),
        content: content.to_owned(),
        pdf_text,
        inline_pdf_texts,
        heft_pages,
        heft_meta_ocr,
    })
}

/// Blob-Ids der im Inhalt eingebetteten Dateien (`:::file <id>`), ohne die Seiten-PDF.
#[wasm_bindgen(js_name = ragInlineFileIds)]
pub fn rag_inline_file_ids(content: &str, pdf_id: Option<String>) -> Vec<String> {
    impala_search::inline_file_ids(content, pdf_id.as_deref())
}

/// Ist die Datei eine PDF (MIME-Typ oder Endung)?
#[wasm_bindgen(js_name = ragIsPdf)]
pub fn rag_is_pdf(mime: Option<String>, name: Option<String>) -> bool {
    impala_search::chunk::is_pdf(mime.as_deref(), name.as_deref())
}

// ---- Befehlspalette & Einstellungs-Katalog (`web/search.js`, `web/settings-schema.js`) ----

/// Vorschau-Ausschnitt eines Seitentreffers ohne Markdown-Zeichen und ohne den Titel.
#[wasm_bindgen(js_name = searchPreview)]
pub fn search_preview(title: &str, snippet: &str) -> String {
    impala_search::page_preview(title, snippet)
}

/// Markierungsbereiche in UTF-16-Code-Units als flache Liste `[start0, end0, start1, end1, …]`.
#[wasm_bindgen(js_name = searchHighlightRanges)]
pub fn search_highlight_ranges(text: &str, query: &str, terms: Vec<String>) -> Vec<u32> {
    impala_search::highlight_ranges_utf16(text, query, &terms).into_iter().flat_map(|(s, e)| [s, e]).collect()
}

/// Formatiert den Brotkrumen-Pfad einer Seite (`Workspace › Eltern › …`).
#[wasm_bindgen(js_name = searchFormatPagePath)]
pub fn search_format_page_path(workspace_name: Option<String>, ancestor_titles: Vec<String>) -> String {
    impala_search::format_page_path(workspace_name.as_deref(), &ancestor_titles)
}

/// Filtert Schnell-Aktionen (`[[id, label], …]` als JSON) nach `query`; liefert passende IDs als JSON-Array.
#[wasm_bindgen(js_name = searchFilterActions)]
pub fn search_filter_actions(actions_json: &str, query: &str) -> String {
    let pairs: Vec<(String, String)> = serde_json::from_str(actions_json).unwrap_or_default();
    let ids = impala_search::filter_actions(&pairs, query);
    serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
}

/// Filtert und begrenzt Chats (`[{ id, title, messages: [..] }]` als JSON) für das Befehls-Menü; liefert passende Chat-IDs als JSON-Array.
#[wasm_bindgen(js_name = searchChats)]
pub fn search_chats_js(chats_json: &str, query: &str, include_messages: bool, limit: usize) -> String {
    let docs: Vec<ChatSearchDoc> = serde_json::from_str(chats_json).unwrap_or_default();
    let ids = impala_search::search_chats(&docs, query, include_messages, limit);
    serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
}

/// Der Einstellungs-Katalog einer Plattform (`"web"`, `"android"`, `"ios"`) als JSON:
/// `{ sections: [{ id, label, icon, description }], items: [{ id, section, group, label, description }] }`.
#[wasm_bindgen(js_name = settingsCatalog)]
pub fn settings_catalog(platform: &str) -> String {
    let p = SettingsPlatform::from_name(platform);
    let sections: Vec<_> = impala_search::settings_sections(p).collect();
    let items: Vec<_> = impala_search::settings_items(p).collect();
    serde_json::json!({ "sections": sections, "items": items }).to_string()
}

/// Bereichs-ID zu einem Namen, einer früheren ID oder Kurzform.
#[wasm_bindgen(js_name = resolveSettingsSection)]
pub fn resolve_settings_section(name: &str) -> String {
    impala_search::resolve_settings_section(name, SettingsPlatform::Web).to_owned()
}

/// Durchsucht die Einstellungen der PWA; liefert die IDs als JSON-Array, bester Treffer zuerst.
#[wasm_bindgen(js_name = searchSettings)]
pub fn search_settings(query: &str, limit: usize) -> String {
    let ids: Vec<&str> =
        impala_search::search_settings(query, limit, SettingsPlatform::Web).iter().map(|i| i.id).collect();
    serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
}
