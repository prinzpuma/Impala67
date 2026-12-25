//! Eingebaute Funktionen (Namen wie in math.js). Funktionen einer Zahl wirken auf Listen elementweise.

use super::auswerten::{MAX_STEPS, Rechner, Res, gleich};
use super::matrix;
use super::parse::Op;
use super::zahl::{Wert, Zahl, real};

/// Alle Namen; die Meldung bei einer unbekannten Funktion zählt sie auf.
pub(super) const NAMEN: [&str; 87] = [
    "abs", "acos", "acosh", "and", "arg", "asin", "asinh", "atan", "atan2", "atanh", "cbrt", "ceil", "combinations", "conj",
    "cos", "cosh", "cot", "count", "cross", "csc", "cube", "cumsum", "det", "diag", "diff", "divide", "dot", "erf",
    "exp", "expm1", "factorial", "filter", "fix", "floor", "gamma", "gcd", "hypot", "identity", "im", "integrate",
    "inv", "isPrime", "lcm", "ln", "log", "log10", "log1p", "log2", "lusolve", "mad", "map", "max", "mean", "median",
    "min", "mod", "multiply", "norm", "nthRoot", "number", "ones", "or", "permutations", "pow", "prod", "quantileSeq",
    "range", "re", "round", "sec", "sign", "sin", "sinh", "size", "sort", "sqrt", "square", "std", "subtract", "sum",
    "tan", "tanh", "trace", "transpose", "variance", "xor", "zeros",
];
/// Weitere Schreibweisen derselben Funktionen.
const GLEICHBEDEUTEND: [(&str, &str); 10] = [
    ("add", "sum"),
    ("arccos", "acos"),
    ("arcsin", "asin"),
    ("arctan", "atan"),
    ("avg", "mean"),
    ("binomial", "combinations"),
    ("length", "count"),
    ("lg", "log10"),
    ("nCr", "combinations"),
    ("var", "variance"),
];

fn eigentlich(name: &str) -> &str {
    GLEICHBEDEUTEND.iter().find(|(n, _)| *n == name).map_or(name, |(_, n)| n)
}

pub(super) fn gibt_es(name: &str) -> bool {
    NAMEN.contains(&eigentlich(name))
}

/// Funktionen einer Zahl.
fn einfach(name: &str) -> Option<fn(Zahl) -> Res> {
    fn teile(z: Zahl, f: fn(f64) -> f64) -> Res {
        Ok(Zahl { re: f(z.re), im: f(z.im) }.into())
    }
    Some(match name {
        "abs" => |z| Ok(z.abs().into()),
        "arg" => |z| Ok(z.arg().into()),
        "re" => |z| Ok(z.re.into()),
        "im" => |z| Ok(z.im.into()),
        "conj" => |z| Ok(Zahl { re: z.re, im: if z.is_real() { 0.0 } else { -z.im } }.into()),
        "sqrt" => |z| Ok(z.sqrt().into()),
        "cbrt" => |z| Ok(if z.is_real() { z.re.cbrt().into() } else { z.pow(real(1.0 / 3.0)).into() }),
        "square" => |z| Ok((z * z).into()),
        "cube" => |z| Ok((z * z * z).into()),
        "exp" => |z| Ok(z.exp().into()),
        "expm1" => |z| Ok(if z.is_real() { z.re.exp_m1().into() } else { (z.exp() - real(1.0)).into() }),
        "ln" => |z| Ok(z.ln().into()),
        "log1p" => |z| Ok(if z.is_real() && z.re >= -1.0 { z.re.ln_1p().into() } else { (z + real(1.0)).ln().into() }),
        "log2" => |z| Ok(if z.is_real() && z.re >= 0.0 { z.re.log2().into() } else { (z.ln() / real(std::f64::consts::LN_2)).into() }),
        "log10" => |z| Ok(if z.is_real() && z.re >= 0.0 { z.re.log10().into() } else { (z.ln() / real(std::f64::consts::LN_10)).into() }),
        "sin" => |z| Ok(z.sin().into()),
        "cos" => |z| Ok(z.cos().into()),
        "tan" => |z| Ok(z.tan().into()),
        "cot" => |z| Ok((real(1.0) / z.tan()).into()),
        "sec" => |z| Ok((real(1.0) / z.cos()).into()),
        "csc" => |z| Ok((real(1.0) / z.sin()).into()),
        "asin" => |z| Ok(z.asin().into()),
        "acos" => |z| Ok(z.acos().into()),
        "atan" => |z| Ok(z.atan().into()),
        "sinh" => |z| Ok(z.sinh().into()),
        "cosh" => |z| Ok(z.cosh().into()),
        "tanh" => |z| Ok(z.tanh().into()),
        "asinh" => |z| Ok(z.asinh().into()),
        "acosh" => |z| Ok(z.acosh().into()),
        "atanh" => |z| Ok(z.atanh().into()),
        "ceil" => |z| teile(z, |x| glatt(x).unwrap_or_else(|| x.ceil())),
        "floor" => |z| teile(z, |x| glatt(x).unwrap_or_else(|| x.floor())),
        "fix" => |z| teile(z, f64::trunc),
        "sign" => |z| Ok(if z.abs() == 0.0 { 0.0.into() } else if z.is_real() { z.re.signum().into() } else { (z / real(z.abs())).into() }),
        "number" => |z| Ok(z.into()),
        "erf" => |z| Ok(erf(z.reell()?).into()),
        "gamma" => |z| Ok(gamma(z.reell()?).into()),
        "factorial" => fakultaet,
        "isPrime" => |z| Ok(Wert::Wahr(prim(z.reell()?)?)),
        _ => return None,
    })
}

