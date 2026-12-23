//! Darstellung des Chats für native Apps (`impala_ai::ablauf`): gebündelte Gedanken und Werkzeuge,
//! Werkzeugnamen, Stufen von „Anpassen“.

use impala_ai::ablauf::{REFINE_MODES, Step};

/// Art einer Nachricht für [`chat_flows`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChatStep {
    Thought,
    Tool,
    ToolFailed,
    Other,
}

/// Aufeinanderfolgende Gedanken und Werkzeuge als eine Zeile: Nachrichten `start` bis `start + len`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatFlow {
    pub start: u32,
    pub len: u32,
    /// „Nachgedacht · 3 Schritte“
    pub label: String,
}

/// Eine Stufe von „Anpassen“; `icon` ist der Name in `web/icons.svg`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RefineOption {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub prompt: String,
}

/// Bündelt einen Verlauf; `steps` hat einen Eintrag je Nachricht.
#[uniffi::export]
pub fn chat_flows(steps: Vec<ChatStep>) -> Vec<ChatFlow> {
    let steps: Vec<Step> = steps
        .into_iter()
        .map(|s| match s {
            ChatStep::Thought => Step::Thought,
            ChatStep::Tool => Step::Tool,
            ChatStep::ToolFailed => Step::ToolFailed,
            ChatStep::Other => Step::Other,
        })
        .collect();
    impala_ai::ablauf::flows(&steps)
        .into_iter()
        .map(|f| ChatFlow { start: f.start as u32, len: f.len as u32, label: f.label })
        .collect()
}

/// Klartext zu einem Werkzeugnamen („Seite gelesen“).
#[uniffi::export]
pub fn tool_label(name: String) -> String {
    impala_ai::ablauf::tool_label(&name).into()
}

/// Stufen von „Anpassen“ in Menü-Reihenfolge.
#[uniffi::export]
pub fn refine_options() -> Vec<RefineOption> {
    REFINE_MODES
        .iter()
        .map(|m| RefineOption { id: m.id.into(), label: m.label.into(), icon: m.icon.into(), prompt: m.prompt.into() })
        .collect()
}
