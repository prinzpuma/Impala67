//! Zerleger für Programmiersprachen: ein Durchlauf von links nach rechts nach der Tabelle [`Lang`].

use std::collections::HashMap;

use crate::Token;
use crate::langs::{At, Decl, Lang, Subst};
use crate::painter::{Painter, char_at, is_word, line_end, number_end, past, skip, skip_blank};

/// So tief dürfen Einschübe (`${…}`, JSX) verschachtelt sein; darunter bleibt der Text einfarbig.
pub(crate) const MAX_LEVEL: u8 = 8;

/// Nach diesen Wörtern beginnt ein Ausdruck, keine Deklaration.
const NOT_A_TYPE: [&str; 11] =
    ["return", "else", "new", "throw", "case", "goto", "delete", "yield", "assert", "await", "package"];
/// Schlüsselwörter, die auch hinter einem Punkt welche sind; alles andere ist dort ein Feld oder eine Methode.
const AFTER_DOT: [&str; 7] = ["class", "await", "this", "super", "self", "prototype", "Type"];

type WordTable = HashMap<&'static str, Token>;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Prev {
    /// Anfang, Rechenzeichen, öffnende Klammer: Es folgt ein Ausdruck.
    Operator,
    /// Name, Zahl, Zeichenkette, schließende Klammer.
    Value,
    Keyword,
}

pub(crate) struct Lexer<'x, 'a> {
    pub lang: &'static Lang,
    words: &'x WordTable,
    pub p: &'x mut Painter<'a>,
    pub s: &'a str,
    pub to: usize,
    pub level: u8,
    prev: Prev,
    /// Vor dem nächsten Namen steht etwas wie ein Typ (für `typ name(`).
    typed: bool,
    /// Der nächste Name ist neu (nach `fn`, `class`, `let` …) und bekommt diese Farbe.
    naming: Option<Token>,
    /// Direkt davor stand `const`, `let` oder `var`.
    binding: bool,
    /// Name aus einer Typ-Deklaration weiter vorn: Anfang und Farbe.
    declared: Option<(usize, Token)>,
    /// Klammertiefe und „hinter einem `=`“: Dort stehen Aufrufe, keine Deklarationen.
    depth: u32,
    assigned: bool,
    /// Hinter dieser Klammertiefe folgt der Methodenname (Go: `func (r *T) Name`).
    receiver: Option<u32>,
}

pub(crate) fn paint(lang: &'static Lang, p: &mut Painter, from: usize, to: usize) {
    let mut words = WordTable::new();
    let w = &lang.words;
    for (list, token) in [(w.builtins, Token::Builtin), (w.keywords, Token::Keyword), (w.constants, Token::Constant)] {
        words.extend(list.split(' ').filter(|w| !w.is_empty()).map(|w| (w, token)));
    }
    Lexer::new(lang, &words, p, to, 0).run(from);
}

impl<'x, 'a> Lexer<'x, 'a> {
    fn new(lang: &'static Lang, words: &'x WordTable, p: &'x mut Painter<'a>, to: usize, level: u8) -> Self {
        let s = p.text;
        Lexer {
            lang,
            words,
            p,
            s,
            to,
            level,
            prev: Prev::Operator,
            typed: false,
            naming: None,
            binding: false,
            declared: None,
            depth: 0,
            assigned: false,
            receiver: None,
        }
    }

    /// Eingeschobenen Code färben (`${…}`, JSX-Ausdruck).
    pub fn nested(&mut self, from: usize, to: usize) {
        if self.level < MAX_LEVEL {
            Lexer::new(self.lang, self.words, self.p, to, self.level + 1).run(from);
        }
    }

    fn run(&mut self, from: usize) {
        let mut i = from;
        let mut line_start = true;
        while let Some(c) = char_at(self.s, i, self.to) {
            if c == '\n' {
                line_start = true;
                i += 1;
            } else if c.is_whitespace() {
                i += c.len_utf8();
            } else {
                i = self.step(i, c, line_start).max(i + c.len_utf8());
                line_start = false;
            }
        }
    }

    fn at(&self, i: usize, what: &str) -> bool {
        self.s[i..self.to].starts_with(what)
    }

    pub fn end_value(&mut self, end: usize) -> usize {
        self.prev = Prev::Value;
        self.typed = false;
        self.naming = None;
        end
    }

    fn color(&mut self, from: usize, end: usize, token: Token) -> usize {
        self.p.put(from, end, token);
        self.end_value(end)
    }

