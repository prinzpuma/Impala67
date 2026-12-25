//! Sprachen der Codeblöcke: Kurznamen wie in der PWA und die Regeln je Sprache als Tabelle.

use crate::Token;
use crate::words::{self, Words};

#[derive(Clone, Copy)]
pub(crate) enum Syntax {
    /// Programmiersprachen, siehe [`crate::lexer`].
    Generic(&'static Lang),
    Markup,
    Markdown,
    Diff,
    /// Terminal-Mitschnitt: Hinter einem der `marks` steht eine Eingabe.
    Session {
        input: &'static Lang,
        marks: &'static [&'static str],
    },
    Css,
    Yaml,
    Ini,
}

/// Einschub in Zeichenketten, der wieder Code ist.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Subst {
    None,
    /// `${…}`
    Dollar,
    /// `#{…}` (Ruby)
    Hash,
    /// `\(…)` (Swift)
    Paren,
    /// `{…}`, nur mit Vorsatz `f`/`t`/`$` (Python, C#)
    Brace,
}

/// Zeichenkette von `open` bis `close`.
pub(crate) struct Quote {
    pub open: &'static str,
    pub close: &'static str,
    /// `\` schützt das nächste Zeichen (sonst gilt nur ein verdoppeltes Endzeichen).
    pub escape: bool,
    pub multiline: bool,
    pub subst: Subst,
    /// `$name` darin ist eine Variable.
    pub vars: bool,
}

const fn quote(open: &'static str) -> Quote {
    Quote { open, close: open, escape: true, multiline: false, subst: Subst::None, vars: false }
}
const fn raw(open: &'static str) -> Quote {
    Quote { escape: false, multiline: true, ..quote(open) }
}
const fn long(open: &'static str) -> Quote {
    Quote { multiline: true, ..quote(open) }
}
const fn with(subst: Subst, vars: bool, q: Quote) -> Quote {
    Quote { subst, vars, ..q }
}

/// Wie Namen einer Funktion erkannt werden, die kein Schlüsselwort ankündigt.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Decl {
    None,
    /// `Typ name(` und `Typ name =`: Typ und Name färben (Java).
    Typed,
    /// `typ name(` außerhalb von Klammern und Zuweisungen (C, C++, C#).
    Function,
}

/// `@name`
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum At {
    Plain,
    Color(Token),
    /// Ganze Zeile (Python-Dekorator).
    Line,
}

pub(crate) struct Lang {
    pub words: Words,
    /// Groß-/Kleinschreibung egal.
    pub ignore_case: bool,
    /// Zeichen, die außer Buchstaben, Ziffern und `_` zu einem Namen gehören.
    pub name_chars: &'static str,
    pub line_comments: &'static [&'static str],
    pub block_comments: &'static [(&'static str, &'static str)],
    pub quotes: &'static [Quote],
    /// Buchstaben, die direkt vor `"`/`'` zur Zeichenkette gehören (`r"…"`).
    pub prefixes: &'static str,
    /// Nach diesen Wörtern folgt ein neuer Name (`fn`, `class` …).
    pub defs: &'static str,
    /// Nach diesen Wörtern folgt eine neue Variable.
    pub binds: &'static str,
    pub decl: Decl,
    /// Farbe eines Namens vor `(`.
    pub calls: Option<Token>,
    /// Farbe großgeschriebener Namen (`Typ`).
    pub caps: Option<Token>,
    /// `GROSS_GESCHRIEBEN` ist eine Konstante.
    pub upper: bool,
    pub at: At,
    /// `$name` ist eine Variable.
    pub dollar: bool,
    /// Zeilen mit `#` sind Präprozessor-Anweisungen.
    pub preprocessor: bool,
    /// Gefärbte Rechenzeichen.
    pub operators: &'static str,
    /// `/…/` nach einem Rechenzeichen ist ein regulärer Ausdruck.
    pub regex: bool,
    /// JSX-Tags.
    pub jsx: bool,
    /// `name:` ist ein Schlüssel.
    pub keys: bool,
    /// `"name":` ist ein Schlüssel (JSON).
    pub quoted_keys: bool,
    /// `'a` ist eine Lebensdauer (Rust), `:name` ein Symbol (Ruby).
    pub symbol: Option<char>,
    /// Anfänge von Attributen bis `]`: `#[…]` (Rust), `[…]` am Zeilenanfang (C#).
    pub attributes: &'static [&'static str],
    /// Zahlen färben (nicht in der Shell: dort sind es meist Argumente).
    pub numbers: bool,
    /// `ziel: quellen` am Zeilenanfang (Makefile).
    pub targets: bool,
    /// Rahmen `<?php … ?>`.
    pub php_tags: bool,
}

