//! Schulnoten (`web/schulnoten.js`), Lernzeit-Sitzungen (`web/lernzeit.js`) und Tagesartikel der
//! Startseite (`web/home-article.js`) als typisierte Datensätze. Geschrieben wird mit denselben
//! Events und Payloads wie die PWA (`gradeAdd`/`gradeDelete`, `learningSessionUpsert`/`Delete`,
//! `homeArticleUpsert`).

use impala_model::command::{self, Article, ArticleCommand, RecordCommand, SessionInput};
use impala_model::types::{HomeArticle, LearningSession};
use impala_model::{js, kleinteile};
use serde_json::Value;

use std::sync::Arc;

use crate::zone::{DeviceZone, local_zone};
use crate::{CoreError, ImpalaCore};

mod extras;
mod learning_clock;
mod learning_time;
pub use learning_time::*;

// ---------------------------------------------------------------------------
// Schulnoten

/// Notenwert zum Anzeigen (deutsches Komma) und seine Farb-Stufe 1…5.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GradeText {
    pub text: String,
    pub tier: u8,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GradeInfo {
    pub id: String,
    pub grade: GradeText,
    /// „1×“, „1,5×“.
    pub weight: String,
    /// Datum `JJJJ-MM-TT`.
    pub date: String,
    pub comment: String,
}

/// Noten eines Fachs mit gewichtetem Durchschnitt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SubjectGrades {
    pub subject: String,
    pub average: Option<GradeText>,
    /// Neueste zuerst.
    pub grades: Vec<GradeInfo>,
}

/// Notenübersicht, fertig beschriftet (Regeln: `impala_model::kleinteile`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GradeOverview {
    /// „Noch keine Noten“, „1 Note“, „5 Noten“.
    pub count: String,
    /// Kurzfassung: „5 Noten · Ø 1,75“.
    pub summary: String,
    pub average: Option<GradeText>,
    /// Fächer alphabetisch.
    pub subjects: Vec<SubjectGrades>,
}

fn grade_text(g: kleinteile::GradeText) -> GradeText {
    GradeText { text: g.text, tier: g.tier }
}

fn subject_grades(s: kleinteile::SubjectView) -> SubjectGrades {
    let grade_info = |g: kleinteile::GradeView| {
        let kleinteile::GradeView { id, grade, weight, date, comment } = g;
        GradeInfo { id, grade: grade_text(grade), weight, date, comment }
    };
    SubjectGrades {
        subject: s.subject,
        average: s.average.map(grade_text),
        grades: s.grades.into_iter().map(grade_info).collect(),
    }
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
    let Article { id, day, created, updated, read_at, title, body, topics, focus, sources } = Article::from_record(a);
    let sources =
        sources.into_iter().map(|s| ArticleSource { id: s.id, title: s.title, archived: s.archived }).collect();
    HomeArticleInfo { id, day, created, updated, read_at, title, body, topics, focus, sources }
}

#[uniffi::export]
impl ImpalaCore {
    /// Noten je Fach mit Schnitt, Farbe und Beschriftung.
    pub fn grade_overview(&self) -> GradeOverview {
        let o = kleinteile::grade_overview(self.read().model.state());
        GradeOverview {
            count: o.count,
            summary: o.summary,
            average: o.average.map(grade_text),
            subjects: o.subjects.into_iter().map(subject_grades).collect(),
        }
    }

    /// Note eintragen; liefert ihre ID. `grade` und `weight` wie getippt (Komma oder Punkt, leeres Gewicht = 1);
    /// passt etwas nicht, steht der Hinweis für den Nutzer im Fehler. `date` als `JJJJ-MM-TT` im Ortskalender
    /// der App (wie die PWA; der Kern kennt nur den UTC-Tag).
    pub fn add_grade(
        &self,
        subject: String,
        grade: String,
        weight: String,
        date: String,
        comment: String,
    ) -> Result<String, CoreError> {
        let (grade, weight) = kleinteile::parse_grade_input(&subject, &grade, &weight)
            .map_err(|reason| CoreError::Invalid { reason: reason.into() })?;
        let id = uuid::Uuid::new_v4().to_string();
        let (weight, comment) = (Some(weight), Some(comment));
        self.run_command(RecordCommand::GradeAdd { id: id.clone(), subject, grade, weight, date, comment })?;
        Ok(id)
    }

