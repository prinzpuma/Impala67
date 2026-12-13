//! Tagesartikel der Startseite (`web/home-article.js`): anlegen, ändern, als gelesen markieren –
//! immer der ganze Artikel als `homeArticleUpsert`.

use serde_json::{Value, json};

use super::{Command, Out, Rule};
use crate::js;
use crate::types::{HomeArticle, State};

/// Notiz, aus der ein Tagesartikel entstand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArticleSource {
    pub id: String,
    pub title: String,
    pub archived: bool,
}

/// Ein Tagesartikel mit lesbaren Feldern (fehlende Texte leer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    pub id: String,
    /// Tag `JJJJ-MM-TT`.
    pub day: String,
    pub created: String,
    pub updated: String,
    pub read_at: Option<String>,
    pub title: String,
    pub body: String,
    pub topics: Vec<String>,
    pub focus: Option<String>,
    pub sources: Vec<ArticleSource>,
}

impl Article {
    pub fn from_record(a: &HomeArticle) -> Article {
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
        let focus = a.get("focus").as_ref().and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
        Article {
            id: text(&a.id),
            day: text(&a.day),
            created: text(&a.created),
            updated: text(&a.updated),
            read_at: a.read_at.clone().filter(|r| !r.is_empty()),
            title: text(&a.title),
            body: text(&a.body),
            topics,
            focus,
            sources,
        }
    }

    /// Payload des Events (`archived` nur, wenn gesetzt – wie in der PWA).
    fn payload(&self) -> Value {
        let sources: Vec<Value> = self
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
            "id": self.id, "day": self.day, "created": self.created, "updated": self.updated, "readAt": self.read_at,
            "topics": self.topics, "focus": self.focus, "title": self.title, "body": self.body, "sources": sources,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ArticleCommand {
    /// Anlegen oder (mit bekannter `id`) ändern; Anlagezeit und „gelesen“ bleiben erhalten.
    /// Ohne Text nicht erlaubt.
    Save {
        id: String,
        day: String,
        title: String,
        body: String,
        topics: Vec<String>,
        focus: Option<String>,
        sources: Vec<ArticleSource>,
        now: String,
    },
    /// Als gelesen markieren (gilt auf allen Geräten); schon gelesen: kein Event.
    MarkRead { id: String, now: String },
}

impl Command for ArticleCommand {
    fn event(&self, state: &State) -> Result<Option<Out>, Rule> {
        let article = match self {
            ArticleCommand::Save { id, day, title, body, topics, focus, sources, now } => {
                if body.trim().is_empty() {
                    return Err(Rule::Invalid("Der Artikel hat keinen Text".into()));
                }
                let old = state.home_articles.get(id).map(Article::from_record);
                Article {
                    created: old.as_ref().map_or_else(|| now.clone(), |o| o.created.clone()),
                    read_at: old.and_then(|o| o.read_at),
                    id: id.clone(),
                    updated: now.clone(),
                    day: day.clone(),
                    title: title.clone(),
                    body: body.clone(),
                    topics: topics.clone(),
                    focus: focus.clone(),
                    sources: sources.clone(),
                }
            }
            ArticleCommand::MarkRead { id, now } => {
                let mut article = state
                    .home_articles
                    .get(id)
                    .map(Article::from_record)
                    .ok_or_else(|| Rule::not_found("article", id))?;
                if article.read_at.is_some() {
                    return Ok(None);
                }
                article.read_at = Some(now.clone());
                article.updated = now.clone();
                article
            }
        };
        Ok(Some(("homeArticleUpsert", article.payload())))
    }
}