const NO_WORDS: Words = Words { keywords: "", constants: "", builtins: "" };
const BASE: Lang = Lang {
    words: NO_WORDS,
    ignore_case: false,
    name_chars: "",
    line_comments: &["//"],
    block_comments: &[("/*", "*/")],
    quotes: &[quote("\""), quote("'")],
    prefixes: "",
    defs: "",
    binds: "",
    decl: Decl::None,
    calls: None,
    caps: None,
    upper: false,
    at: At::Plain,
    dollar: false,
    preprocessor: false,
    operators: "",
    regex: false,
    jsx: false,
    keys: false,
    quoted_keys: false,
    symbol: None,
    attributes: &[],
    numbers: true,
    targets: false,
    php_tags: false,
};

const C_LIKE: Lang =
    Lang { preprocessor: true, decl: Decl::Function, defs: "struct enum union class", prefixes: "uUL8R", ..BASE };
static C: Lang = Lang { words: words::C, ..C_LIKE };
static CPP: Lang = Lang { words: words::CPP, calls: Some(Token::Builtin), ..C_LIKE };
static OBJC: Lang = Lang {
    words: words::OBJECTIVEC,
    name_chars: "@",
    prefixes: "@",
    defs: "@interface @implementation @protocol @class",
    decl: Decl::None,
    ..C_LIKE
};
static CSHARP: Lang = Lang {
    words: words::CSHARP,
    defs: "class interface struct enum record namespace",
    prefixes: "$@",
    attributes: &["["],
    quotes: &[raw("\"\"\""), with(Subst::Brace, false, quote("\"")), quote("'")],
    ..C_LIKE
};
static JAVA: Lang = Lang {
    words: words::JAVA,
    quotes: &[long("\"\"\""), quote("\""), quote("'")],
    defs: "class interface enum record extends implements new",
    decl: Decl::Typed,
    at: At::Color(Token::Constant),
    ..BASE
};
static KOTLIN: Lang = Lang {
    words: words::KOTLIN,
    quotes: &[with(Subst::Dollar, true, raw("\"\"\"")), with(Subst::Dollar, true, quote("\"")), quote("'")],
    defs: "fun class interface object typealias",
    at: At::Color(Token::Constant),
    ..BASE
};
static SWIFT: Lang = Lang {
    words: words::SWIFT,
    quotes: &[with(Subst::Paren, false, long("\"\"\"")), with(Subst::Paren, false, quote("\""))],
    name_chars: "#",
    defs: "func class struct enum protocol extension actor typealias macro",
    caps: Some(Token::Keyword),
    at: At::Color(Token::Constant),
    operators: "+-*/%=<>!&|^~",
    ..BASE
};
static GO: Lang = Lang { words: words::GO, quotes: &[quote("\""), quote("'"), raw("`")], defs: "func", ..BASE };
static RUST: Lang = Lang {
    words: words::RUST,
    quotes: &[long("\""), quote("'")],
    prefixes: "br",
    defs: "fn struct enum trait union type impl",
    binds: "let for",
    attributes: &["#[", "#!["],
    calls: Some(Token::Title),
    symbol: Some('\''),
    ..BASE
};
const JS_QUOTES: &[Quote] = &[quote("\""), quote("'"), with(Subst::Dollar, false, long("`"))];
static JAVASCRIPT: Lang = Lang {
    words: words::JAVASCRIPT,
    name_chars: "$",
    quotes: JS_QUOTES,
    defs: "function class",
    calls: Some(Token::Title),
    caps: Some(Token::Title),
    upper: true,
    regex: true,
    jsx: true,
    keys: true,
    ..BASE
};
static TYPESCRIPT: Lang = Lang {
    words: words::TYPESCRIPT,
    defs: "function class interface type enum namespace",
    at: At::Color(Token::Constant),
    name_chars: "$",
    quotes: JS_QUOTES,
    calls: Some(Token::Title),
    caps: Some(Token::Title),
    upper: true,
    regex: true,
    jsx: true,
    keys: true,
    ..BASE
};
static JSON: Lang =
    Lang { words: Words { keywords: "true false null", ..NO_WORDS }, keys: true, quoted_keys: true, ..BASE };