impl Zahl {
    fn reell(self) -> Result<f64, String> {
        Wert::Zahl(self).reell()
    }
}

/// Fast ganze Zahl (Rundungsrest) → diese Zahl: `floor(0.1 * 3 * 10)` ist 3.
fn glatt(x: f64) -> Option<f64> {
    gleich(real(x), real(x.round())).then(|| x.round())
}

fn prim(x: f64) -> Result<bool, String> {
    if x.fract() != 0.0 || x > 1e13 {
        return Err("isPrime: ganze Zahl bis 10^13 erwartet.".into());
    }
    if x < 4.0 {
        return Ok(x >= 2.0);
    }
    let n = x as u64;
    Ok(!n.is_multiple_of(2) && (3..).step_by(2).take_while(|d| d * d <= n).all(|d| !n.is_multiple_of(d)))
}

/// Lanczos-Näherung.
fn gamma(x: f64) -> f64 {
    const G: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x.fract() == 0.0 {
        if x <= 0.0 {
            return if x == 0.0 { f64::INFINITY } else { f64::NAN };
        }
        return if x > 171.0 { f64::INFINITY } else { (1..x as u32).map(f64::from).product() };
    }
    if x < 0.5 {
        return std::f64::consts::PI / ((std::f64::consts::PI * x).sin() * gamma(1.0 - x));
    }
    let x = x - 1.0;
    let t = x + 7.5;
    let sum = G.iter().enumerate().skip(1).fold(G[0], |s, (k, g)| s + g / (x + k as f64));
    std::f64::consts::TAU.sqrt() * t.powf(x + 0.5) * (-t).exp() * sum
}

pub(super) fn fakultaet(z: Zahl) -> Res {
    let x = z.reell()?;
    if x < 0.0 { Err("Fakultät nur von Zahlen ab 0.".into()) } else { Ok(gamma(x + 1.0).into()) }
}

/// Reihe für kleine, Kettenbruch für große Argumente (volle Genauigkeit).
fn erf(x: f64) -> f64 {
    let a = x.abs();
    if a.is_nan() {
        return x;
    }
    let value = if a < 3.0 {
        let (mut term, mut sum) = (a, a);
        for k in 1..120 {
            term *= -a * a / f64::from(k);
            sum += term / f64::from(2 * k + 1);
        }
        sum * std::f64::consts::FRAC_2_SQRT_PI
    } else if a > 6.0 {
        1.0
    } else {
        let tail = (1..=60).rev().fold(a, |acc, k| a + f64::from(k) / 2.0 / acc);
        1.0 - (-a * a).exp() / (tail * std::f64::consts::PI.sqrt())
    };
    value.copysign(x)
}

