//! Werte der Rechnung: Zahlen (reell und komplex), Wahrheitswerte, Texte, Listen/Matrizen, Objekte und
//! Funktionen – samt Ausgabe wie `math.format(x, { precision })`.

use std::fmt::Write as _;
use std::rc::Rc;

use super::parse::Node;

/// Längere Ergebnisse helfen dem Modell nicht mehr.
const MAX_TEXT: usize = 6000;

/// Zahl mit Imaginärteil (0 = reell).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Zahl {
    pub re: f64,
    pub im: f64,
}

pub(super) const fn real(re: f64) -> Zahl {
    Zahl { re, im: 0.0 }
}

pub(super) const I: Zahl = Zahl { re: 0.0, im: 1.0 };

impl std::ops::Add for Zahl {
    type Output = Zahl;
    fn add(self, o: Zahl) -> Zahl {
        Zahl { re: self.re + o.re, im: self.im + o.im }
    }
}

impl std::ops::Sub for Zahl {
    type Output = Zahl;
    fn sub(self, o: Zahl) -> Zahl {
        Zahl { re: self.re - o.re, im: self.im - o.im }
    }
}

impl std::ops::Neg for Zahl {
    type Output = Zahl;
    fn neg(self) -> Zahl {
        // -0.0 im Imaginärteil kippte sonst Wurzel und Logarithmus auf den anderen Zweig.
        Zahl { re: -self.re, im: if self.im == 0.0 { 0.0 } else { -self.im } }
    }
}

impl std::ops::Mul for Zahl {
    type Output = Zahl;
    fn mul(self, o: Zahl) -> Zahl {
        if self.is_real() && o.is_real() {
            return real(self.re * o.re);
        }
        Zahl { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re }
    }
}

impl std::ops::Div for Zahl {
    type Output = Zahl;
    fn div(self, o: Zahl) -> Zahl {
        if o.is_real() {
            return Zahl { re: self.re / o.re, im: if self.is_real() { 0.0 } else { self.im / o.re } };
        }
        let n = o.re * o.re + o.im * o.im;
        Zahl { re: (self.re * o.re + self.im * o.im) / n, im: (self.im * o.re - self.re * o.im) / n }
    }
}

impl Zahl {
    pub fn is_real(self) -> bool {
        self.im == 0.0
    }

    pub fn abs(self) -> f64 {
        if self.is_real() { self.re.abs() } else { self.re.hypot(self.im) }
    }

