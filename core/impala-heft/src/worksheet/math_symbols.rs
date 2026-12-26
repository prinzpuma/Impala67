pub(super) fn is_style_wrapper(name: &str) -> bool {
    matches!(
        name,
        "text"
            | "textrm"
            | "textit"
            | "textbf"
            | "texttt"
            | "textsf"
            | "emph"
            | "mathrm"
            | "mathbf"
            | "mathit"
            | "mathsf"
            | "mathtt"
            | "mathcal"
            | "mathfrak"
            | "mathscr"
            | "boldsymbol"
            | "bm"
            | "operatorname"
            | "underline"
            | "boxed"
            | "phantom"
    )
}

pub(super) fn map_mathbb_char(ch: char) -> char {
    match ch {
        'R' => 'ℝ',
        'N' => 'ℕ',
        'Z' => 'ℤ',
        'Q' => 'ℚ',
        'C' => 'ℂ',
        'K' => '𝕂',
        'E' => '𝔼',
        'P' => 'ℙ',
        'H' => 'ℍ',
        'F' => '𝔽',
        '1' => '𝟙',
        other => other,
    }
}

/// Zeichen für einen LaTeX-Befehl (ohne Backslash). Unbekannte Befehle bleiben sichtbar stehen.
pub(super) fn latex_symbol(name: &str) -> Option<&str> {
    Some(match name {
        // Pfeile
        "Rightarrow" | "implies" => "⇒",
        "rightarrow" | "to" => "→",
        "leftarrow" | "gets" => "←",
        "leftrightarrow" => "↔",
        "Leftarrow" => "⇐",
        "iff" | "Leftrightarrow" => "⇔",
        "mapsto" => "↦",
        "longrightarrow" => "⟶",
        "longleftarrow" => "⟵",
        "longleftrightarrow" => "⟷",
        "Longrightarrow" => "⟹",
        "Longleftarrow" => "⟸",
        "Longleftrightarrow" => "⟺",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "updownarrow" => "↕",
        "Uparrow" => "⇑",
        "Downarrow" => "⇓",
        "nearrow" => "↗",
        "searrow" => "↘",
        "rightharpoonup" => "⇀",
        // Relationen & Logik
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "asymp" => "≍",
        "doteq" => "≐",
        "coloneqq" => "≔",
        "eqqcolon" => "≕",
        "propto" => "∝",
        "cdot" => "·",
        "times" => "×",
        "div" => "÷",
        "leq" | "le" => "≤",
        "geq" | "ge" => "≥",
        "neq" | "ne" => "≠",
        "ll" => "≪",
        "gg" => "≫",
        "pm" => "±",
        "mp" => "∓",
        "infty" => "∞",
        "partial" => "∂",
        "nabla" => "∇",
        "forall" => "∀",
        "exists" => "∃",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "lnot" | "neg" => "¬",
        "vdash" => "⊢",
        "models" => "⊨",
        "bot" | "perp" => "⊥",
        "top" => "⊤",
        "parallel" => "∥",
        "angle" => "∠",
        "triangle" => "△",
        // Mengen
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "subsetneq" => "⊊",
        "supset" => "⊃",
        "supseteq" => "⊇",
        "cup" => "∪",
        "cap" => "∩",
        "emptyset" | "varnothing" => "∅",
        "setminus" => "∖",
        "mid" => "∣",
        "nmid" => "∤",
        // Operatoren, Integrale & Begrenzer
        "int" => "∫",
        "iint" => "∬",
        "iiint" => "∭",
        "oint" => "∮",
        "sum" => "∑",
        "prod" => "∏",
        "coprod" => "∐",
        "oplus" | "bigoplus" => "⊕",
        "otimes" | "bigotimes" => "⊗",
        "odot" => "⊙",
        "ast" => "∗",
        "star" => "⋆",
        "bullet" => "•",
        "diamond" => "◇",
        "dagger" => "†",
        "ddagger" => "‡",
        "prime" => "′",
        "sqrt" => "√",
        "circ" => "∘",
        "degree" => "°",
        "ldots" | "dots" => "…",
        "cdots" => "⋯",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lvert" | "rvert" | "vert" => "|",
        "lVert" | "rVert" | "Vert" => "‖",
        "colon" => ":",
        // Standardfunktionen & Operatoren
        "limsup" => "lim sup",
        "liminf" => "lim inf",
        "argmax" => "arg max",
        "argmin" => "arg min",
        "mod" | "bmod" | "pmod" => "mod",
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "arcsin" | "arccos" | "arctan" | "arccot" | "sinh" | "cosh"
        | "tanh" | "coth" | "arsinh" | "arcosh" | "artanh" | "ln" | "log" | "lg" | "exp" | "lim" | "sup" | "inf"
        | "max" | "min" | "arg" | "det" | "dim" | "ker" | "hom" | "deg" | "gcd" | "lcm" | "Pr" | "Re" | "Im"
        | "sgn" | "tr" | "rang" | "grad" | "rot" | "curl" | "span" | "diag" | "const" => name,
        // Sonderzeichen & Griechisch
        "hbar" => "ħ",
        "ell" => "ℓ",
        "aleph" => "ℵ",
        "imath" => "ı",
        "jmath" => "ȷ",
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "Gamma" => "Γ",
        "delta" => "δ",
        "Delta" => "Δ",
        "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" | "vartheta" => "θ",
        "Theta" => "Θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "Lambda" => "Λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "Xi" => "Ξ",
        "pi" => "π",
        "varpi" => "ϖ",
        "Pi" => "Π",
        "rho" | "varrho" => "ρ",
        "sigma" => "σ",
        "varsigma" => "ς",
        "Sigma" => "Σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "Upsilon" => "Υ",
        "phi" | "varphi" => "φ",
        "Phi" => "Φ",
        "chi" => "χ",
        "psi" => "ψ",
        "Psi" => "Ψ",
        "omega" => "ω",
        "Omega" => "Ω",
        // Abstände & unsichtbare Größen-/Stilbefehle
        "quad" | "qquad" => "  ",
        "enspace" | "thinspace" | "medspace" | "thickspace" => " ",
        "left" | "right" | "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle" | "limits"
        | "nolimits" | "negthinspace" | "nonumber" | "notag" | "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr"
        | "Bigl" | "Bigr" | "biggl" | "biggr" | "Biggl" | "Biggr" => "",
        _ => return None,
    })
}

/// Kombinierendes Diakritikum für LaTeX-Akzentbefehle (`\dot{x}` → `ẋ`, `\tilde{C}` → `C̃`).
pub(super) fn accent_mark(name: &str) -> Option<char> {
    Some(match name {
        "dot" => '\u{0307}',
        "ddot" => '\u{0308}',
        "dddot" => '\u{20DB}',
        "tilde" | "widetilde" => '\u{0303}',
        "hat" | "widehat" => '\u{0302}',
        "bar" | "overline" => '\u{0304}',
        "vec" => '\u{20D7}',
        "acute" => '\u{0301}',
        "grave" => '\u{0300}',
        "breve" => '\u{0306}',
        "check" => '\u{030C}',
        _ => return None,
    })
}
