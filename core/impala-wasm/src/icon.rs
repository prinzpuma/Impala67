//! WASM-Exporte für zentrale Seiten-Icons, Farben und Titel-Bereinigung (`impala_model::icon`).

use serde_json::json;
use wasm_bindgen::prelude::*;

use crate::js::to_js;

#[wasm_bindgen(js_name = resolvePageIcon)]
#[allow(clippy::too_many_arguments)]
pub fn resolve_page_icon(
    raw_icon: &str,
    title: &str,
    kind: &str,
    is_db: bool,
    has_pdf: bool,
    is_daily: bool,
    has_kids: bool,
) -> JsValue {
    let res = impala_model::icon::resolve_page_icon(raw_icon, title, kind, is_db, has_pdf, is_daily, has_kids);
    to_js(&json!({ "name": res.name, "color": res.color }))
}

#[wasm_bindgen(js_name = displayPageTitle)]
pub fn display_page_title(title: &str) -> String {
    impala_model::icon::display_page_title(title)
}

#[wasm_bindgen(js_name = formatPageIcon)]
pub fn format_page_icon(name: &str, color: &str) -> String {
    impala_model::icon::format_page_icon(name, color)
}

#[wasm_bindgen(js_name = pickerIcons)]
pub fn picker_icons() -> JsValue {
    to_js(&json!(impala_model::icon::PICKER_ICONS))
}

#[wasm_bindgen(js_name = iconColors)]
pub fn icon_colors() -> JsValue {
    to_js(&json!(impala_model::icon::ICON_COLORS))
}
