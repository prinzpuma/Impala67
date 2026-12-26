//! Wertet den Baum aus. Grenzen: Schritte, Verschachtelung und Listengröße, damit ein Ausdruck des Modells
//! die App weder aufhält noch den Speicher füllt.

use std::collections::HashMap;
use std::rc::Rc;

use super::funktionen;
use super::matrix;
use super::parse::{Node, Op, parse, parse_one};
use super::zahl::{Funktion, I, Wert, Zahl, real};

/// Auswertungsschritte je Aufruf (deutlich unter einer Sekunde).
pub(super) const MAX_STEPS: usize = 3_000_000;
/// Verschachtelung aus Klammern und Funktionsaufrufen.
const MAX_DEPTH: usize = 2000;
/// Einträge einer Liste oder Matrix.
pub(super) const MAX_ITEMS: usize = 100_000;
/// Teilstücke der Simpson-Regel (wie in der PWA).
const SIMPSON: usize = 500;

pub(super) struct Ergebnis {
    pub text: String,
    /// Enthält ein numerisches Integral.
    pub numerisch: bool,
}

pub(super) type Res = Result<Wert, String>;

pub(super) struct Rechner {
    global: HashMap<String, Wert>,
    /// Parameter der gerade laufenden eigenen Funktionen (die innerste zuletzt).
    lokal: Vec<HashMap<String, Wert>>,
    schritte: usize,
    tiefe: usize,
    numerisch: bool,
}

/// Alle Anweisungen ausführen. Gezeigt werden wie in math.js die Zeilen ohne `;` am Ende, sonst die letzte.
pub(super) fn rechne(expr: &str) -> Result<Ergebnis, String> {
    let statements = parse(expr)?;
    let mut r = Rechner { global: HashMap::new(), lokal: vec![], schritte: 0, tiefe: 0, numerisch: false };
    let (mut shown, mut last) = (vec![], None);
    for (node, visible) in &statements {
        let value = r.eval(node)?;
        if *visible {
            shown.push(value.clone());
        }
        last = Some(value);
    }
    let value = match shown.len() {
        0 => last.ok_or("Der Ausdruck ist leer.")?,
        1 => shown.remove(0),
        _ => shown.into(),
    };
    // Simpson ist auf etwa zehn Stellen genau; mehr anzuzeigen täuschte Genauigkeit vor.
    let text = value.format(if r.numerisch { 10 } else { 12 });
    Ok(Ergebnis { text, numerisch: r.numerisch })
}

fn konstante(name: &str) -> Option<Wert> {
    use std::f64::consts as c;
    Some(match name {
        "pi" | "PI" | "π" => c::PI.into(),
        "e" | "E" => c::E.into(),
        "tau" => c::TAU.into(),
        "phi" => ((1.0 + 5.0_f64.sqrt()) / 2.0).into(),
        "i" => I.into(),
        "Infinity" | "infinity" | "inf" | "Inf" => f64::INFINITY.into(),
        "NaN" => f64::NAN.into(),
        "LN2" => c::LN_2.into(),
        "LN10" => c::LN_10.into(),
        "SQRT2" => c::SQRT_2.into(),
        // Einzige Winkeleinheiten: `sin(30 deg)`.
        "deg" | "degree" | "degrees" | "°" => (c::PI / 180.0).into(),
        "rad" | "radian" | "radians" => 1.0.into(),
        "true" => Wert::Wahr(true),
        "false" => Wert::Wahr(false),
        "null" | "undefined" => Wert::Nichts,
        _ => return None,
    })
}

impl Rechner {
    /// Rechenaufwand anmelden (`n` Schritte).
    pub(super) fn aufwand(&mut self, n: usize) -> Result<(), String> {
        self.schritte = self.schritte.saturating_add(n);
        if self.schritte > MAX_STEPS {
            return Err("Die Rechnung ist zu aufwendig.".into());
        }
        Ok(())
    }

    fn name(&self, name: &str) -> Res {
        if let Some(v) = self.lokal.last().and_then(|l| l.get(name)).or_else(|| self.global.get(name)) {
            return Ok(v.clone());
        }
        if let Some(v) = konstante(name) {
            return Ok(v);
        }
        if funktionen::gibt_es(name) {
            return Ok(Wert::Eingebaut(name.into()));
        }
        Err(format!(
            "Unbekannter Name „{name}“. Variablen zuerst zuweisen; Einheiten gibt es hier nicht (Umrechnung als Zahl einsetzen)."
        ))
    }

