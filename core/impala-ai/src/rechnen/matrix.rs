//! Listen und Matrizen (Liste von Zeilen): Produkt, Inverse, Determinante, Gleichungssystem, Ausschnitt.

use super::auswerten::{MAX_ITEMS, Rechner, Res};
use super::zahl::{Wert, Zahl, real};

type Zeilen = Vec<Vec<Zahl>>;

pub(super) fn ist_matrix(v: &Wert) -> bool {
    v.liste().is_some_and(|l| l.first().is_some_and(|z| z.liste().is_some()))
}

/// Matrix als Zeilen; eine einfache Liste wird zur Spalte.
fn zeilen(v: &Wert) -> Result<Zeilen, String> {
    let list = v.liste().ok_or("Matrix erwartet.")?;
    let rows: Zeilen = list
        .iter()
        .map(|row| match row.liste() {
            Some(cells) => cells.iter().map(Wert::zahl).collect(),
            None => Ok(vec![row.zahl()?]),
        })
        .collect::<Result<_, String>>()?;
    let width = rows.first().map_or(0, Vec::len);
    if width == 0 || rows.iter().any(|r| r.len() != width) {
        return Err("Die Zeilen der Matrix sind verschieden lang.".into());
    }
    Ok(rows)
}

fn quadratisch(v: &Wert) -> Result<Zeilen, String> {
    let rows = zeilen(v)?;
    if rows.len() != rows[0].len() {
        return Err(format!("Quadratische Matrix erwartet, nicht {} × {}.", rows.len(), rows[0].len()));
    }
    Ok(rows)
}

fn wert(rows: Zeilen) -> Wert {
    rows.into_iter().map(|r| Wert::from(r.into_iter().map(Wert::from).collect::<Vec<_>>())).collect::<Vec<_>>().into()
}

pub(super) fn einheit(n: usize) -> Zeilen {
    (0..n).map(|r| (0..n).map(|c| real(f64::from(u8::from(r == c)))).collect()).collect()
}

/// `identity(n)`, `zeros(n, m)`, `ones(n, m)`
pub(super) fn gefuellt(dims: &[f64], cell: impl Fn(usize, usize) -> f64) -> Res {
    if dims.iter().any(|d| *d < 0.0 || d.fract() != 0.0) || dims.iter().product::<f64>() > MAX_ITEMS as f64 {
        return Err("Unbrauchbare Matrixgröße.".into());
    }
    let row = |r: usize, n: f64| Wert::from((0..n as usize).map(|c| cell(r, c).into()).collect::<Vec<Wert>>());
    match dims {
        [n] => Ok(row(0, *n)),
        [n, m] => Ok((0..*n as usize).map(|r| row(r, *m)).collect::<Vec<_>>().into()),
        _ => Err("Höchstens zwei Dimensionen.".into()),
    }
}

pub(super) fn transponiert(v: &Wert) -> Wert {
    let Some(rows) = v.liste().filter(|_| ist_matrix(v)) else { return v.clone() };
    let width = rows[0].liste().map_or(0, <[Wert]>::len);
    let cell = |row: &Wert, c: usize| row.liste().and_then(|r| r.get(c)).cloned().unwrap_or(Wert::Nichts);
    (0..width).map(|c| Wert::from(rows.iter().map(|r| cell(r, c)).collect::<Vec<_>>())).collect::<Vec<_>>().into()
}

fn produkt(r: &mut Rechner, a: &Zeilen, b: &Zeilen) -> Result<Zeilen, String> {
    if a[0].len() != b.len() {
        return Err(format!(
            "Matrixprodukt passt nicht: {} × {} mal {} × {}.",
            a.len(),
            a[0].len(),
            b.len(),
            b[0].len()
        ));
    }
    r.aufwand(a.len() * b.len() * b[0].len())?;
    let cell = |row: &[Zahl], c: usize| row.iter().zip(b).fold(real(0.0), |s, (x, y)| s + *x * y[c]);
    Ok(a.iter().map(|row| (0..b[0].len()).map(|c| cell(row, c)).collect()).collect())
}

/// Produkt zweier Listen/Matrizen: Liste mal Liste ist das Skalarprodukt.
pub(super) fn mal(r: &mut Rechner, a: &Wert, b: &Wert) -> Res {
    let (ma, mb) = (ist_matrix(a), ist_matrix(b));
    let left = if ma { zeilen(a)? } else { vec![zeilen(a)?.into_iter().flatten().collect()] };
    let out = produkt(r, &left, &zeilen(b)?)?;
    Ok(match (ma, mb) {
        (true, true) => wert(out),
        // Matrix mal Liste bleibt eine Liste.
        (true, false) => out.into_iter().flatten().map(Wert::from).collect::<Vec<_>>().into(),
        (false, true) => out.into_iter().next().unwrap_or_default().into_iter().map(Wert::from).collect::<Vec<_>>().into(),
        (false, false) => out[0][0].into(),
    })
}

