//! TeX-Formel als lesbare Textzeile („\frac{U}{R} \cdot I^2“ → „U/R · I²“) für Stellen, an denen
//! keine gesetzte Formel Platz hat (Kartenlisten).

/// Befehle ohne eigene Darstellung: nur ihr Inhalt zählt.
const PLAIN: [&str; 24] = [
    "text",
    "textbf",
    "textit",
    "textrm",
    "mathrm",
    "mathbf",
    "mathit",
    "mathbb",
    "mathcal",
    "mathsf",
    "boldsymbol",
    "operatorname",
    "vec",
    "hat",
    "bar",
    "overline",
    "underline",
    "tilde",
    "dot",
    "ddot",
    "left",
    "right",
    "displaystyle",
    "limits",
];

const SYMBOLS: [(&str, &str); 82] = [
    ("cdot", "·"),
    ("times", "×"),
    ("pm", "±"),
    ("mp", "∓"),
    ("div", "÷"),
    ("ast", "∗"),
    ("circ", "°"),
    ("le", "≤"),
    ("leq", "≤"),
    ("ge", "≥"),
    ("geq", "≥"),
    ("ne", "≠"),
    ("neq", "≠"),
    ("approx", "≈"),
    ("equiv", "≡"),
    ("sim", "∼"),
    ("propto", "∝"),
    ("ll", "≪"),
    ("gg", "≫"),
    ("infty", "∞"),
    ("sum", "∑"),
    ("prod", "∏"),
    ("int", "∫"),
    ("oint", "∮"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("to", "→"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"),
    ("iff", "⇔"),
    ("implies", "⇒"),
    ("mapsto", "↦"),
    ("in", "∈"),
    ("notin", "∉"),
    ("subset", "⊂"),
    ("subseteq", "⊆"),
    ("cup", "∪"),
    ("cap", "∩"),
    ("emptyset", "∅"),
    ("forall", "∀"),
    ("exists", "∃"),
    ("neg", "¬"),
    ("land", "∧"),
    ("lor", "∨"),
    ("ldots", "…"),
    ("dots", "…"),
    ("cdots", "…"),
    ("parallel", "∥"),
    ("perp", "⊥"),
    ("angle", "∠"),
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("rho", "ρ"),
    ("sigma", "σ"),
    ("tau", "τ"),
    ("varphi", "φ"),
    ("phi", "φ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Sigma", "Σ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
];

const SUPER: (&str, &str) = ("0123456789+-=()ni", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱ");
const SUB: (&str, &str) = ("0123456789+-=()aehijklmnoprstuvx", "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ");

/// Formel (ohne Delimiter) als Text; Unbekanntes bleibt mit seinem Namen stehen.
pub(crate) fn tex_text(tex: &str) -> String {
    let mut out = String::with_capacity(tex.len());
    let mut s = tex;
    while let Some(c) = s.chars().next() {
        s = &s[c.len_utf8()..];
        match c {
            '\\' => command(&mut s, &mut out),
            '^' => out.push_str(&script(&argument(&mut s), true)),
            '_' => out.push_str(&script(&argument(&mut s), false)),
            '{' | '}' => {}
            '&' | '~' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// Hoch- oder tiefgestellt; ohne passende Unicode-Zeichen als `^(…)` / `_…`.
pub(crate) fn script(text: &str, up: bool) -> String {
    let text = text.trim();
    let (from, to) = if up { SUPER } else { SUB };
    let mapped: Option<String> =
        text.chars().map(|c| from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))).collect();
    match mapped {
        Some(m) => m,
        None if up && text == "°" => text.to_owned(),
        None => format!("{}{}", if up { '^' } else { '_' }, if up { grouped(text) } else { text.to_owned() }),
    }
}

fn command(s: &mut &str, out: &mut String) {
    let len = s.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(s.len());
    if len == 0 {
        // `\,` `\;` `\\` … sind Abstände, `\{` `\%` … das Zeichen selbst.
        if let Some(c) = s.chars().next() {
            *s = &s[c.len_utf8()..];
            match c {
                '!' => {}
                ',' | ';' | ':' | ' ' | '\\' => out.push(' '),
                _ => out.push(c),
            }
        }
        return;
    }
    let name = &s[..len];
    *s = &s[len..];
    match name {
        "frac" | "dfrac" | "tfrac" => {
            let (a, b) = (argument(s), argument(s));
            out.push_str(&format!("{}/{}", grouped(&a), grouped(&b)));
        }
        "sqrt" => {
            let root = s.strip_prefix('[').and_then(|r| r.split_once(']'));
            if let Some((n, rest)) = root {
                out.push_str(&script(n, true));
                *s = rest;
            }
            out.push('√');
            out.push_str(&grouped(&argument(s)));
        }
        "begin" | "end" => {
            argument(s);
            out.push(' ');
        }
        "quad" | "qquad" => out.push(' '),
        _ if PLAIN.contains(&name) => {}
        _ => match SYMBOLS.iter().find(|(n, _)| *n == name) {
            Some((_, sym)) => out.push_str(sym),
            None => out.push_str(name),
        },
    }
}

/// Nächstes Argument: `{…}` (verschachtelt), ein Befehl samt Argument oder ein Zeichen – schon als Text.
fn argument(s: &mut &str) -> String {
    *s = s.trim_start();
    let Some(c) = s.chars().next() else { return String::new() };
    if c == '\\' {
        *s = &s[1..];
        let start = *s;
        let len = start.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(start.len());
        let plain = PLAIN.contains(&&start[..len]);
        let mut out = String::new();
        command(s, &mut out);
        if plain {
            out.push_str(&argument(s));
        }
        return out;
    }
    if c != '{' {
        *s = &s[c.len_utf8()..];
        return c.to_string();
    }
    let (mut depth, mut end, mut escaped) = (0usize, s.len(), false);
    for (i, c) in s.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    let inner = tex_text(&s[1..end]);
    *s = s.get(end + 1..).unwrap_or("");
    inner
}

/// Klammern nur, wenn der Ausdruck aus mehreren Teilen besteht.
fn grouped(text: &str) -> String {
    let t = text.trim();
    if t.contains(|c: char| c.is_whitespace() || "+-−·×/=±".contains(c)) { format!("({t})") } else { t.to_owned() }
}