    /// Note löschen (bleibt im Log als gelöscht markiert).
    pub fn delete_grade(&self, id: String) -> Result<(), CoreError> {
        self.run_command(RecordCommand::GradeDelete { id })
    }

    /// Lernsitzungen (ohne gelöschte), neueste zuerst.
    pub fn learning_sessions(&self) -> Vec<LearningSessionInfo> {
        let inner = self.read();
        let mut list: Vec<LearningSessionInfo> =
            inner.model.state().learning_sessions.values().filter(|s| !s.truthy("deleted")).map(session_info).collect();
        list.sort_by(|a, b| js::cmp(&b.started_at, &a.started_at));
        list
    }

    pub fn learning_session(&self, id: String) -> Option<LearningSessionInfo> {
        let inner = self.read();
        inner.model.state().learning_sessions.get(&id).filter(|s| !s.truthy("deleted")).map(session_info)
    }

    /// Lernsitzung anlegen oder (mit bekannter `id`) ersetzen; liefert die ID. Abschnitte ohne Anfang
    /// oder Ende fallen weg. Eine gelöschte Sitzung bleibt gelöscht, wenn die Löschung neuer ist.
    pub fn save_learning_session(&self, input: LearningSessionInput) -> Result<String, CoreError> {
        let id = input.id.filter(|i| !i.is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let session = SessionInput {
            id: id.clone(),
            started_at: input.started_at,
            ended_at: input.ended_at,
            duration_seconds: input.duration_seconds,
            segments: input.segments.into_iter().map(|s| (s.started_at, s.ended_at)).collect(),
            category: input.category,
            subject: input.subject,
            subject_source: input.subject_source,
            source_id: input.source_id,
        };
        self.run_command(RecordCommand::SessionSave(Box::new(session)))?;
        Ok(id)
    }

    /// Lernsitzung löschen (bleibt im Log als gelöscht markiert).
    pub fn delete_learning_session(&self, id: String) -> Result<(), CoreError> {
        self.run_command(RecordCommand::SessionDelete { id })
    }

    /// Gesamte Lernzeit in Sekunden aller Sitzungen (ohne gelöschte).
    pub fn learning_seconds_total(&self) -> u64 {
        self.learning_sessions().iter().map(|s| s.duration_seconds).sum()
    }

    /// Tagesartikel der Startseite, neueste zuerst (`limit` 0 = alle; die PWA zeigt 30).
    pub fn home_articles(&self, limit: u32) -> Vec<HomeArticleInfo> {
        let inner = self.read();
        let mut list: Vec<HomeArticleInfo> = inner.model.state().home_articles.values().map(article_info).collect();
        list.sort_by(|a, b| js::cmp(&b.created, &a.created));
        if limit > 0 {
            list.truncate(limit as usize);
        }
        list
    }

    pub fn home_article(&self, id: String) -> Option<HomeArticleInfo> {
        self.read().model.state().home_articles.get(&id).map(article_info)
    }

    /// Tagesartikel anlegen oder (mit bekannter `id`) ändern; liefert die ID. Anlagezeit und
    /// „gelesen“ eines bestehenden Artikels bleiben erhalten.
    pub fn save_home_article(&self, input: HomeArticleInput) -> Result<String, CoreError> {
        let mut inner = self.lock();
        let id = input.id.filter(|i| !i.is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let sources = input
            .sources
            .into_iter()
            .map(|s| command::ArticleSource { id: s.id, title: s.title, archived: s.archived })
            .collect();
        let now = inner.clock.now();
        inner.run_command(ArticleCommand::Save {
            id: id.clone(),
            day: input.day,
            title: input.title,
            body: input.body,
            topics: input.topics,
            focus: input.focus,
            sources,
            now,
        })?;
        Ok(id)
    }

    /// Artikel als gelesen markieren (gilt auf allen Geräten, wie die PWA: ganzer Artikel mit
    /// `readAt` und `updated`).
    pub fn mark_home_article_read(&self, id: String) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let now = inner.clock.now();
        inner.run_command(ArticleCommand::MarkRead { id, now })
    }
}

#[cfg(test)]
mod tests;