pub(super) fn hoch(r: &mut Rechner, a: &Wert, n: f64) -> Res {
    if !ist_matrix(a) {
        return Err("Eine Liste lässt sich nicht potenzieren; elementweise mit .^".into());
    }
    if n.fract() != 0.0 || n.abs() > 1e6 {
        return Err("Matrizen nur mit ganzer Zahl potenzieren; elementweise mit .^".into());
    }
    let mut base = quadratisch(&if n < 0.0 { invers(r, a)? } else { a.clone() })?;
    let mut out = einheit(base.len());
    let mut n = n.abs() as u64;
    while n > 0 {
        if n & 1 == 1 {
            out = produkt(r, &out, &base)?;
        }
        n >>= 1;
        if n > 0 {
            base = produkt(r, &base, &base)?;
        }
    }
    Ok(wert(out))
}

/// Gauß-Jordan mit Spaltenpivot: löst `a · x = b`. Zweiter Wert: Determinante von `a`
/// (`None` als Lösung, wenn sie 0 ist).
fn loese(r: &mut Rechner, mut a: Zeilen, mut b: Zeilen) -> Result<(Option<Zeilen>, Zahl), String> {
    let n = a.len();
    r.aufwand(n * n * (n + b[0].len()))?;
    let mut det = real(1.0);
    for c in 0..n {
        let pivot = (c..n).max_by(|x, y| a[*x][c].abs().total_cmp(&a[*y][c].abs())).unwrap_or(c);
        if a[pivot][c].abs() == 0.0 {
            return Ok((None, real(0.0)));
        }
        if pivot != c {
            a.swap(pivot, c);
            b.swap(pivot, c);
            det = -det;
        }
        det = det * a[c][c];
        let (pa, pb) = (a[c].clone(), b[c].clone());
        for row in 0..n {
            if row == c {
                continue;
            }
            let f = a[row][c] / pa[c];
            if f.abs() == 0.0 {
                continue;
            }
            for (x, p) in a[row].iter_mut().zip(&pa).skip(c) {
                *x = *x - f * *p;
            }
            for (x, p) in b[row].iter_mut().zip(&pb) {
                *x = *x - f * *p;
            }
        }
    }
    for (row, line) in b.iter_mut().enumerate() {
        for x in line {
            *x = *x / a[row][row];
        }
    }
    Ok((Some(b), det))
}

pub(super) fn determinante(r: &mut Rechner, a: &Wert) -> Res {
    let a = quadratisch(a)?;
    let ganz = a.iter().flatten().all(|z| z.is_real() && z.re.fract() == 0.0);
    let id = einheit(a.len());
    let det = loese(r, a, id)?.1;
    // Ganzzahlige Matrix, ganzzahlige Determinante: Rundungsreste fallen weg.
    let rounded = det.re.round();
    Ok(if ganz && (det.re - rounded).abs() < 1e-6 && rounded.abs() < 1e9 { rounded.into() } else { det.into() })
}

pub(super) fn invers(r: &mut Rechner, a: &Wert) -> Res {
    let a = quadratisch(a)?;
    let id = einheit(a.len());
    loese(r, a, id)?.0.map(wert).ok_or_else(|| "Die Matrix ist nicht invertierbar (Determinante 0).".into())
}

/// `lusolve(A, b)`: Lösung als Spalte.
pub(super) fn gleichungssystem(r: &mut Rechner, a: &Wert, b: &Wert) -> Res {
    let (a, b) = (quadratisch(a)?, zeilen(b)?);
    if a.len() != b.len() {
        return Err("lusolve: Matrix und rechte Seite haben verschieden viele Zeilen.".into());
    }
    loese(r, a, b)?.0.map(wert).ok_or_else(|| "Das Gleichungssystem hat keine eindeutige Lösung.".into())
}

/// `A[2, 1]`, `A[1, :]`, `v[2:3]` – gezählt ab 1.
pub(super) fn ausschnitt(target: &Wert, index: &[Option<Wert>]) -> Res {
    let Some((first, rest)) = index.split_first() else { return Ok(target.clone()) };
    let list = target.liste().ok_or("Ein Index in eckigen Klammern geht nur bei Listen und Matrizen.")?;
    let at = |i: &Wert| -> Res {
        let i = i.reell()?;
        if i.fract() != 0.0 || i < 1.0 || i > list.len() as f64 {
            return Err(format!("Index {i} liegt außerhalb von 1 bis {}.", list.len()));
        }
        ausschnitt(&list[i as usize - 1], rest)
    };
    match first {
        None => Ok(list.iter().map(|x| ausschnitt(x, rest)).collect::<Result<Vec<_>, _>>()?.into()),
        Some(Wert::Liste(l)) => Ok(l.iter().map(at).collect::<Result<Vec<_>, _>>()?.into()),
        Some(i) => at(i),
    }
}