static PYTHON: Lang = Lang {
    words: words::PYTHON,
    line_comments: &["#"],
    block_comments: &[],
    quotes: &[
        with(Subst::Brace, false, long("\"\"\"")),
        with(Subst::Brace, false, long("'''")),
        with(Subst::Brace, false, quote("\"")),
        with(Subst::Brace, false, quote("'")),
    ],
    prefixes: "rRbBuUfFtT",
    defs: "def class",
    at: At::Line,
    ..BASE
};
static RUBY: Lang = Lang {
    words: words::RUBY,
    name_chars: "?!",
    line_comments: &["#"],
    block_comments: &[("=begin", "=end")],
    quotes: &[with(Subst::Hash, false, long("\"")), long("'"), with(Subst::Hash, false, long("`"))],
    defs: "def class module",
    caps: Some(Token::Title),
    at: At::Color(Token::Constant),
    dollar: true,
    regex: true,
    keys: true,
    symbol: Some(':'),
    ..BASE
};
static PHP: Lang = Lang {
    words: words::PHP,
    php_tags: true,
    line_comments: &["//", "#"],
    quotes: &[with(Subst::Dollar, true, long("\"")), long("'")],
    defs: "function class interface trait enum namespace",
    calls: Some(Token::Title),
    caps: Some(Token::Title),
    upper: true,
    dollar: true,
    ..BASE
};
static PERL: Lang = Lang {
    words: words::PERL,
    regex: true,
    line_comments: &["#"],
    block_comments: &[("=pod", "=cut"), ("=head", "=cut")],
    quotes: &[with(Subst::None, true, long("\"")), long("'")],
    defs: "sub package",
    at: At::Color(Token::Constant),
    dollar: true,
    ..BASE
};
static R: Lang = Lang {
    words: words::R,
    name_chars: ".",
    line_comments: &["#"],
    block_comments: &[],
    quotes: &[long("\""), long("'"), long("`")],
    operators: "+-*/^=<>!&|~:",
    ..BASE
};
static LUA: Lang = Lang {
    words: words::LUA,
    line_comments: &["--"],
    block_comments: &[("--[[", "]]")],
    quotes: &[quote("\""), quote("'"), Quote { close: "]]", ..raw("[[") }],
    defs: "function",
    ..BASE
};
static SQL: Lang = Lang {
    words: words::SQL,
    ignore_case: true,
    line_comments: &["--"],
    quotes: &[raw("'")],
    calls: Some(Token::Builtin),
    at: At::Color(Token::Constant),
    operators: "+-*/=%^~&|!<>",
    ..BASE
};
static BASH: Lang = Lang {
    words: words::BASH,
    numbers: false,
    name_chars: "-.",
    line_comments: &["#"],
    block_comments: &[],
    quotes: &[with(Subst::None, true, long("\"")), raw("'")],
    defs: "function",
    dollar: true,
    ..BASE
};
static MAKEFILE: Lang = Lang {
    words: words::MAKEFILE,
    targets: true,
    line_comments: &["#"],
    block_comments: &[],
    quotes: &[with(Subst::None, true, quote("\""))],
    dollar: true,
    ..BASE
};
static GRAPHQL: Lang = Lang {
    words: words::GRAPHQL,
    line_comments: &["#"],
    block_comments: &[],
    quotes: &[long("\"\"\""), quote("\"")],
    at: At::Color(Token::Constant),
    dollar: true,
    keys: true,
    ..BASE
};
static VBNET: Lang = Lang {
    words: words::VBNET,
    ignore_case: true,
    line_comments: &["'"],
    block_comments: &[],
    quotes: &[Quote { escape: false, ..quote("\"") }],
    ..BASE
};

