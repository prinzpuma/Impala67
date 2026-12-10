//! Schulnoten (`web/schulnoten.js`), Lernzeit-Sitzungen (`web/lernzeit.js`) und Tagesartikel der
//! Startseite (`web/home-article.js`) als typisierte Datensätze. Geschrieben wird mit denselben
//! Events und Payloads wie die PWA (`gradeAdd`/`gradeDelete`, `learningSessionUpsert`/`Delete`,
//! `homeArticleUpsert`).

use impala_model::types::{HomeArticle, LearningSession};
use impala_model::{js, kleinteile};
use serde_json::{Value, json};

use std::sync::Arc;

use crate::zone::{DeviceZone, local_zone};
use crate::{CoreError, ImpalaCore, invalid, not_found};

mod learning_time;
mod extras;
pub use learning_time::*;

// ---------------------------------------------------------------------------
// Schulnoten

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GradeInfo {
    pub id: String,
    pub subject: String,
    /// 1,0 (beste) bis 6,0.
    pub grade: f64,
    /// Gewichtung, mindestens 0,25.
    pub weight: f64,
    /// Datum `JJJJ-MM-TT`.
    pub date: String,
    pub comment: String,
    pub created: String,
}

/// Noten eines Fachs mit gewichtetem Durchschnitt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SubjectGrades {
    pub subject: String,
    /// Gewichteter Durchschnitt auf zwei Stellen gerundet.
    pub average: Option<f64>,
    /// Neueste zuerst.
    pub grades: Vec<GradeInfo>,
}

// Regeln (gültige Noten, Fach „Allgemein“, Datum aus Anlagezeit, Reihenfolge, Schnitt) wie in der
// PWA aus `impala_model::kleinteile`; hier nur die Übersetzung in UniFFI-Typen.
fn grade_info(g: kleinteile::GradeInfo) -> GradeInfo {
    let kleinteile::GradeInfo { id, subject, grade, weight, date, comment, created } = g;
    GradeInfo { id, subject, grade, weight, date, comment, created }
}

// ---------------------------------------------------------------------------
// Tagesartikel

/// Notiz, aus der ein Tagesartikel entstand.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ArticleSource {
    pub id: String,
    pub title: String,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HomeArticleInfo {
    pub id: String,
    /// Tag `JJJJ-MM-TT`.
    pub day: String,
    pub created: String,
    pub updated: String,
    /// Gelesen am; gilt auf allen Geräten.
    pub read_at: Option<String>,
    pub title: String,
    /// Artikeltext als Markdown.
    pub body: String,
    pub topics: Vec<String>,
    pub focus: Option<String>,
    pub sources: Vec<ArticleSource>,
}

/// Eingabe für `save_home_article`; ohne `id` entsteht ein neuer Artikel.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HomeArticleInput {
    pub id: Option<String>,
    pub day: String,
    pub title: String,
    pub body: String,
    pub topics: Vec<String>,
    pub focus: Option<String>,
    pub sources: Vec<ArticleSource>,
}

