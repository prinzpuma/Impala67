use super::*;
use serde_json::json;

use super::math::count_bold_markers;
use super::parse::parse_cloze;
use super::text::wrap_lines;
use super::types::FONT_MONO;

#[test]
fn parst_lueckentext_und_mathe() {
    let out = render_worksheet(&json!({
        "title": "DGL & Bänder",
        "subject": "Mathe",
        "include_solutions": true,
        "blocks": [
            { "type": "merksatz", "text": "Es gilt $\\frac{dy}{g(y)} = f(x)\\,dx$ mit $\\alpha \\le \\beta$." },
            { "type": "lueckentext", "text": "Das {{Valenzband}} liegt unter der {{Bandlücke}}." },
            { "type": "rechenbox", "prompt": "Löse $y' = 2x$", "solution": "$y = x^2 + C$" }
        ]
    }))
    .unwrap();

    assert_eq!(out.pages.len(), 2);
    assert!(!out.pages[0].is_solution);
    assert!(out.pages[1].is_solution);
    assert!(out.pages[0].svg.contains("<svg "));
    assert!(out.pages[0].svg.contains("dy/g(y)"));
    assert!(out.pages[0].svg.contains("α ≤ β"));
    assert!(out.pages[0].svg.contains("Wortbank:"));
    assert!(out.pages[1].ocr_text.contains("Valenzband"));
    assert!(out.pages[1].ocr_text.contains("x^2 + C"));
}

#[test]
fn luecke_mit_formel_endet_erst_nach_ihren_klammern() {
    let (parts, blanks) = parse_cloze("Es gilt {{x^{2}}} und {{$\\frac{a}{b^{2}}$}}.");
    assert_eq!(blanks, ["x^{2}", "$\\frac{a}{b^{2}}$"]);
    assert!(matches!(parts.last(), Some(ClozePart::Text(t)) if t == "."));
    assert_eq!(parse_cloze("{{offen { Klammer}} Text").1, ["offen { Klammer"]);
}

#[test]
fn bricht_viele_bloecke_auf_mehrere_seiten_um() {
    let blocks: Vec<Value> = (1..=6)
        .map(|i| json!({ "type": "rechenbox", "title": format!("Aufgabe {i}"), "prompt": "Rechne.", "height": "lg" }))
        .collect();
    let out = render_worksheet(&json!({ "title": "Lang", "blocks": blocks })).unwrap();
    assert!(out.pages.len() >= 2, "erwartet Seitenumbruch, bekam {} Seite(n)", out.pages.len());
    assert!(out.pages[0].svg.contains(&format!("Seite 1 / {}", out.pages.len())));
}

#[test]
fn lehnt_ungueltige_eingaben_ab() {
    assert!(render_worksheet(&json!({ "title": "", "blocks": [] })).is_err());
    assert!(render_worksheet(&json!({ "title": "X", "blocks": [{ "type": "unbekannt" }] })).is_err());
    assert!(
        render_worksheet(&json!({ "title": "X", "blocks": [{ "type": "lueckentext", "text": "Ohne Lücke" }] }))
            .is_err()
    );
}

fn page_svg(blocks: Value) -> String {
    render_worksheet(&json!({ "title": "T", "blocks": blocks })).unwrap().pages[0].svg.clone()
}

#[test]
fn fehlersuche_setzt_formeln_und_laesst_code_woertlich() {
    let out = render_worksheet(&json!({
        "title": "T",
        "include_solutions": true,
        "blocks": [{ "type": "fehlersuche", "lines": [
            { "code": "$v_g = \\frac{1}{\\hbar} \\frac{dE}{dk}$", "error": "$m^* = \\hbar k$" },
            "x = a_b + c"
        ] }]
    }))
    .unwrap();
    let svg = &out.pages[0].svg;
    assert!(svg.contains("1/ħ dE/dk"), "{svg}");
    assert!(!svg.contains('$') && !svg.contains("\\frac"));
    assert!(svg.contains(">x = a_b + c</text>"), "Code ohne $ bleibt wörtlich");
    assert!(out.pages[1].svg.contains("ħ k") && !out.pages[1].svg.contains("\\hbar"));
}

#[test]
fn mathe_text_dezimalkomma_wurzel_und_befehlsnamen() {
    assert_eq!(format_math_text("$E_g = 1{,}12\\,eV$"), "E_g = 1,12 eV");
    assert_eq!(format_math_text("\\sqrt{N_C N_V}"), "√(N_C N_V)");
    assert_eq!(format_math_text("\\sqrt{x} + \\sqrt{\\pi}"), "√x + √π");
    // Ganzer Befehlsname statt Präfix: `\le` darf `\left`, `\in` darf `\int` nicht zerschießen.
    assert_eq!(format_math_text("\\left( \\int x \\right)"), "( ∫ x )");
    assert_eq!(format_math_text("N_D \\gg n_i"), "N_D ≫ n_i");
}