    fn eval(&mut self, node: &Node) -> Res {
        self.aufwand(1)?;
        self.tiefe += 1;
        if self.tiefe > MAX_DEPTH {
            return Err("Zu tief verschachtelt (Funktion ruft sich endlos selbst auf?).".into());
        }
        let out = self.eval_inner(node);
        self.tiefe -= 1;
        out
    }

    fn eval_inner(&mut self, node: &Node) -> Res {
        Ok(match node {
            Node::Num(n) => (*n).into(),
            Node::Str(s) => Wert::Text(s.as_str().into()),
            Node::Sym(s) => self.name(s)?,
            Node::All => return Err("„:“ gibt es nur in eckigen Klammern hinter einer Matrix.".into()),
            Node::Group(n) => self.eval(n)?,
            Node::Array(items) => self.eval_all(items)?.into(),
            Node::Object(items) => {
                let mut out = Vec::with_capacity(items.len());
                for (k, v) in items {
                    out.push((k.clone(), self.eval(v)?));
                }
                Wert::Objekt(Rc::new(out))
            }
            Node::Neg(n) => {
                let v = self.eval(n)?;
                self.je_zahl(&v, &|z| Ok((-z).into()))?
            }
            Node::Not(n) => Wert::Wahr(!self.eval(n)?.wahr()?),
            Node::Factorial(n) => {
                let v = self.eval(n)?;
                self.je_zahl(&v, &funktionen::fakultaet)?
            }
            Node::Transpose(n) => matrix::transponiert(&self.eval(n)?),
            Node::Percent(n) => {
                let v = self.eval(n)?;
                self.je_zahl(&v, &|z| Ok((z / real(100.0)).into()))?
            }
            Node::Bin(Op::And, a, b) => Wert::Wahr(self.eval(a)?.wahr()? && self.eval(b)?.wahr()?),
            Node::Bin(Op::Or, a, b) => Wert::Wahr(self.eval(a)?.wahr()? || self.eval(b)?.wahr()?),
            Node::Bin(op, a, b) => {
                let (a, b) = (self.eval(a)?, self.eval(b)?);
                self.binaer(*op, &a, &b)?
            }
            Node::Cond(test, yes, no) => {
                if self.eval(test)?.wahr()? {
                    self.eval(yes)?
                } else {
                    self.eval(no)?
                }
            }
            Node::Range(start, step, end) => {
                let start = self.eval(start)?.reell()?;
                let step = step.as_ref().map_or(Ok(1.0), |s| self.eval(s)?.reell())?;
                let end = self.eval(end)?.reell()?;
                self.bereich(start, end, step)?
            }
            Node::Call(name, args) => self.aufruf(name, args)?,
            Node::Index(target, index) => {
                let target = self.eval(target)?;
                if let (Wert::Objekt(_), [Node::Str(key)]) = (&target, index.as_slice()) {
                    return feld(&target, key);
                }
                let mut wanted = Vec::with_capacity(index.len());
                for i in index {
                    wanted.push(if *i == Node::All { None } else { Some(self.eval(i)?) });
                }
                matrix::ausschnitt(&target, &wanted)?
            }
            Node::Field(target, key) => feld(&self.eval(target)?, key)?,
            Node::Assign(name, value) => {
                let value = self.eval(value)?;
                self.setze(name, value.clone());
                value
            }
            Node::Define(name, params, body) => {
                let f = Funktion { name: name.clone(), params: params.clone(), body: (**body).clone() };
                let f = Wert::Eigene(Rc::new(f));
                self.setze(name, f.clone());
                f
            }
        })
    }

    fn setze(&mut self, name: &str, value: Wert) {
        self.lokal.last_mut().unwrap_or(&mut self.global).insert(name.to_owned(), value);
    }

    fn eval_all(&mut self, nodes: &[Node]) -> Result<Vec<Wert>, String> {
        nodes.iter().map(|n| self.eval(n)).collect()
    }