/// `a mod b` mit dem Vorzeichen des Teilers (wie math.js).
pub(super) fn rest(a: Zahl, b: Zahl) -> Res {
    let (a, b) = (a.reell()?, b.reell()?);
    Ok(if b == 0.0 { a } else { a - b * glatt(a / b).unwrap_or_else(|| (a / b).floor()) }.into())
}

fn flach(args: &[Wert], out: &mut Vec<Wert>) {
    for a in args {
        match a {
            Wert::Liste(l) => flach(l, out),
            v => out.push(v.clone()),
        }
    }
}

fn zahlen(args: &[Wert]) -> Result<Vec<Zahl>, String> {
    let mut out = vec![];
    flach(args, &mut out);
    out.iter().map(Wert::zahl).collect()
}

fn reelle(args: &[Wert]) -> Result<Vec<f64>, String> {
    let list = zahlen(args)?.into_iter().map(Zahl::reell).collect::<Result<Vec<_>, _>>()?;
    if list.is_empty() { Err("Die Liste ist leer.".into()) } else { Ok(list) }
}

fn mittel(list: &[f64]) -> f64 {
    list.iter().sum::<f64>() / list.len() as f64
}

/// Quantil `p` einer sortierten Liste, linear zwischen den Nachbarn.
fn quantil(sorted: &[f64], p: f64) -> f64 {
    let at = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let (lo, hi) = (sorted[at.floor() as usize], sorted[at.ceil() as usize]);
    lo + (hi - lo) * at.fract()
}

fn sortiert(mut list: Vec<f64>) -> Vec<f64> {
    list.sort_unstable_by(f64::total_cmp);
    list
}

/// Summe quadratischer Abweichungen; `art` wie in math.js (Standard: durch n − 1).
fn varianz(list: &[f64], art: &str) -> Result<f64, String> {
    let n = list.len() as f64;
    let m = mittel(list);
    let sum: f64 = list.iter().map(|x| (x - m) * (x - m)).sum();
    Ok(match art {
        "unbiased" if list.len() == 1 => 0.0,
        "unbiased" => sum / (n - 1.0),
        "uncorrected" => sum / n,
        "biased" => sum / (n + 1.0),
        _ => return Err(format!("Unbekannte Normierung „{art}“ (unbiased, uncorrected, biased).")),
    })
}

fn ganzzahl(v: &Wert, name: &str) -> Result<f64, String> {
    let x = v.reell()?;
    if x.fract() == 0.0 && x >= 0.0 { Ok(x) } else { Err(format!("{name}: ganze Zahl ab 0 erwartet.")) }
}

/// `n · (n−1) · … ` mit `k` Faktoren, geteilt durch `k!`, wenn `auswahl`.
fn auswahlen(r: &mut Rechner, n: f64, k: f64, auswahl: bool) -> Result<f64, String> {
    if k > n {
        return Err("Es lassen sich nicht mehr Elemente auswählen, als es gibt.".into());
    }
    let k = if auswahl { k.min(n - k) } else { k };
    let mut out = 1.0f64;
    for i in 0..k.min(1e6) as u64 {
        r.aufwand(1)?;
        out *= n - i as f64;
        if auswahl {
            out /= i as f64 + 1.0;
        }
        if out.is_infinite() {
            break;
        }
    }
    Ok(if out < 9e15 { out.round() } else { out })
}

fn ggt(mut a: f64, mut b: f64) -> f64 {
    while b != 0.0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}

fn runde(x: f64, n: f64) -> f64 {
    let f = 10f64.powi(n as i32);
    let scaled = x * f;
    // 1.005 · 100 ist als Gleitkommazahl 100.4999…: fast genau die Mitte rundet auf.
    if scaled.is_finite() { glatt(scaled * 2.0).map_or(scaled, |twice| twice / 2.0).round() / f } else { x }
}

