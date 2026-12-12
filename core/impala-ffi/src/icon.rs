//! UniFFI-Exporte für zentrale Seiten-Icons, Farben und Titel-Bereinigung (`impala_model::icon`).

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ResolvedPageIcon {
    pub name: String,
    pub color: String,
}

#[uniffi::export]
#[allow(clippy::too_many_arguments)]
pub fn resolve_page_icon(
    raw_icon: String,
    title: String,
    kind: String,
    is_db: bool,
    has_pdf: bool,
    is_daily: bool,
    has_kids: bool,
) -> ResolvedPageIcon {
    let r = impala_model::icon::resolve_page_icon(&raw_icon, &title, &kind, is_db, has_pdf, is_daily, has_kids);
    ResolvedPageIcon { name: r.name, color: r.color }
}

#[uniffi::export]
pub fn display_page_title(title: String) -> String {
    impala_model::icon::display_page_title(&title)
}

#[uniffi::export]
pub fn format_page_icon(name: String, color: String) -> String {
    impala_model::icon::format_page_icon(&name, &color)
}

#[uniffi::export]
pub fn picker_icons() -> Vec<String> {
    impala_model::icon::PICKER_ICONS.iter().map(|s| (*s).to_string()).collect()
}

#[uniffi::export]
pub fn icon_colors() -> Vec<String> {
    impala_model::icon::ICON_COLORS.iter().map(|s| (*s).to_string()).collect()
}
