//! KI-Assistent für native Apps: Chat mit Werkzeugen (Agent-Schleife aus `impala-ai`) gegen den
//! [`ImpalaCore`]. Die App ruft [`AiAssistant::run`] aus einem Hintergrund-Thread (oder
//! [`AiAssistant::run_async`], dann meldet der Assistent Ende und Fehler über den [`AiListener`]);
//! Text, Denktext und neue Chat-Einträge kommen über Rückrufe, `cancel` bricht ab.
//!
//! Der Assistent liest Anbieter und Modell aus den Einstellungen des Kerns (`aiProviders`, `aiProviderId`,
//! `aiModel`, `thinkingEnabled`, `customInstructions`, `alwaysSendTools`; Schlüssel gehören in
//! `aiProviders[].key`) oder aus [`AiOptions`]. Chat und Werkzeuge laufen im Kern; die Plattform liefert nur,
//! was sie allein kann ([`AiPlatform`]: Rückfragen, Heftseite als Bild, `calculate`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use impala_ai::{
    AgentEvent, AgentItem, AgentRequest, AgentSession, AiError, AiSettings, AnkiCard, AnkiView, CancelToken,
    ChatConfig, ChatEntry, CloudflareAuth, DEFAULT_WORKER_URL, HttpProvider, PageContext, Provider, RagHit,
    RequestOptions, ToolDef, Workspace, default_providers, flat_tools, rag_query, run_agent,
};
use impala_crypto::SyncKey;
use impala_net::{HttpClient, NetError, Request, Response, UreqClient, block_on};
use impala_storage::{Storage, Write};
use serde_json::Value;

use crate::ai_tools::Env;
use crate::chats::{ChatMessage, message_of};
use crate::rag::SemanticSearch;
use crate::view::StateReads;
use crate::{CoreError, ImpalaCore, Inner, Shared, guard};

mod ablauf;
mod assistant;
mod models;
mod types;
pub(crate) use assistant::AiAssistant;
pub use types::*;

/// Ortszeit aus UTC-Millisekunden und Versatz (im Kern-Crate der Werkzeuge).
pub(crate) use impala_tools::local_time;

// ---------------------------------------------------------------------------
// Einstellungen

/// Text einer Einstellung (leer, wenn nicht gesetzt).
pub(crate) fn setting_text(inner: &impl StateReads, key: &str) -> String {
    match inner.state().settings.get(key) {
        Some(Value::String(s)) => s,
        _ => String::new(),
    }
}

/// `settings[key] !== false`
fn setting_flag(inner: &impl StateReads, key: &str) -> bool {
    inner.state().settings.get(key) != Some(Value::Bool(false))
}

/// Gespeicherte KI-Quellen, sonst die Voreinstellungen.
pub(crate) fn ai_providers(inner: &impl StateReads) -> Vec<Provider> {
    let list: Vec<Provider> = inner
        .state()
        .settings
        .ai_providers
        .iter()
        .flatten()
        .filter_map(|v| serde_json::from_value(v.clone()).ok())
        .collect();
    if list.is_empty() { default_providers() } else { list }
}

/// Anbieter und Verhalten; nicht gesetzte Felder kommen aus den Einstellungen des Kerns.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct AiOptions {
    /// Quellen als JSON-Array `[{ "id", "name", "base", "key" }]` (überschreibt `aiProviders`).
    pub providers_json: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub thinking_enabled: Option<bool>,
    pub custom_instructions: Option<String>,
    /// Alle Werkzeuge in jeder Anfrage mitsenden (Standard an).
    pub always_send_tools: Option<bool>,
    /// Sync-Schlüssel für „Impala AI“ (Cloudflare-Worker); ohne ihn ist diese Quelle nicht nutzbar.
    pub sync_key: Option<String>,
    pub worker_url: Option<String>,
}

struct Resolved {
    settings: AiSettings,
    request: RequestOptions,
    custom: String,
    always_tools: bool,
    embed_model: String,
}

const SAFETY_ID_KEY: &str = "aiSafetyId";

fn resolve(inner: &mut Inner, o: &AiOptions) -> Resolved {
    let providers = o
        .providers_json
        .as_deref()
        .and_then(|j| serde_json::from_str::<Vec<Provider>>(j).ok())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| ai_providers(inner));
    let settings = AiSettings {
        providers,
        active_provider_id: o.provider_id.clone().unwrap_or_else(|| setting_text(inner, "aiProviderId")),
        model: o.model.clone().unwrap_or_else(|| setting_text(inner, "aiModel")),
        thinking_enabled: o.thinking_enabled.unwrap_or_else(|| setting_flag(inner, "thinkingEnabled")),
    };
    let cloudflare = o.sync_key.as_deref().and_then(|k| SyncKey::parse(k).ok()).map(|k| CloudflareAuth {
        user_id: k.user_id().to_owned(),
        auth_token: k.auth_token().to_owned(),
        fallback_base: o
            .worker_url
            .clone()
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_WORKER_URL.to_owned()),
    });
    // Anonyme, dauerhafte Kennung dieser Installation (für Missbrauchs-Erkennung beim Anbieter).
    let safety_id = inner.storage.meta(SAFETY_ID_KEY).ok().flatten().unwrap_or_else(|| {
        let id = format!("install_{}", uuid::Uuid::new_v4());
        let _ = inner.storage.apply(vec![Write::SetMeta(SAFETY_ID_KEY.into(), Some(id.clone()))]);
        id
    });
    Resolved {
        settings,
        request: RequestOptions { cloudflare, safety_id: Some(safety_id) },
        custom: o
            .custom_instructions
            .clone()
            .unwrap_or_else(|| setting_text(inner, "customInstructions"))
            .trim()
            .to_owned(),
        always_tools: o.always_send_tools.unwrap_or_else(|| setting_flag(inner, "alwaysSendTools")),
        embed_model: setting_text(inner, "embedModel"),
    }
}

// ---------------------------------------------------------------------------
// HTTP als Objekt (Tests liefern einen falschen Server)

type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

pub(crate) trait DynHttp: Send + Sync {
    fn send<'a>(&'a self, req: &'a Request) -> Boxed<'a, Result<Response, NetError>>;
    fn send_streaming<'a>(
        &'a self,
        req: &'a Request,
        on_chunk: &'a mut dyn FnMut(&[u8]) -> bool,
    ) -> Boxed<'a, Result<Response, NetError>>;
}

impl<H: HttpClient + Send + Sync> DynHttp for H {
    fn send<'a>(&'a self, req: &'a Request) -> Boxed<'a, Result<Response, NetError>> {
        Box::pin(HttpClient::send(self, req))
    }

    fn send_streaming<'a>(
        &'a self,
        req: &'a Request,
        on_chunk: &'a mut dyn FnMut(&[u8]) -> bool,
    ) -> Boxed<'a, Result<Response, NetError>> {
        Box::pin(HttpClient::send_streaming(self, req, on_chunk))
    }
}

pub(crate) struct HttpHandle(pub(crate) Arc<dyn DynHttp>);

impl HttpClient for HttpHandle {
    async fn send(&self, req: &Request) -> Result<Response, NetError> {
        self.0.send(req).await
    }

    async fn send_streaming(
        &self,
        req: &Request,
        on_chunk: &mut dyn FnMut(&[u8]) -> bool,
    ) -> Result<Response, NetError> {
        self.0.send_streaming(req, on_chunk).await
    }
}

#[cfg(test)]
mod tests;