    /// Ein Stück ab `i`; liefert sein Ende.
    fn step(&mut self, i: usize, c: char, line_start: bool) -> usize {
        let lang = self.lang;
        if i == 0 && self.at(0, "#!") {
            let end = line_end(self.s, 0, self.to);
            self.p.put(0, end, Token::Constant);
            return end;
        }
        if let Some(end) = self.comment(i, line_start) {
            return end;
        }
        if lang.preprocessor && line_start && c == '#' {
            return self.directive(i);
        }
        if let Some(end) = self.whole(i, c, line_start) {
            self.p.put(i, end, if lang.targets { Token::Section } else { Token::Constant });
            return end;
        }
        if let Some(end) = self.symbol(i, c).or_else(|| self.quoted(i)) {
            return end;
        }
        if lang.numbers && c.is_ascii_digit() || (c == '.' && self.digit_at(i + 1) && self.prev != Prev::Value) {
            let end = number_end(self.s, i, self.to);
            return self.color(i, end, Token::Constant);
        }
        if self.is_name(c) {
            return self.word(i);
        }
        if let Some(end) = self.variable(i, c).or_else(|| self.annotation(i, c, line_start)) {
            return end;
        }
        if self.prev != Prev::Value {
            let end = match c {
                '/' if lang.regex => self.regex(i),
                '<' if lang.jsx => self.jsx(i),
                _ => None,
            };
            if let Some(end) = end {
                return self.end_value(end);
            }
        }
        self.punctuation(i, c)
    }

    /// Stücke, die als Ganzes eine Farbe haben: Rust-Attribute, PHP-Rahmen, Ziele im Makefile.
    fn whole(&self, i: usize, c: char, line_start: bool) -> Option<usize> {
        let lang = self.lang;
        if lang.attributes.iter().any(|a| self.at(i, a) && (line_start || a.len() > 1)) {
            return balanced(self.s, i, self.to, '[', ']').map(|e| e + 1);
        }
        if lang.php_tags && (self.at(i, "<?") || self.at(i, "?>")) {
            return Some(i + if self.at(i, "<?php") { 5 } else { 2 });
        }
        let end = line_end(self.s, i, self.to);
        let target = lang.targets && line_start && is_word(c) && (i == 0 || self.s[..i].ends_with('\n'));
        (target && self.s[i..end].contains(':') && !self.s[i..end].contains('=')).then_some(end)
    }

    fn digit_at(&self, i: usize) -> bool {
        i < self.to && self.s.as_bytes()[i].is_ascii_digit()
    }

    pub fn is_name(&self, c: char) -> bool {
        is_word(c) || self.lang.name_chars.contains(c) && !matches!(c, '-' | '.' | '?' | '!')
    }

    // ---- Kommentare ----

    fn comment(&mut self, i: usize, line_start: bool) -> Option<usize> {
        let lang = self.lang;
        // Ruby und Perl: `=begin` nur am Zeilenanfang.
        let block =
            lang.block_comments.iter().find(|(open, _)| self.at(i, open) && (line_start || !open.starts_with('=')));
        let end = if let Some((open, close)) = block {
            past(self.s, i + open.len(), self.to, close)
        } else {
            let open = lang.line_comments.iter().find(|open| self.at(i, open))?;
            // `$#`, `a#b`: In der Shell beginnt ein Kommentar nur nach einem Leerzeichen.
            if *open == "#" && self.s[..i].chars().next_back().is_some_and(|c| c == '$' || is_word(c)) {
                return None;
            }
            line_end(self.s, i, self.to)
        };
        self.paint_comment(i, end);
        Some(end)
    }

    /// Kommentar mit hervorgehobenen Marken (`@param` in Doku-Kommentaren, `TODO:`).
    fn paint_comment(&mut self, from: usize, end: usize) {
        let doc = self.at(from, "/**");
        let mut at = from;
        for (k, c) in self.s[from..end].char_indices() {
            let i = from + k;
            if i < at || !(c == '@' && doc || c.is_ascii_uppercase()) {
                continue;
            }
            if self.s[..i].chars().next_back().is_some_and(is_word) {
                continue;
            }
            let stop = skip(self.s, i + 1, end, is_word);
            let marked = match c {
                '@' => stop > i + 1,
                _ => {
                    matches!(&self.s[i..stop], "TODO" | "FIXME" | "NOTE" | "BUG" | "OPTIMIZE" | "HACK" | "XXX")
                        && self.at(stop, ":")
                }
            };
            if marked {
                let stop = if c == '@' { stop } else { stop + 1 };
                self.p.put(at, i, Token::Comment);
                self.p.put(i, stop, Token::Keyword);
                at = stop;
            }
        }
        self.p.put(at, end, Token::Comment);
    }

