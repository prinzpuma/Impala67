//! Zerlegt math.js-Ausdrücke in einen Baum. Rangfolge der Operatoren wie in math.js, auch bei weggelassenem
//! Malzeichen (`2 pi`, `1/2 x`, `(1+2)(3+4)`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    DotMul,
    DotDiv,
    DotPow,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    Xor,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Node {
    Num(f64),
    Str(String),
    Sym(String),
    /// `:` als Index (ganze Zeile oder Spalte).
    All,
    Array(Vec<Node>),
    Object(Vec<(String, Node)>),
    /// Eingeklammert: `(a)(3)` ist ein Produkt, kein Aufruf.
    Group(Box<Node>),
    Neg(Box<Node>),
    Not(Box<Node>),
    Factorial(Box<Node>),
    Transpose(Box<Node>),
    /// `5%`
    Percent(Box<Node>),
    Bin(Op, Box<Node>, Box<Node>),
    Cond(Box<Node>, Box<Node>, Box<Node>),
    /// Anfang, Schrittweite, Ende (`1:2:9`)
    Range(Box<Node>, Option<Box<Node>>, Box<Node>),
    Call(String, Vec<Node>),
    Index(Box<Node>, Vec<Node>),
    Field(Box<Node>, String),
    Assign(String, Box<Node>),
    Define(String, Vec<String>, Box<Node>),
}

/// Anweisung und ob ihr Ergebnis gezeigt wird (nicht mit `;` abgeschlossen).
pub(super) type Statement = (Node, bool);

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Sym(String),
    Op(&'static str),
    Line,
    End,
}

const OPS: [&str; 34] = [
    "**", ".*", "./", ".^", ".'", "==", "!=", "<=", ">=", "&&", "||", "+", "-", "*", "/", "%", "^", "=", "<", ">", "!", "'",
    "(", ")", "[", "]", "{", "}", ",", ";", ":", "?", ".", "·",
];
const WORDS: [&str; 7] = ["mod", "and", "or", "xor", "not", "to", "in"];
/// Tiefer verschachtelte Ausdrücke sind keine Rechnung mehr (und sprengten den Stapel).
const MAX_DEPTH: usize = 80;
/// Lange Ketten (`1+1+…`) werden zu ebenso tiefen Bäumen.
const MAX_TOKENS: usize = 4000;

fn tokens(src: &str) -> Result<Vec<Tok>, String> {
    let mut out: Vec<Tok> = vec![];
    // Offene Klammern: Zeilenwechsel darin zählen nicht.
    let mut open = 0usize;
    let mut rest = src;
    while let Some(c) = rest.chars().next() {
        if c == '\n' {
            if open == 0 {
                out.push(Tok::Line);
            }
            rest = &rest[1..];
        } else if c.is_whitespace() {
            rest = &rest[c.len_utf8()..];
        } else if c == '#' {
            rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
        } else if c.is_ascii_digit() || (c == '.' && rest[1..].starts_with(|d: char| d.is_ascii_digit())) {
            let len = number_len(rest);
            let (text, tail) = rest.split_at(len);
            out.push(Tok::Num(text.parse().map_err(|_| format!("Keine gültige Zahl: {text}"))?));
            rest = tail;
        } else if c.is_alphabetic() || c == '_' {
            let len = rest.find(|x: char| !(x.is_alphanumeric() || x == '_')).unwrap_or(rest.len());
            let (word, tail) = rest.split_at(len);
            out.push(match WORDS.iter().find(|w| **w == word) {
                Some(w) => Tok::Op(w),
                None => Tok::Sym(word.to_owned()),
            });
            rest = tail;
        } else if c == '"' || (c == '\'' && !ends_value(out.last())) {
            let end = rest[1..].find(c).ok_or("Anführungszeichen nicht geschlossen.")?;
            out.push(Tok::Str(rest[1..=end].to_owned()));
            rest = &rest[end + 2..];
        } else if let Some(op) = OPS.iter().find(|o| rest.starts_with(**o)) {
            match *op {
                "(" | "[" | "{" => open += 1,
                ")" | "]" | "}" => open = open.saturating_sub(1),
                _ => {}
            }
            out.push(Tok::Op(match *op {
                "**" => "^",
                "·" => "*",
                "&&" => "and",
                "||" => "or",
                ".'" => "'",
                o => o,
            }));
            rest = &rest[op.len()..];
        } else {
            let (op, len) = match c {
                '×' => ("*", c.len_utf8()),
                '÷' => ("/", c.len_utf8()),
                '−' | '–' => ("-", c.len_utf8()),
                _ => return Err(format!("Unbekanntes Zeichen „{c}“.")),
            };
            out.push(Tok::Op(op));
            rest = &rest[len..];
        }
    }
    out.push(Tok::End);
    Ok(out)
}