    /// Eigene Funktionen gehen vor eingebauten (`e = 1.6e-19`, `f(x) = …`).
    fn aufruf(&mut self, name: &str, args: &[Node]) -> Res {
        let own = self.lokal.last().and_then(|l| l.get(name)).or_else(|| self.global.get(name)).cloned();
        match own {
            Some(f @ (Wert::Eigene(_) | Wert::Eingebaut(_))) => {
                let args = self.eval_all(args)?;
                self.rufe(&f, args)
            }
            // `a(b + c)` mit einer Zahl a ist ein Produkt mit weggelassenem Malzeichen.
            Some(value) => match args {
                [one] => {
                    let b = self.eval(one)?;
                    self.binaer(Op::Mul, &value, &b)
                }
                _ => Err(format!("„{name}“ ist keine Funktion.")),
            },
            None if name == "integrate" || name == "integral" => self.integral(args),
            None if funktionen::gibt_es(name) => {
                let args = self.eval_all(args)?;
                funktionen::rufe(self, name, &args)
            }
            None => match (konstante(name), args) {
                // `pi(3 + 1)`
                (Some(value), [one]) => {
                    let b = self.eval(one)?;
                    self.binaer(Op::Mul, &value, &b)
                }
                _ => Err(format!("Unbekannte Funktion „{name}“. Verfügbar: {}.", funktionen::NAMEN.join(", "))),
            },
        }
    }

    /// Funktionswert mit fertigen Argumenten aufrufen (auch aus `map` und `filter`).
    pub(super) fn rufe(&mut self, f: &Wert, args: Vec<Wert>) -> Res {
        match f {
            Wert::Eingebaut(name) => funktionen::rufe(self, name, &args),
            Wert::Eigene(f) => {
                if args.len() != f.params.len() {
                    return Err(format!("{} erwartet {} Argument(e), nicht {}.", f.name, f.params.len(), args.len()));
                }
                self.lokal.push(f.params.iter().cloned().zip(args).collect());
                let out = self.eval(&f.body);
                self.lokal.pop();
                out
            }
            other => Err(format!("{} ist keine Funktion.", other.format(12))),
        }
    }

    /// Liste von `start` bis einschließlich `end`.
    pub(super) fn bereich(&mut self, start: f64, end: f64, step: f64) -> Res {
        let n = ((end - start) / step + 1e-10).floor() + 1.0;
        if step == 0.0 || !n.is_finite() {
            return Err("Der Bereich hat kein Ende.".into());
        }
        if n > MAX_ITEMS as f64 {
            return Err("Der Bereich hat zu viele Werte.".into());
        }
        let n = n.max(0.0) as usize;
        self.aufwand(n)?;
        Ok((0..n).map(|k| (start + k as f64 * step).into()).collect::<Vec<Wert>>().into())
    }

    /// Auf jede Zahl anwenden (Listen elementweise).
    pub(super) fn je_zahl(&mut self, v: &Wert, f: &dyn Fn(Zahl) -> Res) -> Res {
        self.aufwand(1)?;
        match v {
            Wert::Liste(l) => Ok(l.iter().map(|x| self.je_zahl(x, f)).collect::<Result<Vec<_>, _>>()?.into()),
            v => f(v.zahl()?),
        }
    }

    /// Elementweise; eine Zahl gilt für jedes Element der anderen Seite, eine Zeile für jede Zeile.
    pub(super) fn je_paar(&mut self, a: &Wert, b: &Wert, f: &dyn Fn(Zahl, Zahl) -> Res) -> Res {
        self.aufwand(1)?;
        let pairs = |this: &mut Self, x: &[Wert], y: &[Wert]| -> Res {
            if x.len() != y.len() {
                return Err(format!("Die Größen passen nicht zusammen ({} und {}).", x.len(), y.len()));
            }
            Ok(x.iter().zip(y).map(|(x, y)| this.je_paar(x, y, f)).collect::<Result<Vec<_>, _>>()?.into())
        };
        match (a.liste(), b.liste()) {
            (Some(x), Some(y)) if matrix::ist_matrix(a) == matrix::ist_matrix(b) => pairs(self, x, y),
            (Some(x), _) if matrix::ist_matrix(a) || b.liste().is_none() => {
                Ok(x.iter().map(|x| self.je_paar(x, b, f)).collect::<Result<Vec<_>, _>>()?.into())
            }
            (_, Some(y)) => Ok(y.iter().map(|y| self.je_paar(a, y, f)).collect::<Result<Vec<_>, _>>()?.into()),
            _ => f(a.zahl()?, b.zahl()?),
        }
    }