    // ---- Präprozessor, Variablen, Anmerkungen ----

    /// `#include <x>`, `#define …` samt Fortsetzungszeilen.
    fn directive(&mut self, i: usize) -> usize {
        let mut end = line_end(self.s, i, self.to);
        while end < self.to && self.s[..end].trim_end_matches('\r').ends_with('\\') {
            end = line_end(self.s, end + 1, self.to);
        }
        let name = skip_blank(self.s, i + 1, end);
        let name_end = skip(self.s, name, end, is_word);
        self.p.put(i, name, Token::Constant);
        self.p.put(name, name_end, Token::Keyword);
        let include = matches!(&self.s[name..name_end], "include" | "import");
        let mut at = name_end;
        while let Some(c) = char_at(self.s, at, end) {
            let stop = match c {
                '"' => past(self.s, at + 1, end, "\""),
                '<' if include => past(self.s, at + 1, end, ">"),
                '/' if self.at(at, "//") => end,
                '/' if self.at(at, "/*") => past(self.s, at + 2, end, "*/"),
                _ => at,
            };
            if stop > at {
                self.p.put(at, stop, if c == '/' { Token::Comment } else { Token::Text });
                at = stop;
            } else {
                self.p.put(at, at + c.len_utf8(), Token::Constant);
                at += c.len_utf8();
            }
        }
        end
    }

    /// `$name`, `${…}`, `$1`; im Makefile auch `$(NAME)`.
    fn variable(&mut self, i: usize, c: char) -> Option<usize> {
        if c != '$' || !self.lang.dollar {
            return None;
        }
        let end = variable_end(self.s, i, self.to)?;
        let this = &self.s[i..end] == "$this";
        Some(self.color(i, end, if this { Token::Keyword } else { Token::Constant }))
    }

    fn annotation(&mut self, i: usize, c: char, line_start: bool) -> Option<usize> {
        if c != '@' {
            return None;
        }
        let name = skip(self.s, i, self.to, |c| c == '@');
        let end = skip(self.s, name, self.to, is_word);
        match self.lang.at {
            At::Color(token) if end > name => {
                self.p.put(i, end, token);
                self.prev = if self.lang.dollar { Prev::Value } else { Prev::Operator };
                Some(end)
            }
            At::Line if line_start => {
                let end = line_end(self.s, i, self.to);
                self.p.put(i, end, Token::Constant);
                Some(end)
            }
            _ => None,
        }
    }

    fn symbol(&mut self, i: usize, c: char) -> Option<usize> {
        if self.lang.symbol != Some(c) || self.s[..i].ends_with(c) {
            return None;
        }
        let end = skip(self.s, i + 1, self.to, is_word);
        let first = char_at(self.s, i + 1, end)?;
        // Rust: `'a'` ist ein Zeichen. Ruby: `a ? b :c` und `x:1` sind keine Symbole.
        if first.is_ascii_digit() || (c == '\'' && self.at(end, "'")) || (c == ':' && self.s[..i].ends_with(is_word)) {
            return None;
        }
        Some(self.color(i, end, Token::Builtin))
    }

    fn punctuation(&mut self, i: usize, c: char) -> usize {
        let end = i + c.len_utf8();
        if self.lang.operators.contains(c) {
            self.p.put(i, end, Token::Constant);
        }
        match c {
            '(' => {
                // Go: `func (r *T) Name(` – der Name folgt erst hinter dem Empfänger.
                if self.naming.is_some() && self.s[..i].ends_with(' ') {
                    self.receiver = Some(self.depth);
                }
                self.depth += 1;
            }
            ')' => {
                self.depth = self.depth.saturating_sub(1);
                if self.receiver.is_some_and(|d| d == self.depth) {
                    self.receiver = None;
                    self.prev = Prev::Value;
                    self.naming = Some(Token::Title);
                    return end;
                }
            }
            '=' => self.assigned = true,
            ';' | '{' | '}' => self.assigned = false,
            // `fun <T> name(`: Der Name folgt hinter den Typ-Parametern.
            '<' if self.naming.is_some() => {
                if let Some(stop) = self.type_args(i) {
                    self.nested(end, stop - 1);
                    return stop;
                }
            }
            _ => {}
        }
        self.naming = self.naming.filter(|_| matches!(c, '*' | '&' | '.'));
        self.typed = match c {
            '*' | '&' => self.typed || self.prev == Prev::Value,
            '>' | ']' => true,
            _ => false,
        };
        self.prev = if matches!(c, ')' | ']' | '}') { Prev::Value } else { Prev::Operator };
        end
    }