/// Zusammenfassung über alle Zahlen: `sum`, `mean`, `max` …
fn zusammen(name: &str, args: &[Wert]) -> Option<Res> {
    let num = |f: &dyn Fn(&[f64]) -> f64| Some(reelle(args).map(|l| f(&l).into()));
    match name {
        "sum" => Some(zahlen(args).map(|l| l.into_iter().fold(real(0.0), |a, b| a + b).into())),
        "prod" => Some(zahlen(args).map(|l| l.into_iter().fold(real(1.0), |a, b| a * b).into())),
        "mean" => num(&mittel),
        "max" => num(&|l| l.iter().copied().fold(f64::NEG_INFINITY, |a, b| if b.is_nan() || b > a { b } else { a })),
        "min" => num(&|l| l.iter().copied().fold(f64::INFINITY, |a, b| if b.is_nan() || b < a { b } else { a })),
        "median" => num(&|l| quantil(&sortiert(l.to_vec()), 0.5)),
        "mad" => num(&|l| {
            let m = quantil(&sortiert(l.to_vec()), 0.5);
            quantil(&sortiert(l.iter().map(|x| (x - m).abs()).collect()), 0.5)
        }),
        _ => None,
    }
}

/// `sum(A, 1)` u. Ä.: über die Spalten (1) oder Zeilen (2) einer Matrix.
fn entlang(name: &str, a: &Wert, dim: &Wert) -> Res {
    let a = if dim.reell()? == 1.0 { matrix::transponiert(a) } else { a.clone() };
    let rows = a.liste().unwrap_or_default();
    Ok(rows.iter().map(|row| zusammen(name, std::slice::from_ref(row)).unwrap_or(Ok(Wert::Nichts))).collect::<Result<Vec<_>, _>>()?.into())
}