    pub(super) fn binaer(&mut self, op: Op, a: &Wert, b: &Wert) -> Res {
        let bool_of = |b: bool| Ok(Wert::Wahr(b));
        match op {
            Op::Add => self.je_paar(a, b, &|x, y| Ok((x + y).into())),
            Op::Sub => self.je_paar(a, b, &|x, y| Ok((x - y).into())),
            Op::DotMul => self.je_paar(a, b, &|x, y| Ok((x * y).into())),
            Op::DotDiv => self.je_paar(a, b, &|x, y| Ok((x / y).into())),
            Op::DotPow => self.je_paar(a, b, &|x, y| Ok(x.pow(y).into())),
            Op::Mod => self.je_paar(a, b, &funktionen::rest),
            Op::Mul => match (a.liste(), b.liste()) {
                (Some(_), Some(_)) => matrix::mal(self, a, b),
                _ => self.binaer(Op::DotMul, a, b),
            },
            Op::Div => match b.liste() {
                Some(_) => {
                    let inv = matrix::invers(self, b)?;
                    self.binaer(Op::Mul, a, &inv)
                }
                None => self.binaer(Op::DotDiv, a, b),
            },
            Op::Pow => match a.liste() {
                Some(_) => matrix::hoch(self, a, b.reell()?),
                None => self.binaer(Op::DotPow, a, b),
            },
            Op::Eq | Op::Ne => {
                if let (Wert::Text(x), Wert::Text(y)) = (a, b) {
                    return bool_of((x == y) == (op == Op::Eq));
                }
                if matches!(a, Wert::Nichts) || matches!(b, Wert::Nichts) {
                    return bool_of((a == b) == (op == Op::Eq));
                }
                self.je_paar(a, b, &|x, y| Ok(Wert::Wahr(gleich(x, y) == (op == Op::Eq))))
            }
            Op::Lt | Op::Gt | Op::Le | Op::Ge => self.je_paar(a, b, &|x, y| {
                if !x.is_real() || !y.is_real() {
                    return Err("Komplexe Zahlen lassen sich nicht der Größe nach vergleichen.".into());
                }
                let same = gleich(x, y);
                Ok(Wert::Wahr(match op {
                    Op::Lt => x.re < y.re && !same,
                    Op::Gt => x.re > y.re && !same,
                    Op::Le => x.re < y.re || same,
                    _ => x.re > y.re || same,
                }))
            }),
            Op::And => bool_of(a.wahr()? && b.wahr()?),
            Op::Or => bool_of(a.wahr()? || b.wahr()?),
            Op::Xor => bool_of(a.wahr()? != b.wahr()?),
        }
    }

    /// `integrate("f(x)", "x", a, b)`: Simpson-Regel. Anders als in math.js-Ausdrücken üblich darf der
    /// Integrand auch ohne Anführungszeichen stehen; Variablen der Rechnung gelten darin.
    fn integral(&mut self, args: &[Node]) -> Res {
        let [f, var, lo, hi] = args else {
            return Err("integrate braucht vier Angaben: integrate(\"f(x)\", \"x\", a, b).".into());
        };
        let f = if let Node::Str(s) = f { parse_one(s)? } else { f.clone() };
        let (Node::Str(var) | Node::Sym(var)) = var else {
            return Err("integrate: Die zweite Angabe ist der Name der Variablen, z. B. \"x\".".into());
        };
        let (lo, hi) = (self.eval(lo)?.reell()?, self.eval(hi)?.reell()?);
        if !lo.is_finite() || !hi.is_finite() {
            return Err("integrate: Die Grenzen müssen endliche Zahlen sein.".into());
        }
        self.numerisch = true;
        let h = (hi - lo) / SIMPSON as f64;
        let mut sum = real(0.0);
        let mut scope = self.lokal.last().cloned().unwrap_or_default();
        for k in 0..=SIMPSON {
            let x = if k == SIMPSON { hi } else { lo + k as f64 * h };
            scope.insert(var.trim().to_owned(), x.into());
            self.lokal.push(scope);
            let y = self.eval(&f);
            scope = self.lokal.pop().unwrap_or_default();
            let weight = if k == 0 || k == SIMPSON { 1.0 } else if k % 2 == 1 { 4.0 } else { 2.0 };
            sum = sum + y?.zahl()? * real(weight);
        }
        Ok((sum * real(h / 3.0)).into())
    }
}

fn feld(target: &Wert, key: &str) -> Res {
    match target {
        Wert::Objekt(o) => o
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| format!("Das Objekt hat kein Feld „{key}“.")),
        _ => Err(format!("„.{key}“ geht nur bei Objekten.")),
    }
}

/// Gleichheit mit der Toleranz von math.js (Rundungsreste zählen nicht).
pub(super) fn gleich(a: Zahl, b: Zahl) -> bool {
    let near = |x: f64, y: f64| x == y || (x - y).abs() <= (1e-12 * x.abs().max(y.abs())).max(1e-15);
    near(a.re, b.re) && near(a.im, b.im)
}