    // ---- Namen ----

    fn word(&mut self, i: usize) -> usize {
        let lang = self.lang;
        let mut end = skip(self.s, i, self.to, |c| is_word(c) || lang.name_chars.contains(c));
        if let Some(end) = self.prefixed(i, end) {
            return end;
        }
        // Rust-Makros heißen in der Wortliste mit Ausrufezeichen.
        if self.at(end, "!") && self.words.contains_key(&self.s[i..=end]) {
            end += 1;
        }
        let word = &self.s[i..end];
        let member = self.s[..i].ends_with('.') || (lang.name_chars.contains('-') && self.s[..i].ends_with('/'));
        let known =
            if lang.ignore_case { self.words.get(word.to_ascii_lowercase().as_str()) } else { self.words.get(word) };
        let known = known.copied().filter(|_| !member || AFTER_DOT.contains(&word));
        let known = known.or_else(|| (lang.preprocessor && word.ends_with("_t")).then_some(Token::Keyword));
        let call = self.at(end, "(");
        let keyword = known == Some(Token::Keyword);

        let declared = self.declared.take_if(|d| d.0 == i).map(|d| d.1);
        let naming = self.naming.filter(|_| known.is_none_or(|t| t == Token::Builtin));
        // `let Some(x)`: Das ist ein Muster, keine neue Variable.
        let naming = naming.filter(|&t| t == Token::Title || !call);
        let token = if declared.is_some() {
            declared
        } else if naming.is_some() {
            // `fun List<T>.name(`: Erst der letzte Teil ist der neue Name.
            if self.at(self.type_args(end).unwrap_or(end), ".") {
                return end;
            }
            naming
        } else if lang.keys && !member && (self.at(end, ":") && !self.at(end, "::") || self.at(end, "?:")) {
            Some(if lang.symbol.is_some() { Token::Builtin } else { Token::Constant })
        } else if lang.decl == Decl::Typed && !member && self.declaration(word, end) {
            Some(Token::Keyword)
        } else if lang.jsx && self.arrow_function(end) {
            Some(Token::Title)
        } else {
            known
                .filter(|&t| match t {
                    Token::Builtin => lang.caps.is_none() || !starts_upper(word),
                    // Rust: `Some(x)` ist ein Aufruf.
                    Token::Constant => !call || lang.calls != Some(Token::Title),
                    _ => true,
                })
                .or_else(|| self.unknown(word, end, call))
        };
        if let Some(token) = token {
            self.p.put(i, end, token);
        }
        self.prev = if keyword && !matches!(word, "this" | "super" | "self") { Prev::Keyword } else { Prev::Value };
        self.binding = matches!(word, "const" | "let" | "var");
        self.typed = !NOT_A_TYPE.contains(&word);
        let listed = |list: &str| keyword && !member && list.split(' ').any(|d| d == word);
        self.naming = if listed(lang.defs) {
            Some(Token::Title)
        } else if listed(lang.binds) {
            Some(Token::Constant)
        } else {
            self.naming.filter(|&t| t == Token::Constant && word == "mut")
        };
        end
    }

    /// Farbe eines Namens, der in keiner Wortliste steht.
    fn unknown(&self, word: &str, end: usize, call: bool) -> Option<Token> {
        let lang = self.lang;
        if lang.decl == Decl::Function && call && self.typed && self.depth == 0 && !self.assigned {
            Some(Token::Title)
        } else if lang.upper && is_upper(word) {
            Some(Token::Constant)
        } else if lang.caps.is_some() && starts_upper(word) && word.len() > 1 {
            lang.caps
        } else if lang.name_chars.contains('-') && self.at(end, "()") {
            // Shell: `name() {`
            Some(Token::Title)
        } else if lang.jsx && matches!(word, "get" | "set") && self.accessor(end) {
            Some(Token::Keyword)
        } else {
            lang.calls.filter(|_| call)
        }
    }

    /// `get name(` in einer Klasse.
    fn accessor(&self, end: usize) -> bool {
        let name = skip_blank(self.s, end, self.to);
        let name_end = skip(self.s, name, self.to, is_word);
        name > end && name_end > name && self.at(name_end, "(")
    }