    pub fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }

    fn polar(r: f64, phi: f64) -> Zahl {
        Zahl { re: r * phi.cos(), im: r * phi.sin() }
    }

    pub fn exp(self) -> Zahl {
        if self.is_real() { real(self.re.exp()) } else { Zahl::polar(self.re.exp(), self.im) }
    }

    pub fn ln(self) -> Zahl {
        if self.is_real() && (self.re >= 0.0 || self.re.is_nan()) { real(self.re.ln()) } else { Zahl { re: self.abs().ln(), im: self.arg() } }
    }

    pub fn sqrt(self) -> Zahl {
        if self.is_real() {
            return if self.re < 0.0 { Zahl { re: 0.0, im: (-self.re).sqrt() } } else { real(self.re.sqrt()) };
        }
        let r = self.abs();
        Zahl { re: ((r + self.re) / 2.0).max(0.0).sqrt(), im: ((r - self.re) / 2.0).max(0.0).sqrt().copysign(self.im) }
    }

    pub fn pow(self, e: Zahl) -> Zahl {
        if self.is_real() && e.is_real() && (self.re >= 0.0 || e.re.fract() == 0.0 || self.re.is_nan()) {
            return real(self.re.powf(e.re));
        }
        if self.abs() == 0.0 {
            return real(if e.abs() == 0.0 { 1.0 } else { 0.0 });
        }
        // Kleine ganze Exponenten genau (i^2 = -1 ohne Rundungsrest).
        if e.is_real() && e.re.fract() == 0.0 && e.re.abs() <= 64.0 {
            let mut out = real(1.0);
            for _ in 0..e.re.abs() as u32 {
                out = out * self;
            }
            return if e.re < 0.0 { real(1.0) / out } else { out };
        }
        (e * self.ln()).exp()
    }

    pub fn sin(self) -> Zahl {
        let (a, b) = (self.re, self.im);
        if self.is_real() { real(a.sin()) } else { Zahl { re: a.sin() * b.cosh(), im: a.cos() * b.sinh() } }
    }

    pub fn cos(self) -> Zahl {
        let (a, b) = (self.re, self.im);
        if self.is_real() { real(a.cos()) } else { Zahl { re: a.cos() * b.cosh(), im: -a.sin() * b.sinh() } }
    }

    pub fn tan(self) -> Zahl {
        if self.is_real() { real(self.re.tan()) } else { self.sin() / self.cos() }
    }

    pub fn sinh(self) -> Zahl {
        if self.is_real() { real(self.re.sinh()) } else { (self.exp() - (-self).exp()) / real(2.0) }
    }

    pub fn cosh(self) -> Zahl {
        if self.is_real() { real(self.re.cosh()) } else { (self.exp() + (-self).exp()) / real(2.0) }
    }

    pub fn tanh(self) -> Zahl {
        if self.is_real() { real(self.re.tanh()) } else { self.sinh() / self.cosh() }
    }

    pub fn asin(self) -> Zahl {
        if self.is_real() && (self.re.abs() <= 1.0 || self.re.is_nan()) {
            return real(self.re.asin());
        }
        -I * (I * self + (real(1.0) - self * self).sqrt()).ln()
    }

    pub fn acos(self) -> Zahl {
        if self.is_real() && (self.re.abs() <= 1.0 || self.re.is_nan()) {
            return real(self.re.acos());
        }
        real(std::f64::consts::FRAC_PI_2) - self.asin()
    }

    pub fn atan(self) -> Zahl {
        if self.is_real() {
            return real(self.re.atan());
        }
        let (one, two) = (real(1.0), real(2.0));
        I / two * ((one - I * self).ln() - (one + I * self).ln())
    }

    pub fn asinh(self) -> Zahl {
        if self.is_real() { real(self.re.asinh()) } else { (self + (self * self + real(1.0)).sqrt()).ln() }
    }

    pub fn acosh(self) -> Zahl {
        if self.is_real() && (self.re >= 1.0 || self.re.is_nan()) {
            return real(self.re.acosh());
        }
        (self + (self + real(1.0)).sqrt() * (self - real(1.0)).sqrt()).ln()
    }

    pub fn atanh(self) -> Zahl {
        if self.is_real() && (self.re.abs() <= 1.0 || self.re.is_nan()) {
            return real(self.re.atanh());
        }
        let one = real(1.0);
        ((one + self).ln() - (one - self).ln()) / real(2.0)
    }

    fn write(self, out: &mut String, digits: usize) {
        if self.is_real() {
            return write_real(out, self.re, digits);
        }
        // Reste unterhalb der Anzeigegenauigkeit weglassen.
        let eps = 10f64.powi(-(digits as i32));
        if (self.im / self.re).abs() < eps {
            return write_real(out, self.re, digits);
        }
        let imag = |out: &mut String, v: f64| {
            if v != 1.0 {
                write_real(out, v, digits);
            }
            out.push('i');
        };
        if (self.re / self.im).abs() < eps {
            if self.im < 0.0 {
                out.push('-');
            }
            return imag(out, self.im.abs());
        }
        write_real(out, self.re, digits);
        out.push_str(if self.im < 0.0 { " - " } else { " + " });
        imag(out, self.im.abs());
    }
}

/// Wie `math.format` mit `precision`: ab 10^5 und unter 10^-3 mit Zehnerpotenz.
fn write_real(out: &mut String, x: f64, digits: usize) {
    if x.is_nan() {
        return out.push_str("NaN");
    }
    if x.is_infinite() {
        return out.push_str(if x < 0.0 { "-Infinity" } else { "Infinity" });
    }
    let sci = format!("{x:.*e}", digits.max(1) - 1);
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let mantissa = if mantissa.contains('.') { mantissa.trim_end_matches('0').trim_end_matches('.') } else { mantissa };
    if x == 0.0 {
        out.push('0');
    } else if (-3..5).contains(&exp) {
        // Der gerundete Wert hat höchstens `digits` Stellen; Rust schreibt ihn kürzestmöglich aus.
        let rounded: f64 = sci.parse().unwrap_or(x);
        let _ = write!(out, "{rounded}");
    } else {
        let _ = write!(out, "{mantissa}e{exp:+}");
    }
}

