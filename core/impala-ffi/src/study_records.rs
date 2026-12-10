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
// Lernzeit

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TimeSegment {
    pub started_at: String,
    pub ended_at: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LearningSessionInfo {
    pub id: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: u64,
    /// Aktive Abschnitte (Pausen sind Lücken).
    pub segments: Vec<TimeSegment>,
    /// `notes`, `notebook`, `cards`, `ai` oder `other`.
    pub category: String,
    pub subject: Option<String>,
    pub subject_source: Option<String>,
    /// Seite, Stapel oder Chat, in dem gelernt wurde.
    pub source_id: Option<String>,
    pub updated: String,
}

/// Eingabe für `save_learning_session`; ohne `id` entsteht eine neue Sitzung.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LearningSessionInput {
    pub id: Option<String>,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: u64,
    pub segments: Vec<TimeSegment>,
    pub category: String,
    pub subject: Option<String>,
    pub subject_source: Option<String>,
    pub source_id: Option<String>,
}

fn opt_text(v: Option<Value>) -> Option<String> {
    v.as_ref().and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn session_info(s: &LearningSession) -> LearningSessionInfo {
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    let segments = match s.get("segments") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|seg| {
                let part = |k: &str| seg.get(k).and_then(Value::as_str).map(str::to_owned);
                Some(TimeSegment { started_at: part("startedAt")?, ended_at: part("endedAt")? })
            })
            .collect(),
        _ => Vec::new(),
    };
    LearningSessionInfo {
        id: text(&s.id),
        started_at: text(&s.started_at),
        ended_at: text(&s.ended_at),
        duration_seconds: s.duration_seconds.unwrap_or(0.0).max(0.0) as u64,
        segments,
        category: opt_text(s.get("category")).unwrap_or_else(|| "other".to_owned()),
        subject: opt_text(s.get("subject")),
        subject_source: opt_text(s.get("subjectSource")),
        source_id: opt_text(s.get("sourceId")),
        updated: text(&s.updated),
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HomeNudgeInfo {
    None,
    StreakAtRisk { streak_days: u32 },
    GoalInReach { minutes_left: f64 },
    GoalReached,
    TodayProgress { minutes: u32 },
}

impl From<impala_model::learning_time::HomeNudge> for HomeNudgeInfo {
    fn from(n: impala_model::learning_time::HomeNudge) -> Self {
        match n {
            impala_model::learning_time::HomeNudge::None => Self::None,
            impala_model::learning_time::HomeNudge::StreakAtRisk { streak_days } => Self::StreakAtRisk { streak_days },
            impala_model::learning_time::HomeNudge::GoalInReach { minutes_left } => Self::GoalInReach { minutes_left },
            impala_model::learning_time::HomeNudge::GoalReached => Self::GoalReached,
            impala_model::learning_time::HomeNudge::TodayProgress { minutes } => Self::TodayProgress { minutes },
        }
    }
}

fn session_info_to_data(s: &LearningSessionInfo) -> impala_model::learning_time::LearningSessionData {
    impala_model::learning_time::LearningSessionData {
        id: s.id.clone(),
        started_at: s.started_at.clone(),
        ended_at: if s.ended_at.is_empty() { None } else { Some(s.ended_at.clone()) },
        duration_seconds: s.duration_seconds,
        segments: s
            .segments
            .iter()
            .map(|seg| impala_model::learning_time::TimeSegment {
                started_at: seg.started_at.clone(),
                ended_at: seg.ended_at.clone(),
            })
            .collect(),
        category: s.category.clone(),
        subject: s.subject.clone(),
        subject_source: s.subject_source.clone(),
        source_id: s.source_id.clone(),
    }
}

#[uniffi::export]
pub fn learning_time_merged_seconds(sessions: Vec<LearningSessionInfo>) -> u64 {
    let data: Vec<impala_model::learning_time::LearningSessionData> =
        sessions.iter().map(session_info_to_data).collect();
    impala_model::learning_time::merged_seconds(&data)
}

/// Sekunden je lokalem Kalendertag (nach Beginn der Sitzung, mit der Ortszeit dieses Tages).
#[uniffi::export]
pub fn learning_time_totals_by_day(
    sessions: Vec<LearningSessionInfo>,
    zone: Arc<dyn DeviceZone>,
) -> std::collections::HashMap<String, u64> {
    let data: Vec<impala_model::learning_time::LearningSessionData> =
        sessions.iter().map(session_info_to_data).collect();
    impala_model::learning_time::totals_by_day(&data, None, &local_zone(zone))
}

#[uniffi::export]
pub fn learning_time_week_data(
    totals: std::collections::HashMap<String, u64>,
    now_ms: i64,
    week_offset: i32,
    zone: Arc<dyn DeviceZone>,
) -> Vec<u64> {
    impala_model::learning_time::week_data(&totals, now_ms, week_offset, &local_zone(zone)).to_vec()
}

#[uniffi::export]
pub fn learning_time_streak_days(
    totals: std::collections::HashMap<String, u64>,
    now_ms: i64,
    zone: Arc<dyn DeviceZone>,
) -> u32 {
    impala_model::learning_time::streak_days(&totals, now_ms, &local_zone(zone))
}

#[uniffi::export]
pub fn learning_time_weekday_index(now_ms: i64, zone: Arc<dyn DeviceZone>) -> u32 {
    impala_model::learning_time::weekday_index(now_ms, &local_zone(zone))
}

#[uniffi::export]
pub fn learning_time_normalize_goal(stored: u32) -> u32 {
    impala_model::learning_time::normalize_week_goal(stored)
}

#[uniffi::export]
pub fn learning_time_cycle_goal(current: u32) -> u32 {
    impala_model::learning_time::cycle_week_goal(current)
}

#[uniffi::export]
pub fn learning_time_home_nudge(
    streak: u32,
    today_seconds: u64,
    week_seconds: u64,
    goal_min: u32,
    current_hour: u32,
) -> HomeNudgeInfo {
    impala_model::learning_time::home_nudge(streak, today_seconds, week_seconds, goal_min, current_hour).into()
}

#[uniffi::export]
pub fn learning_time_home_nudge_text(
    streak: u32,
    today_seconds: u64,
    week_seconds: u64,
    goal_min: u32,
    current_hour: u32,
) -> String {
    impala_model::learning_time::home_nudge(streak, today_seconds, week_seconds, goal_min, current_hour).message()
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

/// Farb-Stufe einer Note (1..=5).
#[uniffi::export]
pub fn grade_tier(grade: f64) -> u8 {
    impala_model::kleinteile::grade_tier(grade)
}

/// Eigenes Thema für den Tagesartikel wählen.
#[uniffi::export]
pub fn pick_article_topic(topics_raw: String, history_first_topics: Vec<String>) -> Option<String> {
    impala_model::kleinteile::pick_article_topic(&topics_raw, &history_first_topics)
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ArticleNoteItem {
    pub id: String,
    pub title: String,
    pub text: String,
    pub archived: bool,
}

#[uniffi::export]
impl ImpalaCore {
    /// Markdown-Export aller Schulnoten (`today_label` z. B. `"07.11.2026"`).
    pub fn export_grades_markdown(&self, today_label: String) -> String {
        let inner = self.lock();
        impala_model::kleinteile::export_grades_markdown(inner.model.state(), &today_label)
    }

    /// Notizen-Pool für ein Tagesartikel-Thema (`None` = alle Seiten).
    pub fn article_pool_ids(&self, topic: Option<String>) -> Vec<String> {
        let mut guard = self.lock();
        let inner = &mut *guard;
        let state = inner.model.state();
        let Some(topic) = topic.filter(|t| !t.trim().is_empty()) else {
            let mut active = state.active_pages();
            active.sort_by(|a, b| b.updated().cmp(a.updated()));
            active.truncate(200);
            let mut ids: Vec<String> = active.into_iter().map(|p| p.id().to_owned()).collect();
            ids.extend(state.archived_pages().into_iter().map(|p| p.id().to_owned()));
            return ids;
        };
        if let Some(root) = state.find_page(&topic, true)
            && root.title().to_lowercase() == topic.to_lowercase()
        {
            return state.page_subtree(root.id());
        }
        inner.search.search(&inner.model, &topic, true).into_iter().take(8).map(|h| h.id).collect()
    }

    /// Notizen für den Tagesartikel auswählen und auf das Zeichen-Budget kürzen.
    pub fn choose_article_notes(&self, candidate_ids: Vec<String>) -> Vec<ArticleNoteItem> {
        let inner = self.lock();
        let state = inner.model.state();
        let (_, used_ids, recent_focuses) = impala_model::kleinteile::article_history_meta(state);
        let mut seen = std::collections::HashSet::new();
        let mut pool = Vec::new();
        for id in &candidate_ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some(pg) = state.pages.get(id) else { continue };
            if pg.is_trashed() || pg.is_heft() {
                continue;
            }
            pool.push(impala_model::kleinteile::ArticlePoolItem {
                id: pg.id().to_owned(),
                content_len: pg.content().trim().chars().count(),
                updated: pg.updated().to_owned(),
                archived: state.is_page_archived(pg.id()),
                subject: "Allgemein".into(),
            });
        }
        let choice = impala_model::kleinteile::choose_article_notes(&pool, &used_ids, &recent_focuses, &[]);
        let mut budget = 9000usize;
        let mut out = Vec::new();
        for id in choice.note_ids {
            let Some(pg) = state.pages.get(&id) else { continue };
            let archived = state.is_page_archived(&id);
            let limit = (if archived { 500 } else { 1800 }).min(budget);
            let text: String = pg.content().trim().chars().take(limit).collect();
            let count = text.chars().count();
            budget = budget.saturating_sub(count);
            if text.is_empty() {
                continue;
            }
            let title = pg.title();
            out.push(ArticleNoteItem {
                id,
                title: if title.is_empty() { "Ohne Titel".into() } else { title.to_owned() },
                text,
                archived,
            });
        }
        out
    }
}