    /// `const name = (…) =>` und `const name = async x =>`: Der Name gehört zu einer Funktion.
    fn arrow_function(&self, end: usize) -> bool {
        if !self.binding {
            return false;
        }
        let equals = skip_blank(self.s, end, self.to);
        if !self.at(equals, "=") {
            return false;
        }
        let mut at = skip_blank(self.s, equals + 1, self.to);
        if self.at(at, "async") {
            at = skip_blank(self.s, at + 5, self.to);
        }
        let params = match char_at(self.s, at, self.to) {
            Some('(') => balanced(self.s, at, self.to, '(', ')').map_or(at, |e| e + 1),
            _ => skip(self.s, at, self.to, |c| is_word(c) || c == '$'),
        };
        params > at && self.at(skip_blank(self.s, params, self.to), "=>")
    }

    /// Ende von Typ-Argumenten `<…>` ab `at`, wenn dort in derselben Zeile welche stehen.
    fn type_args(&self, at: usize) -> Option<usize> {
        if !self.at(at, "<") {
            return None;
        }
        let close = balanced(self.s, at, line_end(self.s, at, self.to), '<', '>')?;
        self.s[at..close].chars().all(|c| is_word(c) || " <>,.:?&[]'()".contains(c)).then_some(close + 1)
    }

    /// Java: Steht hier `Typ name(` oder `Typ name =`? Merkt sich dann den Namen.
    fn declaration(&mut self, word: &str, end: usize) -> bool {
        if NOT_A_TYPE.contains(&word) || matches!(word, "extends" | "implements" | "instanceof") {
            return false;
        }
        let mut at = self.type_args(end).unwrap_or(end);
        while self.at(at, "[]") {
            at += 2;
        }
        let name = skip_blank(self.s, at, self.to);
        let name_end = skip(self.s, name, self.to, is_word);
        if name == at || name == name_end || self.words.contains_key(&self.s[name..name_end]) || self.digit_at(name) {
            return false;
        }
        let next = skip_blank(self.s, name_end, self.to);
        let token = if self.at(next, "(") {
            Token::Title
        } else if self.at(next, "=") && !self.at(next, "==") {
            Token::Constant
        } else {
            return false;
        };
        self.declared = Some((name, token));
        true
    }

    /// `/…/flags` in einer Zeile.
    fn regex(&mut self, i: usize) -> Option<usize> {
        let (mut class, mut escaped) = (false, false);
        for (k, c) in self.s[i + 1..self.to].char_indices() {
            match c {
                '\n' => return None,
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '[' => class = true,
                ']' => class = false,
                '/' if !class => {
                    let end = skip(self.s, i + k + 2, self.to, |c| c.is_ascii_lowercase());
                    self.p.put(i, end, Token::Text);
                    return Some(end);
                }
                _ => {}
            }
        }
        None
    }

    pub fn subst_open(&self, i: usize, kind: Subst) -> Option<(usize, char, char)> {
        let (open, a, b) = match kind {
            Subst::None => return None,
            Subst::Dollar => ("${", '{', '}'),
            Subst::Hash => ("#{", '{', '}'),
            Subst::Paren => ("\\(", '(', ')'),
            Subst::Brace => ("{", '{', '}'),
        };
        self.at(i, open).then_some((i + open.len() - 1, a, b))
    }
}

fn starts_upper(word: &str) -> bool {
    word.starts_with(|c: char| c.is_uppercase())
}

fn is_upper(word: &str) -> bool {
    word.len() > 1 && starts_upper(word) && word.chars().all(|c| c == '_' || c.is_ascii_digit() || c.is_uppercase())
}

/// Ende einer Variablen ab `$`; `None`, wenn keine folgt.
pub(crate) fn variable_end(s: &str, i: usize, to: usize) -> Option<usize> {
    let next = char_at(s, i + 1, to)?;
    match next {
        '{' => balanced(s, i + 1, to, '{', '}').map(|e| e + 1),
        // `$(NAME)` im Makefile; `$(befehl …)` der Shell ist Code.
        '(' => {
            let end = skip(s, i + 2, to, |c| is_word(c) || "-.".contains(c));
            (end > i + 2 && s[end..to].starts_with(')') && s[i + 2..end].chars().all(|c| !c.is_lowercase()))
                .then_some(end + 1)
        }
        '@' | '#' | '?' | '*' | '<' | '^' | '!' | '$' => Some(i + 2),
        c if is_word(c) => Some(skip(s, i + 1, to, is_word)),
        _ => None,
    }
}

/// Stelle der schließenden Klammer zur öffnenden bei `at`. Sucht nur ein Stück weit, damit lauter
/// offene Klammern in langem Text nicht quadratisch lange dauern.
pub(crate) fn balanced(s: &str, at: usize, to: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0u32;
    for (k, c) in s[at..to].char_indices().take(20_000) {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(at + k);
            }
        }
    }
    None
}