fn article_info(a: &HomeArticle) -> HomeArticleInfo {
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    let topics = match a.get("topics") {
        Some(Value::Array(list)) => list.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect(),
        _ => Vec::new(),
    };
    let sources = match a.get("sources") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|s| {
                Some(ArticleSource {
                    id: s.get("id")?.as_str()?.to_owned(),
                    title: s.get("title").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    archived: s.get("archived").is_some_and(js::truthy),
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    HomeArticleInfo {
        id: text(&a.id),
        day: text(&a.day),
        created: text(&a.created),
        updated: text(&a.updated),
        read_at: a.read_at.clone().filter(|r| !r.is_empty()),
        title: text(&a.title),
        body: text(&a.body),
        topics,
        focus: opt_text(a.get("focus")),
        sources,
    }
}

/// Payload des Events (`archived` nur, wenn gesetzt – wie in der PWA).
fn article_payload(a: &HomeArticleInfo) -> Value {
    let sources: Vec<Value> = a
        .sources
        .iter()
        .map(|s| {
            if s.archived {
                json!({ "id": s.id, "title": s.title, "archived": true })
            } else {
                json!({ "id": s.id, "title": s.title })
            }
        })
        .collect();
    json!({
        "id": a.id, "day": a.day, "created": a.created, "updated": a.updated, "readAt": a.read_at,
        "topics": a.topics, "focus": a.focus, "title": a.title, "body": a.body, "sources": sources,
    })
}

#[uniffi::export]
impl ImpalaCore {
    /// Alle Noten (ohne gelöschte), neueste zuerst.
    pub fn grades(&self) -> Vec<GradeInfo> {
        kleinteile::all_grades(self.lock().model.state()).into_iter().map(grade_info).collect()
    }

    /// Noten je Fach mit gewichtetem Durchschnitt, Fächer alphabetisch.
    pub fn grades_by_subject(&self) -> Vec<SubjectGrades> {
        let round = |a: f64| (a * 100.0).round() / 100.0;
        kleinteile::grades_by_subject(self.lock().model.state())
            .into_iter()
            .map(|s| SubjectGrades {
                subject: s.subject,
                average: s.average.map(round),
                grades: s.grades.into_iter().map(grade_info).collect(),
            })
            .collect()
    }

    /// Note eintragen; liefert ihre ID. `grade` 1…6, `weight` mindestens 0,25 (Standard 1), `date`
    /// als `JJJJ-MM-TT` im Ortskalender der App (wie die PWA; der Kern kennt nur den UTC-Tag).
    pub fn add_grade(
        &self,
        subject: String,
        grade: f64,
        weight: Option<f64>,
        date: String,
        comment: Option<String>,
    ) -> Result<String, CoreError> {
        let subject = subject.trim().to_owned();
        let date = date.trim().to_owned();
        if subject.is_empty() || !grade.is_finite() || !(1.0..=6.0).contains(&grade) || date.len() != 10 {
            return Err(invalid("Bitte Fach, Datum und eine Note von 1 bis 6 angeben"));
        }
        let weight = weight.filter(|w| w.is_finite() && *w != 0.0).unwrap_or(1.0).max(0.25);
        let id = uuid::Uuid::new_v4().to_string();
        let payload = json!({
            "id": id, "subject": subject, "grade": grade, "weight": weight, "date": date,
            "comment": comment.unwrap_or_default().trim(),
        });
        self.lock().dispatch("gradeAdd", payload)?;
        Ok(id)
    }

    /// Note löschen (bleibt im Log als gelöscht markiert).
    pub fn delete_grade(&self, id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        if !inner.model.state().grades.contains_key(&id) {
            return Err(not_found("grade", &id));
        }
        inner.dispatch("gradeDelete", json!({ "id": id }))?;
        Ok(())
    }

    /// Lernsitzungen (ohne gelöschte), neueste zuerst.
    pub fn learning_sessions(&self) -> Vec<LearningSessionInfo> {
        let inner = self.lock();
        let mut list: Vec<LearningSessionInfo> =
            inner.model.state().learning_sessions.values().filter(|s| !s.truthy("deleted")).map(session_info).collect();
        list.sort_by(|a, b| js::cmp(&b.started_at, &a.started_at));
        list
    }

    pub fn learning_session(&self, id: String) -> Option<LearningSessionInfo> {
        let inner = self.lock();
        inner.model.state().learning_sessions.get(&id).filter(|s| !s.truthy("deleted")).map(session_info)
    }

    /// Lernsitzung anlegen oder (mit bekannter `id`) ersetzen; liefert die ID. Abschnitte ohne Anfang
    /// oder Ende fallen weg. Eine gelöschte Sitzung bleibt gelöscht, wenn die Löschung neuer ist.
    pub fn save_learning_session(&self, input: LearningSessionInput) -> Result<String, CoreError> {
        if input.started_at.is_empty() || input.ended_at.is_empty() {
            return Err(invalid("Beginn und Ende der Lernsitzung fehlen"));
        }
        let id = input.id.filter(|i| !i.is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let segments: Vec<Value> =
            input.segments.iter().map(|s| json!({ "startedAt": s.started_at, "endedAt": s.ended_at })).collect();
        let mut payload = json!({
            "id": id, "startedAt": input.started_at, "endedAt": input.ended_at,
            "durationSeconds": input.duration_seconds, "segments": segments,
            "category": if input.category.is_empty() { "other" } else { input.category.as_str() },
        });
        // Fehlende Felder bleiben weg: der Kern behält dann den alten Wert.
        for (key, value) in
            [("subject", input.subject), ("subjectSource", input.subject_source), ("sourceId", input.source_id)]
        {
            if let Some(v) = value {
                payload[key] = Value::from(v);
            }
        }
        self.lock().dispatch("learningSessionUpsert", payload)?;
        Ok(id)
    }

    /// Lernsitzung löschen (bleibt im Log als gelöscht markiert).
    pub fn delete_learning_session(&self, id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        if !inner.model.state().learning_sessions.contains_key(&id) {
            return Err(not_found("learning_session", &id));
        }
        inner.dispatch("learningSessionDelete", json!({ "id": id }))?;
        Ok(())
    }

    /// Gesamte Lernzeit in Sekunden aller Sitzungen (ohne gelöschte).
    pub fn learning_seconds_total(&self) -> u64 {
        self.learning_sessions().iter().map(|s| s.duration_seconds).sum()
    }

    /// Tagesartikel der Startseite, neueste zuerst (`limit` 0 = alle; die PWA zeigt 30).
    pub fn home_articles(&self, limit: u32) -> Vec<HomeArticleInfo> {
        let inner = self.lock();
        let mut list: Vec<HomeArticleInfo> = inner.model.state().home_articles.values().map(article_info).collect();
        list.sort_by(|a, b| js::cmp(&b.created, &a.created));
        if limit > 0 {
            list.truncate(limit as usize);
        }
        list
    }

    pub fn home_article(&self, id: String) -> Option<HomeArticleInfo> {
        self.lock().model.state().home_articles.get(&id).map(article_info)
    }

    /// Tagesartikel anlegen oder (mit bekannter `id`) ändern; liefert die ID. Anlagezeit und
    /// „gelesen“ eines bestehenden Artikels bleiben erhalten.
    pub fn save_home_article(&self, input: HomeArticleInput) -> Result<String, CoreError> {
        if input.body.trim().is_empty() {
            return Err(invalid("Der Artikel hat keinen Text"));
        }
        let mut inner = self.lock();
        let now = inner.clock.now();
        let id = input.id.filter(|i| !i.is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let old = inner.model.state().home_articles.get(&id).map(article_info);
        let article = HomeArticleInfo {
            created: old.as_ref().map_or_else(|| now.clone(), |o| o.created.clone()),
            read_at: old.and_then(|o| o.read_at),
            id: id.clone(),
            updated: now,
            day: input.day,
            title: input.title,
            body: input.body,
            topics: input.topics,
            focus: input.focus,
            sources: input.sources,
        };
        inner.dispatch("homeArticleUpsert", article_payload(&article))?;
        Ok(id)
    }

    /// Artikel als gelesen markieren (gilt auf allen Geräten, wie die PWA: ganzer Artikel mit
    /// `readAt` und `updated`).
    pub fn mark_home_article_read(&self, id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let Some(mut article) = inner.model.state().home_articles.get(&id).map(article_info) else {
            return Err(not_found("article", &id));
        };
        if article.read_at.is_some() {
            return Ok(());
        }
        let now = inner.clock.now();
        article.read_at = Some(now.clone());
        article.updated = now;
        inner.dispatch("homeArticleUpsert", article_payload(&article))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