/// Steht das Zeichen hinter einem Wert? Dann ist `'` die Transponierte und kein Textanfang.
fn ends_value(last: Option<&Tok>) -> bool {
    matches!(last, Some(Tok::Num(_) | Tok::Sym(_) | Tok::Str(_) | Tok::Op(")" | "]" | "}" | "'" | "!")))
}

/// Länge der Zahl am Anfang: `12`, `1.5`, `.5`, `2e-3` (`2 e` und `2exp(1)` bleiben ein Produkt).
fn number_len(s: &str) -> usize {
    let b = s.as_bytes();
    let digits = |mut i: usize| {
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let mut i = digits(0);
    // `2.*x`, `2./x` und `2.^x` sind elementweise Rechenzeichen.
    if b.get(i) == Some(&b'.') && !matches!(b.get(i + 1), Some(b'*' | b'/' | b'^' | b'\'')) {
        i = digits(i + 1);
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        if b.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
            i = digits(i + 1 + sign);
        }
    }
    i
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
    depth: usize,
}

type Res = Result<Node, String>;

fn bin(op: Op, a: Node, b: Node) -> Node {
    Node::Bin(op, Box::new(a), Box::new(b))
}

pub(super) fn parse(src: &str) -> Result<Vec<Statement>, String> {
    let toks = tokens(src)?;
    if toks.len() > MAX_TOKENS {
        return Err("Der Ausdruck ist zu lang.".into());
    }
    let mut p = Parser { toks, at: 0, depth: 0 };
    let mut out = vec![];
    loop {
        while p.eat(";") || p.eat_line() {}
        if *p.peek() == Tok::End {
            return Ok(out);
        }
        let node = p.assignment()?;
        let hidden = *p.peek() == Tok::Op(";");
        if !hidden && !matches!(p.peek(), Tok::Line | Tok::End) {
            return Err(p.unexpected());
        }
        out.push((node, !hidden));
    }
}