/// Eigene Funktion `f(x) = …`.
#[derive(Debug, PartialEq)]
pub(super) struct Funktion {
    pub name: String,
    pub params: Vec<String>,
    pub body: Node,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Wert {
    Zahl(Zahl),
    Wahr(bool),
    Text(Rc<str>),
    Liste(Rc<Vec<Wert>>),
    Objekt(Rc<Vec<(String, Wert)>>),
    Eigene(Rc<Funktion>),
    /// Eingebaute Funktion als Wert (`map([1, 4], sqrt)`).
    Eingebaut(Rc<str>),
    Nichts,
}

impl From<f64> for Wert {
    fn from(x: f64) -> Wert {
        Wert::Zahl(real(x))
    }
}

impl From<Zahl> for Wert {
    fn from(z: Zahl) -> Wert {
        Wert::Zahl(z)
    }
}

impl From<Vec<Wert>> for Wert {
    fn from(v: Vec<Wert>) -> Wert {
        Wert::Liste(Rc::new(v))
    }
}

impl Wert {
    pub fn zahl(&self) -> Result<Zahl, String> {
        match self {
            Wert::Zahl(z) => Ok(*z),
            Wert::Wahr(b) => Ok(real(f64::from(u8::from(*b)))),
            other => Err(format!("Zahl erwartet, nicht {}.", other.format(12))),
        }
    }

    pub fn reell(&self) -> Result<f64, String> {
        let z = self.zahl()?;
        if z.is_real() { Ok(z.re) } else { Err("Hier geht nur eine reelle Zahl.".into()) }
    }

    pub fn wahr(&self) -> Result<bool, String> {
        match self {
            Wert::Wahr(b) => Ok(*b),
            other => Ok(other.zahl()?.abs() != 0.0),
        }
    }

    pub fn liste(&self) -> Option<&[Wert]> {
        if let Wert::Liste(l) = self { Some(l) } else { None }
    }

    /// Anzahl der Werte darin, gezählt höchstens bis `limit` (`a = [a, a]` wächst sonst ins Unendliche).
    pub fn groesse(&self, limit: usize) -> usize {
        let mut n = 1;
        let mut add = |v: &Wert| {
            if n < limit {
                n += v.groesse(limit - n);
            }
        };
        match self {
            Wert::Liste(l) => l.iter().for_each(&mut add),
            Wert::Objekt(o) => o.iter().for_each(|(_, v)| add(v)),
            _ => {}
        }
        n
    }

    pub fn format(&self, digits: usize) -> String {
        let mut out = String::new();
        self.write(&mut out, digits);
        if let Some((cut, _)) = out.char_indices().nth(MAX_TEXT) {
            out.truncate(cut);
            out.push_str(" … (gekürzt)");
        }
        out
    }

    fn write(&self, out: &mut String, digits: usize) {
        if out.len() > MAX_TEXT {
            return;
        }
        match self {
            Wert::Zahl(z) => z.write(out, digits),
            Wert::Wahr(b) => out.push_str(if *b { "true" } else { "false" }),
            Wert::Text(t) => {
                let _ = write!(out, "\"{t}\"");
            }
            Wert::Liste(l) => {
                out.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    v.write(out, digits);
                }
                out.push(']');
            }
            Wert::Objekt(o) => {
                out.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    let _ = write!(out, "{}\"{k}\": ", if i > 0 { ", " } else { "" });
                    v.write(out, digits);
                }
                out.push('}');
            }
            Wert::Eigene(f) => {
                let _ = write!(out, "{}({})", f.name, f.params.join(", "));
            }
            Wert::Eingebaut(n) => out.push_str(n),
            Wert::Nichts => out.push_str("null"),
        }
    }
}