#[test]
fn leerzeichen_nach_tiefstellung_bleiben_erhalten() {
    let svg = page_svg(json!([{ "type": "merksatz", "text": "$n_i$ für $E_g = 1$" }]));
    assert!(svg.contains(r#"xml:space="preserve""#));
    assert!(svg.contains("> für E</tspan>"), "{svg}");
    assert!(svg.contains("> = 1</tspan>"), "{svg}");
}

#[test]
fn indizes_im_exponenten_werden_verschachtelt() {
    let svg = page_svg(json!([{ "type": "merksatz", "text": "$e^{(E-E_F)/k_B T}$" }]));
    assert!(!svg.contains("E_F") && !svg.contains("k_B"), "{svg}");
    assert!(svg.contains(">F</tspan>") && svg.contains(">B</tspan>"));
}

#[test]
fn punktekasten_zeichnet_echte_schreiblinie() {
    let svg = page_svg(json!([{ "type": "rechenbox", "prompt": "Rechne.", "points": 24 }]));
    assert!(svg.contains(">/ 24 Pkt</text>"), "{svg}");
    assert!(!svg.contains("____") && !svg.contains(">_<"));
}

#[test]
fn matrix_ergaenzt_fehlende_kopfzelle_der_beschriftung() {
    let spec = parse_worksheet(&json!({ "title": "T", "blocks": [{ "type": "matrix", "headers": ["Si", "Ge"],
        "rows": [{ "label": "E_g", "cells": ["1,12", "0,66"] }] }] }))
    .unwrap();
    let Block::Matrix { headers, .. } = &spec.blocks[0] else { panic!() };
    assert_eq!(headers, &["", "Si", "Ge"]);
    let full = parse_worksheet(&json!({ "title": "T", "blocks": [{ "type": "matrix", "headers": ["", "Si", "Ge"],
        "rows": [{ "label": "E_g", "cells": ["1,12", "0,66"] }] }] }))
    .unwrap();
    let Block::Matrix { headers, .. } = &full.blocks[0] else { panic!() };
    assert_eq!(headers.len(), 3);
}

#[test]
fn two_col_text_in_normaler_schrift() {
    let svg = page_svg(json!([{ "type": "two_col", "left": [{ "name": "A", "body": "Fließtext" }] }]));
    assert!(!svg.contains(FONT_MONO), "{svg}");
}

#[test]
fn mathe_funktionen_akzente_und_mengen() {
    assert_eq!(format_math_text("$\\sin(x) + \\cos(x) + \\ln(y)$"), "sin(x) + cos(x) + ln(y)");
    assert_eq!(format_math_text("$\\dot{x} + \\ddot{x} = \\tilde{C}$"), "x\u{0307} + x\u{0308} = C\u{0303}");
    assert_eq!(
        format_math_text("$\\dot{\\theta}, \\hat{\\omega}, \\vec{F}, \\bar{z}$"),
        "θ\u{0307}, ω\u{0302}, F\u{20D7}, z\u{0304}"
    );
    assert_eq!(format_math_text("$x \\in \\mathbb{R}, \\{a, b\\}$"), "x ∈ ℝ, {a, b}");
    assert_eq!(format_math_text("$\\left. \\frac{dy}{dx} \\right|_{0}$"), " dy/dx |_{0}");
}

#[test]
fn markdown_fett_wird_als_tspan_gerendert_und_im_ocr_bereinigt() {
    let out = render_worksheet(&json!({
        "title": "T",
        "blocks": [
            { "type": "merksatz", "text": "Beachte **wichtiges Gesetz** und **E_g**!" },
            { "type": "fehlersuche", "lines": ["y = x**2"] }
        ]
    }))
    .unwrap();
    let svg = &out.pages[0].svg;
    assert!(svg.contains(r#"font-weight="700">wichtiges Gesetz</tspan>"#), "{svg}");
    assert!(!svg.contains("**wichtiges"), "{svg}");
    assert!(svg.contains(">y = x**2</text>"), "Code-** bleibt erhalten");
    assert!(out.pages[0].ocr_text.contains("Beachte wichtiges Gesetz und E_g!"));
    assert!(!out.pages[0].ocr_text.contains("**wichtiges"));
}

#[test]
fn markdown_fett_bleibt_ueber_zeilenumbruch_erhalten() {
    let lines = wrap_lines("Anfang **sehr langer fetter Text der sicher umbricht** Ende", 180.0, 16.0, false);
    assert!(lines.len() >= 2, "{lines:?}");
    for line in &lines {
        assert!(count_bold_markers(line).is_multiple_of(2), "unbalancierte ** in Zeile: {line:?}");
    }
}