/// Regeln zu einem Sprachnamen; `None` ohne Sprache, bei `text` und bei unbekannten Namen.
pub(crate) fn find(name: &str) -> Option<Syntax> {
    let name = name.trim().to_ascii_lowercase();
    Some(match name.as_str() {
        "c" | "h" => Syntax::Generic(&C),
        "cpp" | "cc" | "c++" | "h++" | "hpp" | "hh" | "hxx" | "cxx" => Syntax::Generic(&CPP),
        "objectivec" | "mm" | "objc" | "obj-c" | "obj-c++" | "objective-c++" => Syntax::Generic(&OBJC),
        "csharp" | "cs" | "c#" => Syntax::Generic(&CSHARP),
        "java" | "jsp" => Syntax::Generic(&JAVA),
        "kotlin" | "kt" | "kts" | "ktm" | "ktx" => Syntax::Generic(&KOTLIN),
        "swift" => Syntax::Generic(&SWIFT),
        "go" | "golang" => Syntax::Generic(&GO),
        "rust" | "rs" => Syntax::Generic(&RUST),
        "javascript" | "js" | "jsx" | "mjs" | "cjs" => Syntax::Generic(&JAVASCRIPT),
        "typescript" | "ts" | "tsx" | "mts" | "cts" => Syntax::Generic(&TYPESCRIPT),
        "json" | "jsonc" | "json5" => Syntax::Generic(&JSON),
        "python" | "py" | "gyp" | "ipython" => Syntax::Generic(&PYTHON),
        "ruby" | "rb" | "gemspec" | "podspec" | "thor" | "irb" => Syntax::Generic(&RUBY),
        "php" => Syntax::Generic(&PHP),
        "perl" | "pl" | "pm" => Syntax::Generic(&PERL),
        "r" => Syntax::Generic(&R),
        "lua" | "pluto" => Syntax::Generic(&LUA),
        "sql" => Syntax::Generic(&SQL),
        "bash" | "sh" | "zsh" => Syntax::Generic(&BASH),
        "makefile" | "mk" | "mak" | "make" => Syntax::Generic(&MAKEFILE),
        "graphql" | "gql" => Syntax::Generic(&GRAPHQL),
        "vbnet" | "vb" => Syntax::Generic(&VBNET),
        "shell" | "console" | "shellsession" => Syntax::Session { input: &BASH, marks: &["$ ", "# ", "> ", "% "] },
        "python-repl" | "pycon" => Syntax::Session { input: &PYTHON, marks: &[">>> ", "... "] },
        "xml" | "html" | "xhtml" | "rss" | "atom" | "xjb" | "xsd" | "xsl" | "plist" | "wsf" | "svg"
        | "php-template" => Syntax::Markup,
        "markdown" | "md" | "mkdown" | "mkd" => Syntax::Markdown,
        "diff" | "patch" => Syntax::Diff,
        "css" | "scss" | "less" => Syntax::Css,
        "yaml" | "yml" => Syntax::Yaml,
        "ini" | "toml" => Syntax::Ini,
        _ => return None,
    })
}