/// Ein einzelner Ausdruck (Integrand als Text).
pub(super) fn parse_one(src: &str) -> Res {
    match parse(src)?.as_slice() {
        [(node, _)] => Ok(node.clone()),
        _ => Err(format!("Kein einzelner Ausdruck: {src}")),
    }
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.at]
    }

    fn peek_at(&self, n: usize) -> &Tok {
        self.toks.get(self.at + n).unwrap_or(&Tok::End)
    }

    fn next(&mut self) -> Tok {
        let t = self.toks[self.at].clone();
        self.at = (self.at + 1).min(self.toks.len() - 1);
        t
    }

    fn eat(&mut self, op: &str) -> bool {
        let hit = matches!(self.peek(), Tok::Op(o) if *o == op);
        if hit {
            self.next();
        }
        hit
    }

    fn eat_line(&mut self) -> bool {
        let hit = *self.peek() == Tok::Line;
        if hit {
            self.next();
        }
        hit
    }

    fn expect(&mut self, op: &str) -> Result<(), String> {
        if self.eat(op) { Ok(()) } else { Err(format!("„{op}“ erwartet. {}", self.unexpected())) }
    }

    fn unexpected(&self) -> String {
        match self.peek() {
            Tok::End => "Der Ausdruck ist unvollständig.".into(),
            Tok::Line => "Unerwartetes Zeilenende.".into(),
            Tok::Num(n) => format!("Unerwartete Zahl {n}."),
            Tok::Str(s) => format!("Unerwarteter Text „{s}“."),
            Tok::Sym(s) => format!("Unerwarteter Name „{s}“."),
            Tok::Op(o) => format!("Unerwartetes „{o}“."),
        }
    }

    /// Eine Ebene linksbündiger Operatoren.
    fn level(&mut self, ops: &[(&str, Op)], next: fn(&mut Self) -> Res) -> Res {
        let mut a = next(self)?;
        'more: loop {
            for (text, op) in ops {
                if self.eat(text) {
                    a = bin(*op, a, next(self)?);
                    continue 'more;
                }
            }
            return Ok(a);
        }
    }

    fn assignment(&mut self) -> Res {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("Der Ausdruck ist zu tief verschachtelt.".into());
        }
        let node = self.assignment_inner();
        self.depth -= 1;
        node
    }

    fn assignment_inner(&mut self) -> Res {
        let left = self.conditional()?;
        if !self.eat("=") {
            return Ok(left);
        }
        let right = Box::new(self.assignment()?);
        match left {
            Node::Sym(name) => Ok(Node::Assign(name, right)),
            Node::Call(name, params) => {
                let params: Option<Vec<String>> =
                    params.into_iter().map(|p| if let Node::Sym(s) = p { Some(s) } else { None }).collect();
                let params = params.ok_or_else(|| format!("Parameter von {name} müssen Namen sein."))?;
                Ok(Node::Define(name, params, right))
            }
            _ => Err("Links vom = muss ein Name stehen (zum Vergleichen ==).".into()),
        }
    }

    fn conditional(&mut self) -> Res {
        let test = self.or()?;
        if !self.eat("?") {
            return Ok(test);
        }
        let yes = self.assignment()?;
        self.expect(":")?;
        let no = self.assignment()?;
        Ok(Node::Cond(Box::new(test), Box::new(yes), Box::new(no)))
    }

    fn or(&mut self) -> Res {
        self.level(&[("or", Op::Or)], Self::xor)
    }

    fn xor(&mut self) -> Res {
        self.level(&[("xor", Op::Xor)], Self::and)
    }

    fn and(&mut self) -> Res {
        self.level(&[("and", Op::And)], Self::relation)
    }

    fn relation(&mut self) -> Res {
        const OPS: [(&str, Op); 6] =
            [("==", Op::Eq), ("!=", Op::Ne), ("<=", Op::Le), (">=", Op::Ge), ("<", Op::Lt), (">", Op::Gt)];
        let mut last = self.range()?;
        let mut all: Option<Node> = None;
        // `a < b < c` prüft wie in math.js jedes Paar.
        while let Some((_, op)) = OPS.iter().find(|(t, _)| self.eat(t)) {
            let right = self.range()?;
            let pair = bin(*op, last, right.clone());
            all = Some(match all {
                Some(a) => bin(Op::And, a, pair),
                None => pair,
            });
            last = right;
        }
        Ok(all.unwrap_or(last))
    }

    fn range(&mut self) -> Res {
        let start = self.sum()?;
        // In `a ? b : c` gehört der Doppelpunkt zur Bedingung; Bereiche stehen dort in Klammern.
        if !matches!(self.peek(), Tok::Op(":")) || self.in_condition() {
            return Ok(start);
        }
        self.next();
        let second = self.sum()?;
        if self.eat(":") {
            let end = self.sum()?;
            return Ok(Node::Range(Box::new(start), Some(Box::new(second)), Box::new(end)));
        }
        Ok(Node::Range(Box::new(start), None, Box::new(second)))
    }

    /// Steht vor dieser Stelle auf gleicher Klammerebene ein `?` ohne sein `:`?
    fn in_condition(&self) -> bool {
        let (mut level, mut colons) = (0i32, 0i32);
        for t in self.toks[..self.at].iter().rev() {
            match t {
                Tok::Op(")" | "]" | "}") => level += 1,
                Tok::Op("(" | "[" | "{") if level == 0 => return false,
                Tok::Op("(" | "[" | "{") => level -= 1,
                Tok::Op(":") if level == 0 => colons += 1,
                Tok::Op("?") if level == 0 && colons == 0 => return true,
                Tok::Op("?") if level == 0 => colons -= 1,
                Tok::Line | Tok::Op(";") if level == 0 => return false,
                _ => {}
            }
        }
        false
    }

    fn sum(&mut self) -> Res {
        let mut a = self.product()?;
        loop {
            let op = if self.eat("+") {
                Op::Add
            } else if self.eat("-") {
                Op::Sub
            } else {
                return Ok(a);
            };
            let b = self.product()?;
            // `100 + 10%` = 110
            a = match b {
                Node::Percent(p) => {
                    let part = bin(Op::Mul, a.clone(), Node::Percent(p));
                    bin(op, a, part)
                }
                b => bin(op, a, b),
            };
        }
    }

    fn product(&mut self) -> Res {
        let mut a = self.implicit()?;
        loop {
            let op = match self.peek() {
                Tok::Op("*") => Op::Mul,
                Tok::Op("/") => Op::Div,
                Tok::Op(".*") => Op::DotMul,
                Tok::Op("./") => Op::DotDiv,
                Tok::Op("mod") => Op::Mod,
                Tok::Op("%") => {
                    self.next();
                    if matches!(self.peek(), Tok::Num(_) | Tok::Sym(_) | Tok::Op("(" | "[")) {
                        a = bin(Op::Mod, a, self.implicit()?);
                    } else {
                        a = Node::Percent(Box::new(a));
                    }
                    continue;
                }
                Tok::Op(o @ ("to" | "in")) => return Err(format!("Einheiten umrechnen („{o}“) geht hier nicht. Mit Zahlen rechnen, z. B. m = cm / 100.")),
                _ => return Ok(a),
            };
            self.next();
            a = bin(op, a, self.implicit()?);
        }
    }

    /// Weggelassenes Malzeichen: bindet stärker als `*` und `/`.
    fn implicit(&mut self) -> Res {
        let mut a = self.fraction()?;
        let mut last_is_number = matches!(a, Node::Num(_) | Node::Neg(_));
        while match self.peek() {
            Tok::Sym(_) | Tok::Op("(") => true,
            Tok::Num(_) => !last_is_number,
            _ => false,
        } {
            let b = self.fraction()?;
            last_is_number = matches!(b, Node::Num(_));
            a = bin(Op::Mul, a, b);
        }
        Ok(a)
    }

    /// `1/2 x` ist (1/2)·x, `a/2 x` dagegen a/(2x).
    fn fraction(&mut self) -> Res {
        let a = self.unary()?;
        let number = match &a {
            Node::Num(_) => true,
            Node::Neg(n) => matches!(**n, Node::Num(_)),
            _ => false,
        };
        if number
            && *self.peek() == Tok::Op("/")
            && matches!(self.peek_at(1), Tok::Num(_))
            && matches!(self.peek_at(2), Tok::Sym(_) | Tok::Op("("))
        {
            self.next();
            return Ok(bin(Op::Div, a, self.unary()?));
        }
        Ok(a)
    }

    fn unary(&mut self) -> Res {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("Der Ausdruck ist zu tief verschachtelt.".into());
        }
        let node = if self.eat("-") {
            self.unary().map(|n| Node::Neg(Box::new(n)))
        } else if self.eat("+") {
            self.unary()
        } else if self.eat("not") {
            self.unary().map(|n| Node::Not(Box::new(n)))
        } else {
            self.power()
        };
        self.depth -= 1;
        node
    }

    fn power(&mut self) -> Res {
        let base = self.postfix()?;
        let op = if self.eat("^") {
            Op::Pow
        } else if self.eat(".^") {
            Op::DotPow
        } else {
            return Ok(base);
        };
        Ok(bin(op, base, self.unary()?))
    }

    fn postfix(&mut self) -> Res {
        let mut a = self.access()?;
        loop {
            a = if self.eat("!") {
                Node::Factorial(Box::new(a))
            } else if self.eat("'") {
                Node::Transpose(Box::new(a))
            } else {
                return Ok(a);
            };
        }
    }

    fn access(&mut self) -> Res {
        let mut a = self.primary()?;
        loop {
            if self.eat("[") {
                a = Node::Index(Box::new(a), self.list("]")?);
            } else if self.eat(".") {
                let Tok::Sym(name) = self.next() else {
                    return Err("Nach dem Punkt fehlt der Name des Felds.".into());
                };
                a = Node::Field(Box::new(a), name);
            } else if let Node::Sym(name) = &a
                && *self.peek() == Tok::Op("(")
            {
                let name = name.clone();
                self.next();
                a = Node::Call(name, self.list(")")?);
            } else {
                return Ok(a);
            }
        }
    }

    /// Durch Komma getrennte Argumente bis `close`; ein einzelnes `:` steht für „alle“.
    fn list(&mut self, close: &str) -> Result<Vec<Node>, String> {
        let mut out = vec![];
        if self.eat(close) {
            return Ok(out);
        }
        loop {
            let all = matches!(self.peek(), Tok::Op(":")) && matches!(self.peek_at(1), Tok::Op("," | "]"));
            if all {
                self.next();
                out.push(Node::All);
            } else {
                out.push(self.assignment()?);
            }
            if self.eat(close) {
                return Ok(out);
            }
            self.expect(",")?;
        }
    }

    fn primary(&mut self) -> Res {
        let start = self.at;
        match self.next() {
            Tok::Num(n) => Ok(Node::Num(n)),
            Tok::Str(s) => Ok(Node::Str(s)),
            Tok::Sym(s) => Ok(Node::Sym(s)),
            Tok::Op("(") => {
                let node = self.assignment()?;
                self.expect(")")?;
                Ok(Node::Group(Box::new(node)))
            }
            // `mod(7, 3)`: Rechenzeichen als Funktion geschrieben.
            Tok::Op(word @ ("mod" | "and" | "or" | "xor")) if self.eat("(") => {
                Ok(Node::Call(word.to_owned(), self.list(")")?))
            }
            Tok::Op("[") => self.matrix(),
            Tok::Op("{") => self.object(),
            _ => {
                self.at = start;
                Err(self.unexpected())
            }
        }
    }

    /// `[1, 2; 3, 4]`: mit `;` werden die Zeilen zu eigenen Listen.
    fn matrix(&mut self) -> Res {
        let mut rows: Vec<Vec<Node>> = vec![vec![]];
        if self.eat("]") {
            return Ok(Node::Array(vec![]));
        }
        loop {
            let row = rows.len() - 1;
            rows[row].push(self.assignment()?);
            if self.eat(",") {
                continue;
            }
            if self.eat(";") {
                if self.eat("]") {
                    break;
                }
                rows.push(vec![]);
                continue;
            }
            self.expect("]")?;
            break;
        }
        Ok(Node::Array(if rows.len() == 1 { rows.remove(0) } else { rows.into_iter().map(Node::Array).collect() }))
    }

    fn object(&mut self) -> Res {
        let mut out = vec![];
        if self.eat("}") {
            return Ok(Node::Object(out));
        }
        loop {
            let (Tok::Sym(key) | Tok::Str(key)) = self.next() else {
                return Err("In { … } fehlt ein Name vor dem Doppelpunkt.".into());
            };
            self.expect(":")?;
            out.push((key, self.assignment()?));
            if self.eat("}") {
                return Ok(Node::Object(out));
            }
            self.expect(",")?;
        }
    }
}