pub(super) fn rufe(r: &mut Rechner, name: &str, args: &[Wert]) -> Res {
    let name = eigentlich(name);
    r.aufwand(args.iter().map(|a| a.groesse(MAX_STEPS)).sum())?;
    if let ([one], Some(f)) = (args, einfach(name)) {
        return r.je_zahl(one, &f);
    }
    if let [a, dim @ Wert::Zahl(_)] = args
        && matrix::ist_matrix(a)
        && matches!(name, "sum" | "prod" | "mean" | "max" | "min" | "median")
    {
        return entlang(name, a, dim);
    }
    if !args.is_empty()
        && let Some(out) = zusammen(name, args)
    {
        return out;
    }
    match (name, args) {
        ("log", [x]) => r.je_zahl(x, &|z| Ok(z.ln().into())),
        ("log", [x, base]) => r.je_paar(x, base, &|x, b| {
            // Zweier- und Zehnerlogarithmus genau: log(8, 2) = 3.
            let exact = x.is_real() && x.re > 0.0 && b.is_real();
            Ok(if exact && b.re == 2.0 {
                x.re.log2().into()
            } else if exact && b.re == 10.0 {
                x.re.log10().into()
            } else {
                (x.ln() / b.ln()).into()
            })
        }),
        ("nthRoot", [x]) => r.je_zahl(x, &|z| Ok(z.sqrt().into())),
        ("nthRoot", [x, n]) => r.je_paar(x, n, &|x, n| {
            let (x, n) = (x.reell()?, n.reell()?);
            if x < 0.0 && n.rem_euclid(2.0) != 1.0 {
                return Err("nthRoot: Gerade Wurzel aus einer negativen Zahl.".into());
            }
            let root = x.abs().powf(1.0 / n);
            Ok(glatt(root).unwrap_or(root).copysign(x).into())
        }),
        ("round" | "ceil" | "floor" | "fix", [x]) => r.je_zahl(x, &|z| Ok(Zahl { re: runde(z.re, 0.0), im: runde(z.im, 0.0) }.into())),
        ("round", [x, n]) => r.je_paar(x, n, &|x, n| {
            let n = n.reell()?;
            if !(0.0..=15.0).contains(&n) {
                return Err("round: 0 bis 15 Nachkommastellen.".into());
            }
            Ok(Zahl { re: runde(x.re, n), im: runde(x.im, n) }.into())
        }),
        ("atan2", [y, x]) => r.je_paar(y, x, &|y, x| Ok(y.reell()?.atan2(x.reell()?).into())),
        ("and", [a, b]) => r.binaer(Op::And, a, b),
        ("or", [a, b]) => r.binaer(Op::Or, a, b),
        ("xor", [a, b]) => r.binaer(Op::Xor, a, b),
        ("mod", [a, b]) => r.je_paar(a, b, &rest),
        ("pow", [a, b]) => r.binaer(Op::Pow, a, b),
        ("multiply", [a, b]) => r.binaer(Op::Mul, a, b),
        ("divide", [a, b]) => r.binaer(Op::Div, a, b),
        ("subtract", [a, b]) => r.binaer(Op::Sub, a, b),
        ("hypot", _) => Ok(zahlen(args)?.iter().map(|z| z.abs() * z.abs()).sum::<f64>().sqrt().into()),
        ("gcd", [_, ..]) => Ok(reelle(args)?.into_iter().fold(0.0, ggt).into()),
        ("lcm", [_, ..]) => {
            Ok(reelle(args)?.into_iter().fold(1.0, |a, b| if b == 0.0 { 0.0 } else { (a * b).abs() / ggt(a, b) }).into())
        }
        ("combinations", [n, k]) => {
            Ok(auswahlen(r, ganzzahl(n, name)?, ganzzahl(k, name)?, true)?.into())
        }
        ("permutations", [n]) => fakultaet(n.zahl()?),
        ("permutations", [n, k]) => Ok(auswahlen(r, ganzzahl(n, name)?, ganzzahl(k, name)?, false)?.into()),
        ("std" | "variance", [_, ..]) => {
            let (list, art) = match args {
                [list @ .., Wert::Text(art)] => (list, &**art),
                list => (list, "unbiased"),
            };
            let v = varianz(&reelle(list)?, art)?;
            Ok(if name == "std" { v.sqrt() } else { v }.into())
        }
        ("quantileSeq", [list, p]) => {
            let sorted = sortiert(reelle(std::slice::from_ref(list))?);
            r.je_zahl(p, &|p| Ok(quantil(&sorted, p.reell()?).into()))
        }
        ("sort", [list, ..]) => {
            let mut l = sortiert(reelle(std::slice::from_ref(list))?);
            if matches!(args.get(1), Some(Wert::Text(t)) if &**t == "desc") {
                l.reverse();
            }
            Ok(l.into_iter().map(Wert::from).collect::<Vec<_>>().into())
        }
        ("count", [v]) => {
            let mut all = vec![];
            flach(std::slice::from_ref(v), &mut all);
            Ok((all.len() as f64).into())
        }
        ("cumsum", [v]) => {
            let mut sum = real(0.0);
            Ok(zahlen(std::slice::from_ref(v))?
                .into_iter()
                .map(|z| {
                    sum = sum + z;
                    sum.into()
                })
                .collect::<Vec<Wert>>()
                .into())
        }
        ("diff", [v]) => {
            Ok(zahlen(std::slice::from_ref(v))?.windows(2).map(|w| (w[1] - w[0]).into()).collect::<Vec<Wert>>().into())
        }
        ("range", [a, b, rest @ ..]) => {
            let step = rest.first().filter(|s| matches!(s, Wert::Zahl(_))).map_or(Ok(1.0), Wert::reell)?;
            r.bereich(a.reell()?, b.reell()?, step)
        }
        ("map", [list, f]) => per_element(r, list, f),
        ("filter", [list, f]) => {
            let mut out = vec![];
            for x in list.liste().ok_or("filter: Liste erwartet.")? {
                if r.rufe(f, vec![x.clone()])?.wahr()? {
                    out.push(x.clone());
                }
            }
            Ok(out.into())
        }
        ("size", [v]) => {
            let mut dims = vec![];
            let mut at = v;
            while let Some(l) = at.liste() {
                dims.push((l.len() as f64).into());
                let Some(first) = l.first() else { break };
                at = first;
            }
            Ok(dims.into())
        }
        ("det", [a]) => matrix::determinante(r, a),
        ("inv", [a]) => match a.liste() {
            Some(_) => matrix::invers(r, a),
            None => Ok((real(1.0) / a.zahl()?).into()),
        },
        ("transpose", [a]) => Ok(matrix::transponiert(a)),
        ("lusolve", [a, b]) => matrix::gleichungssystem(r, a, b),
        ("identity" | "ones" | "zeros", _) => {
            let mut dims = reelle(args)?;
            if name == "identity" && dims.len() == 1 {
                dims.push(dims[0]);
            }
            matrix::gefuellt(&dims, |i, j| match name {
                "identity" => f64::from(u8::from(i == j)),
                "ones" => 1.0,
                _ => 0.0,
            })
        }
        ("diag", [a]) if matrix::ist_matrix(a) => Ok(diagonale(a).into()),
        ("diag", [a]) => {
            let list = a.liste().ok_or("diag: Liste oder Matrix erwartet.")?;
            r.aufwand(list.len() * list.len())?;
            let row = |i: usize| -> Vec<Wert> {
                (0..list.len()).map(|j| if i == j { list[i].clone() } else { 0.0.into() }).collect()
            };
            Ok((0..list.len()).map(|i| row(i).into()).collect::<Vec<Wert>>().into())
        }
        ("trace", [a]) => Ok(zahlen(&diagonale(a))?.into_iter().fold(real(0.0), |s, z| s + z).into()),
        ("dot", [a, b]) => {
            let (a, b) = (zahlen(std::slice::from_ref(a))?, zahlen(std::slice::from_ref(b))?);
            if a.len() != b.len() {
                return Err("dot: Die Vektoren sind verschieden lang.".into());
            }
            let conj = |z: Zahl| Zahl { re: z.re, im: if z.is_real() { 0.0 } else { -z.im } };
            Ok(a.into_iter().zip(b).fold(real(0.0), |s, (x, y)| s + conj(x) * y).into())
        }
        ("cross", [a, b]) => {
            let (a, b) = (zahlen(std::slice::from_ref(a))?, zahlen(std::slice::from_ref(b))?);
            let ([a1, a2, a3], [b1, b2, b3]) = (a[..].try_into().map_err(dreier)?, b[..].try_into().map_err(dreier)?);
            Ok([a2 * b3 - a3 * b2, a3 * b1 - a1 * b3, a1 * b2 - a2 * b1].map(Wert::from).to_vec().into())
        }
        ("norm", [a, rest @ ..]) => {
            let list = zahlen(std::slice::from_ref(a))?;
            let p = match rest.first() {
                None => 2.0,
                Some(Wert::Text(t)) if &**t == "fro" => 2.0,
                Some(p) => p.reell()?,
            };
            if matrix::ist_matrix(a) && matches!(rest.first(), None | Some(Wert::Zahl(_))) && !eine_reihe(a) {
                return Err("norm einer Matrix gibt es hier nur als Frobenius-Norm: norm(A, \"fro\").".into());
            }
            Ok(if p.is_infinite() {
                list.iter().map(|z| z.abs()).fold(0.0, f64::max)
            } else {
                list.iter().map(|z| z.abs().powf(p)).sum::<f64>().powf(1.0 / p)
            }
            .into())
        }
        _ if gibt_es(name) => Err(format!("{name}: falsche Zahl oder Art von Argumenten.")),
        _ => Err(format!("Unbekannte Funktion „{name}“.")),
    }
}

fn dreier(_: std::array::TryFromSliceError) -> String {
    "cross: zwei Vektoren mit je drei Einträgen erwartet.".into()
}

/// Matrix mit nur einer Zeile oder Spalte (ein Vektor).
fn eine_reihe(a: &Wert) -> bool {
    a.liste().is_some_and(|l| l.len() == 1 || l.iter().all(|r| r.liste().is_some_and(|r| r.len() == 1)))
}

fn diagonale(a: &Wert) -> Vec<Wert> {
    let rows = a.liste().unwrap_or_default();
    rows.iter().enumerate().filter_map(|(i, r)| r.liste().and_then(|r| r.get(i)).cloned()).collect()
}

fn per_element(r: &mut Rechner, v: &Wert, f: &Wert) -> Res {
    match v.liste() {
        Some(l) => Ok(l.iter().map(|x| per_element(r, x, f)).collect::<Result<Vec<_>, _>>()?.into()),
        None => r.rufe(f, vec![v.clone()]),
    }
}
