//! Taschenrechner der KI (`calculate`) für die nativen Apps. Rechnet dieselben Ausdrücke wie math.js in der
//! PWA (`web/tools.js`) und schreibt Ergebnisse gleich: Variablen, eigene Funktionen, komplexe Zahlen,
//! Listen und Matrizen, `integrate("f(x)", "x", a, b)`. Nicht dabei sind Einheiten (`5 cm to m`) und
//! Termumformung (`derivative`, `simplify`); beides endet mit einer klaren Meldung.
//!
//! Laufzeit und Speicher sind begrenzt ([`auswerten`]): Der Ausdruck kommt vom Modell.

mod auswerten;
mod funktionen;
mod matrix;
mod parse;
mod zahl;

use std::thread;

use serde_json::{Value, json};

const STACK: usize = 32 << 20;

/// Rechnet `expression` und liefert das Werkzeug-Ergebnis `{ ok, expression, result }` oder `{ error }`.
pub fn calculate(args: &Value) -> Value {
    let expr = args.get("expression").and_then(Value::as_str).unwrap_or_default().trim();
    if expr.is_empty() {
        return json!({ "error": "calculate: expression fehlt." });
    }
    // Eigener Thread mit großem Stapel: Der KI-Lauf hat nur 2 MB, tiefe Rekursionen brauchen mehr.
    let result = thread::scope(|s| {
        let run = thread::Builder::new().stack_size(STACK).spawn_scoped(s, || auswerten::rechne(expr));
        run.map_or_else(|e| Err(e.to_string()), |t| t.join().unwrap_or_else(|_| Err("Abbruch.".into())))
    });
    match result {
        Ok(r) if r.numerisch => json!({
            "ok": true, "expression": expr, "result": r.text,
            "note": "Integral numerisch berechnet (Simpson-Regel) — kein symbolisches Ergebnis.",
        }),
        Ok(r) => json!({ "ok": true, "expression": expr, "result": r.text }),
        Err(e) => json!({ "error": format!("Rechenfehler: {e}") }),
    }
}

#[cfg(test)]
mod tests;
