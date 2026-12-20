//! Gezeichnete Formen nachträglich bearbeiten (wie GoodNotes): antippen, an den Punkten ziehen,
//! verschieben, drehen – und die Form noch beim Halten mit dem Stift anpassen. PWA, Android und iPad
//! leiten nur Zeiger weiter und zeichnen; alle Regeln stehen hier und gelten damit überall gleich.
//!
//! `unit` ist überall die Zahl der Seiteneinheiten je Bildschirmpunkt (CSS-Pixel, dp, pt): Griffe
//! bleiben beim Zoomen gleich groß und verdecken kleine Formen nicht, wenn man heranzoomt.

use std::f64::consts::FRAC_PI_2;

use crate::doc::{PAGE_W, Shape};
use crate::geometry::{point_in_polygon, rotate_shape, shape_center, shape_outline, turn, wrap_angle};
use crate::json::js_hypot;

type P = [f64; 2];

/// Was ein Zeiger an einer ausgewählten Form greift.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeGrip {
    /// Ganze Form verschieben.
    Body,
    Rotate,
    /// Griff aus [`ShapeHandles::points`].
    Point(usize),
}

/// Griffe einer ausgewählten Form in Seiteneinheiten.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeHandles {
    /// Ziehpunkte: Enden (Linie, Pfeil), Ecken (Dreieck, Rechteck) oder Seitenmitten (Ellipse).
    pub points: Vec<P>,
    /// Drehgriff und der Punkt der Form, von dem sein Stiel ausgeht. Linie und Pfeil drehen sich
    /// schon über ihre Enden.
    pub rotate: Option<(P, P)>,
    /// Gestrichelter Rahmen (geschlossener Linienzug); leer, wo die Form selbst reicht.
    pub frame: Vec<P>,
}

/// Radius der gezeichneten Griffe in Bildschirmpunkten.
pub const HANDLE_RADIUS: f64 = 6.0;
const FINGER_HIT: f64 = 22.0;
const PEN_HIT: f64 = 14.0;
/// So nah an der Linie wählt ein Fingertipp eine Form aus.
const TAP_HIT: f64 = 14.0;
/// So nah an der Linie greift der Stift die ganze Form; innen schreibt er weiter.
const PEN_BODY: f64 = 6.0;
const ROTATE_OFFSET: f64 = 30.0;
/// Kleinste Kantenlänge beim Ziehen (Seiteneinheiten).
const MIN_LEN: f64 = 8.0;
/// So viel einer Form bleibt beim Verschieben auf der Seite.
const KEEP_ON_PAGE: f64 = 20.0;
/// Weniger Weg (Bildschirmpunkte) ist ein Antippen, kein Ziehen.
const TAP_SLOP: f64 = 3.0;
/// Beim Halten zittert die Hand: bis zu diesem Weg (Bildschirmpunkte) ändert sich nichts.
const HOLD_SLOP: f64 = 8.0;
/// In diesem Bereich rastet die Drehung auf gerade Lagen ein (4°).
const SNAP: f64 = 4.0 * std::f64::consts::PI / 180.0;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn len(v: P) -> f64 {
    js_hypot(v[0], v[1])
}

fn scaled(v: P, f: f64) -> P {
    [v[0] * f, v[1] * f]
}

/// Abstand zum Umriss.
fn outline_distance(outline: &[P], p: P) -> f64 {
    outline
        .windows(2)
        .map(|w| {
            let d = sub(w[1], w[0]);
            let l2 = d[0] * d[0] + d[1] * d[1];
            let v = sub(p, w[0]);
            let t = if l2 > 0.0 { ((v[0] * d[0] + v[1] * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
            len(sub(v, scaled(d, t)))
        })
        .fold(f64::INFINITY, f64::min)
}

fn is_closed(shape: &Shape) -> bool {
    !matches!(shape, Shape::Line { .. } | Shape::Arrow { .. })
}

/// Rechteck oder Ellipse mit Mitte, positiven halben Maßen und Drehung.
struct Boxed {
    c: P,
    half: P,
    angle: f64,
}

impl Boxed {
    fn of(shape: &Shape) -> Option<Self> {
        Some(match *shape {
            Shape::Rect { x1, y1, x2, y2, angle } => Boxed {
                c: [(x1 + x2) / 2.0, (y1 + y2) / 2.0],
                half: [(x2 - x1).abs() / 2.0, (y2 - y1).abs() / 2.0],
                angle,
            },
            Shape::Ellipse { cx, cy, rx, ry, angle } => Boxed { c: [cx, cy], half: [rx.abs(), ry.abs()], angle },
            Shape::Circle { cx, cy, r } => Boxed { c: [cx, cy], half: [r.abs(), r.abs()], angle: 0.0 },
            _ => return None,
        })
    }

    /// Punkt aus Vielfachen der halben Maße (−1…1) in Seitenkoordinaten.
    fn at(&self, u: f64, v: f64) -> P {
        turn([self.c[0] + u * self.half[0], self.c[1] + v * self.half[1]], self.c, self.angle)
    }

    fn corners(&self) -> [P; 4] {
        [self.at(-1.0, -1.0), self.at(1.0, -1.0), self.at(1.0, 1.0), self.at(-1.0, 1.0)]
    }

    /// Lage der Ziehpunkte: Rechteck an den Ecken, Ellipse an den Seitenmitten.
    fn grips(is_rect: bool) -> [[f64; 2]; 4] {
        if is_rect {
            [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
        } else {
            [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]]
        }
    }

    /// Form derselben Art wie `like`; ein Kreis (Altstand) wird beim Ändern zur Ellipse.
    fn shape(&self, like: &Shape) -> Shape {
        let ([cx, cy], [rx, ry], angle) = (self.c, self.half, self.angle);
        match like {
            Shape::Rect { .. } => Shape::Rect { x1: cx - rx, y1: cy - ry, x2: cx + rx, y2: cy + ry, angle },
            _ => Shape::Ellipse { cx, cy, rx, ry, angle },
        }
    }
}

/// Oberste Form unter einem Fingertipp. Nur die Linie zählt, nicht das Innere – sonst griffe ein Tipp
/// in einen Kasten um Text den Kasten. `items`: Formen in Zeichenreihenfolge mit ihrer Strichdicke.
pub fn shape_at<'a>(
    items: impl DoubleEndedIterator<Item = (Option<&'a Shape>, f64)> + ExactSizeIterator,
    p: P,
    unit: f64,
) -> Option<usize> {
    items
        .enumerate()
        .rev()
        .find(|(_, (shape, size))| {
            shape
                .and_then(shape_outline)
                .is_some_and(|o| outline_distance(&o, p) <= TAP_HIT * unit + size.max(0.0) / 2.0)
        })
        .map(|(i, _)| i)
}

/// Griffe zum Zeichnen. `None` für Formen, die diese Version nicht kennt.
pub fn shape_handles(shape: &Shape, unit: f64, page_h: f64) -> Option<ShapeHandles> {
    let off = ROTATE_OFFSET * unit;
    let inside = |p: P| {
        let m = HANDLE_RADIUS * unit;
        p[0] >= m && p[0] <= PAGE_W - m && p[1] >= m && p[1] <= page_h - m
    };
    if let Some(b) = Boxed::of(shape) {
        let is_rect = matches!(shape, Shape::Rect { .. });
        // Der Drehgriff steht oben; ragt er dort aus der Seite, an der nächsten Seite, wo er Platz hat.
        let sides = [[0.0, -1.0], [0.0, 1.0], [1.0, 0.0], [-1.0, 0.0]];
        let place = |[u, v]: [f64; 2]| {
            let stem = b.at(u, v);
            let dir = turn([u, v], [0.0, 0.0], b.angle);
            (add(stem, scaled(dir, off)), stem)
        };
        let rotate = sides.into_iter().map(place).find(|(p, _)| inside(*p)).unwrap_or_else(|| place(sides[0]));
        let frame = if is_rect {
            Vec::new()
        } else {
            let c = b.corners();
            vec![c[0], c[1], c[2], c[3], c[0]]
        };
        return Some(ShapeHandles {
            points: Boxed::grips(is_rect).map(|[u, v]| b.at(u, v)).to_vec(),
            rotate: Some((rotate.0, rotate.1)),
            frame,
        });
    }
    let (points, rotate) = match *shape {
        Shape::Line { x1, y1, x2, y2 } | Shape::Arrow { x1, y1, x2, y2, .. } => (vec![[x1, y1], [x2, y2]], None),
        Shape::Triangle { x1, y1, x2, y2, x3, y3 } => {
            let points = vec![[x1, y1], [x2, y2], [x3, y3]];
            let c = shape_center(shape)?;
            // Über einer Ecke, vom Schwerpunkt weg: so wandert der Griff beim Drehen mit.
            let place = |p: &P| {
                let d = sub(*p, c);
                let l = len(d);
                let dir = if l > 0.0 { scaled(d, 1.0 / l) } else { [0.0, -1.0] };
                (add(*p, scaled(dir, off)), *p)
            };
            let rotate = points.iter().map(place).find(|(p, _)| inside(*p)).unwrap_or_else(|| place(&points[0]));
            (points, Some(rotate))
        }
        _ => return None,
    };
    Some(ShapeHandles { points, rotate, frame: Vec::new() })
}

/// Was ein Zeiger bei `p` an der ausgewählten Form greift; `None`: daneben. `pen`: der Stift greift
/// nur Griffe und Linie, im Inneren schreibt er weiter; Finger und Maus greifen auch die Fläche.
pub fn shape_grip(shape: &Shape, p: P, unit: f64, page_h: f64, pen: bool) -> Option<ShapeGrip> {
    let handles = shape_handles(shape, unit, page_h)?;
    let outline = shape_outline(shape)?;
    let line = outline_distance(&outline, p);
    let on_shape = line <= PEN_BODY * unit || (is_closed(shape) && point_in_polygon(p[0], p[1], &outline));
    let reach = if pen { PEN_HIT } else { FINGER_HIT } * unit;
    // Kleine Formen: auf der Form selbst greifen die Punkte nur aus der Nähe, sonst ließe sie sich
    // nicht mehr verschieben.
    let pts = &handles.points;
    let point_reach = |i: usize| {
        if !on_shape {
            return reach;
        }
        let gap = pts
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, q)| len(sub(pts[i], *q)))
            .fold(f64::INFINITY, f64::min);
        reach.min(gap * 0.35)
    };
    let nearest = pts
        .iter()
        .enumerate()
        .map(|(i, q)| (ShapeGrip::Point(i), len(sub(p, *q)), point_reach(i)))
        .chain(handles.rotate.map(|(q, _)| (ShapeGrip::Rotate, len(sub(p, q)), reach)))
        .filter(|(_, d, r)| d <= r)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((grip, ..)) = nearest {
        return Some(grip);
    }
    let body = if pen { line <= PEN_BODY * unit } else { on_shape || line <= TAP_HIT * unit };
    body.then_some(ShapeGrip::Body)
}

/// Form, nachdem der Zeiger den Griff von `from` nach `to` gezogen hat – immer von der Form bei
/// Gestenbeginn aus gerechnet. Bis [`TAP_SLOP`] ist es ein Antippen: Die Form kommt unverändert zurück.
pub fn drag_shape(shape: &Shape, grip: ShapeGrip, from: P, to: P, unit: f64, page_h: f64) -> Shape {
    let d = sub(to, from);
    if len(d) < TAP_SLOP * unit || d == [0.0, 0.0] || !d[0].is_finite() || !d[1].is_finite() {
        return shape.clone();
    }
    match grip {
        ShapeGrip::Body => move_shape(shape, d, page_h),
        ShapeGrip::Rotate => {
            let Some(c) = shape_center(shape) else { return shape.clone() };
            let (a, b) = (sub(from, c), sub(to, c));
            if len(a) < 1e-6 || len(b) < 1e-6 {
                return shape.clone();
            }
            let by = b[1].atan2(b[0]) - a[1].atan2(a[0]);
            rotate_shape(shape, c, snap_turn(shape.angle(), by))
        }
        ShapeGrip::Point(i) => drag_point(shape, i, d),
    }
}

/// Drehung um `by`, sodass die Lage `base + by` auf Vielfache von 90° einrastet.
fn snap_turn(base: f64, by: f64) -> f64 {
    let target = base + by;
    let straight = (target / FRAC_PI_2).round() * FRAC_PI_2;
    if (target - straight).abs() <= SNAP { straight - base } else { wrap_angle(by) }
}

fn translate(shape: &Shape, d: P) -> Shape {
    let mut out = shape.clone();
    match &mut out {
        Shape::Ellipse { cx, cy, .. } | Shape::Circle { cx, cy, .. } => (*cx, *cy) = (*cx + d[0], *cy + d[1]),
        s => s.corner_points_mut().into_iter().for_each(|(x, y)| (*x, *y) = (*x + d[0], *y + d[1])),
    }
    out
}

/// Verschiebt, aber nie ganz von der Seite: Ein Rand von [`KEEP_ON_PAGE`] bleibt greifbar.
fn move_shape(shape: &Shape, d: P, page_h: f64) -> Shape {
    let Some(o) = shape_outline(shape) else { return shape.clone() };
    let clamp = |axis: usize, page: f64| {
        let lo = o.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
        let hi = o.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
        d[axis].min(page - KEEP_ON_PAGE - lo).max(KEEP_ON_PAGE - hi)
    };
    translate(shape, [clamp(0, PAGE_W), clamp(1, page_h)])
}

/// `p`, aber mindestens [`MIN_LEN`] von `fixed` entfernt (sonst in Richtung `old`).
fn apart(fixed: P, p: P, old: P) -> P {
    let v = sub(p, fixed);
    let l = len(v);
    if l >= MIN_LEN {
        return p;
    }
    let dir = if l > 1e-6 { v } else { sub(old, fixed) };
    let l = len(dir);
    if l > 1e-6 { add(fixed, scaled(dir, MIN_LEN / l)) } else { [fixed[0] + MIN_LEN, fixed[1]] }
}

/// Länge mit Vorzeichen, mindestens [`MIN_LEN`]; über die Gegenseite gezogen klappt die Form um.
fn at_least(v: f64, side: f64) -> f64 {
    if v.abs() >= MIN_LEN { v } else { MIN_LEN.copysign(if v == 0.0 { side } else { v }) }
}

fn drag_point(shape: &Shape, i: usize, d: P) -> Shape {
    if let Some(b) = Boxed::of(shape) {
        let is_rect = matches!(shape, Shape::Rect { .. });
        let Some([u, v]) = Boxed::grips(is_rect).get(i).copied() else { return shape.clone() };
        // Die gegenüberliegende Ecke bzw. Seite bleibt liegen; gerechnet wird ungedreht.
        let fixed = b.at(-u, -v);
        let q = add(b.at(u, v), d);
        let diag = turn(sub(q, fixed), [0.0, 0.0], -b.angle);
        let span = |axis: usize, side: f64| if side == 0.0 { 0.0 } else { at_least(diag[axis], side) };
        let s = [span(0, u), span(1, v)];
        let half = |axis: usize| if s[axis] == 0.0 { b.half[axis] } else { s[axis].abs() / 2.0 };
        let c = add(fixed, turn(scaled(s, 0.5), [0.0, 0.0], b.angle));
        return Boxed { c, half: [half(0), half(1)], angle: b.angle }.shape(shape);
    }
    let mut out = shape.clone();
    match &mut out {
        Shape::Line { x1, y1, x2, y2 } => match i {
            0 => [*x1, *y1] = apart([*x2, *y2], add([*x1, *y1], d), [*x1, *y1]),
            1 => [*x2, *y2] = apart([*x1, *y1], add([*x2, *y2], d), [*x2, *y2]),
            _ => {}
        },
        Shape::Triangle { x1, y1, x2, y2, x3, y3 } => {
            let mut pts = [[*x1, *y1], [*x2, *y2], [*x3, *y3]];
            if i < 3 {
                let cur = pts[i];
                let mut next = add(cur, d);
                for (j, &other) in pts.iter().enumerate() {
                    if j != i {
                        next = apart(other, next, cur);
                    }
                }
                pts[i] = next;
                ([*x1, *y1], [*x2, *y2], [*x3, *y3]) = (pts[0], pts[1], pts[2]);
            }
        }
        Shape::Arrow { x1, y1, x2, y2, h1x, h1y, h2x, h2y } => {
            let (start, tip) = ([*x1, *y1], [*x2, *y2]);
            let (new_start, new_tip) = match i {
                0 => (apart(tip, add(start, d), start), tip),
                1 => (start, apart(start, add(tip, d), tip)),
                _ => return out,
            };
            // Die Spitze dreht mit dem Schaft und behält ihre Größe, solange der Schaft lang genug ist.
            let (old, new) = (sub(tip, start), sub(new_tip, new_start));
            let by = new[1].atan2(new[0]) - old[1].atan2(old[0]);
            let head = |h: P| {
                let arm = sub(h, tip);
                let fit = (len(new) * 0.6 / len(arm).max(1e-6)).min(1.0);
                add(new_tip, turn(scaled(arm, fit), [0.0, 0.0], by))
            };
            let (a, b) = (head([*h1x, *h1y]), head([*h2x, *h2y]));
            ([*x1, *y1], [*x2, *y2], [*h1x, *h1y], [*h2x, *h2y]) = (new_start, new_tip, a, b);
        }
        _ => {}
    }
    out
}

/// Form, solange der Stift nach dem Erkennen noch liegt: Die Linie folgt ihm mit ihrem Ende, alle
/// anderen Formen wachsen und drehen sich um ihre Mitte (Pfeil: um seinen Anfang). `shape` ist die
/// erkannte Form, `from` die Stelle, an der sie erkannt wurde.
pub fn pull_held_shape(shape: &Shape, from: P, to: P, unit: f64) -> Shape {
    if !to[0].is_finite() || !to[1].is_finite() {
        return shape.clone();
    }
    if let Shape::Line { x1, y1, x2, y2 } = *shape {
        let [nx, ny] = apart([x1, y1], to, [x2, y2]);
        return Shape::Line { x1, y1, x2: nx, y2: ny };
    }
    let way = sub(to, from);
    let (dist, slop) = (len(way), HOLD_SLOP * unit);
    if dist <= slop {
        return shape.clone();
    }
    // Ab der Schwelle stetig weiter, ohne Sprung.
    let to = add(from, scaled(way, 1.0 - slop / dist));
    let pivot = match *shape {
        Shape::Arrow { x1, y1, .. } => Some([x1, y1]),
        _ => shape_center(shape),
    };
    let Some(c) = pivot else { return shape.clone() };
    let (a, b) = (sub(from, c), sub(to, c));
    if len(a) < MIN_LEN {
        return shape.clone();
    }
    let factor = (len(b) / len(a)).max(0.1);
    let by = if len(b) < 1e-6 { 0.0 } else { b[1].atan2(b[0]) - a[1].atan2(a[0]) };
    let by = if wrap_angle(by).abs() <= SNAP { 0.0 } else { snap_turn(shape.angle(), by) };
    rotate_shape(&scale_shape(shape, c, factor), c, by)
}

/// Skaliert eine Form um `c`.
pub fn scale_shape(shape: &Shape, c: P, factor: f64) -> Shape {
    let mut out = shape.clone();
    let at = |x: f64, y: f64| add(c, scaled(sub([x, y], c), factor));
    match &mut out {
        Shape::Ellipse { cx, cy, rx, ry, .. } => {
            [*cx, *cy] = at(*cx, *cy);
            (*rx, *ry) = (*rx * factor, *ry * factor);
        }
        Shape::Circle { cx, cy, r } => {
            [*cx, *cy] = at(*cx, *cy);
            *r *= factor;
        }
        s => s.corner_points_mut().into_iter().for_each(|(x, y)| [*x, *y] = at(*x, *y)),
    }
    out
}

/// Um den Ursprung skaliert, gedreht und dann verschoben (Lasso): Die Form bleibt eine Form.
pub fn transform_shape(shape: &Shape, factor: f64, angle: f64, d: [f64; 2]) -> Shape {
    let o = [0.0, 0.0];
    translate(&rotate_shape(&scale_shape(shape, o, factor), o, angle), d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: f64 = 1414.0;
    const RECT: Shape = Shape::Rect { x1: 100.0, y1: 100.0, x2: 300.0, y2: 200.0, angle: 0.0 };
    const ELL: Shape = Shape::Ellipse { cx: 500.0, cy: 500.0, rx: 100.0, ry: 50.0, angle: 0.0 };

    fn near(a: P, b: P) {
        assert!(len(sub(a, b)) < 1e-6, "{a:?} ≠ {b:?}");
    }

    fn points(s: &Shape) -> Vec<P> {
        shape_handles(s, 1.0, H).unwrap().points
    }

    #[test]
    fn transformation_wirkt_wie_auf_die_punkte() {
        let (f, w, d) = (1.5, 0.7, [30.0, -12.0]);
        let move_point = |p: P| add(turn(scaled(p, f), [0.0, 0.0], w), d);
        for s in [RECT, ELL, Shape::Line { x1: 10.0, y1: 20.0, x2: 90.0, y2: 40.0 }] {
            let want: Vec<P> = shape_outline(&s).unwrap().into_iter().map(move_point).collect();
            let got = shape_outline(&transform_shape(&s, f, w, d)).unwrap();
            assert_eq!(want.len(), got.len());
            want.into_iter().zip(got).for_each(|(a, b)| near(a, b));
        }
    }

    #[test]
    fn antippen_trifft_die_linie_nicht_das_innere() {
        let items = [(Some(&RECT), 3.0), (None, 3.0), (Some(&ELL), 3.0)];
        let at = |p: P, unit| shape_at(items.iter().copied(), p, unit);
        assert_eq!(at([100.0, 150.0], 1.0), Some(0));
        assert_eq!(at([200.0, 150.0], 1.0), None);
        assert_eq!(at([600.0, 500.0], 1.0), Some(2));
        // Herangezoomt (halbe Einheit je Punkt) zählt nur noch die halbe Entfernung.
        assert_eq!(at([88.0, 150.0], 1.0), Some(0));
        assert_eq!(at([88.0, 150.0], 0.5), None);
        // Die oberste gewinnt.
        let twice = [(Some(&RECT), 3.0), (Some(&RECT), 3.0)];
        assert_eq!(shape_at(twice.iter().copied(), [100.0, 150.0], 1.0), Some(1));
    }

    #[test]
    fn griffe_je_zeiger() {
        let g = |p, pen| shape_grip(&RECT, p, 1.0, H, pen);
        assert_eq!(g([302.0, 203.0], true), Some(ShapeGrip::Point(2)));
        assert_eq!(g([200.0, 70.0], false), Some(ShapeGrip::Rotate));
        assert_eq!(g([180.0, 150.0], false), Some(ShapeGrip::Body));
        assert_eq!(g([180.0, 150.0], true), None, "im Inneren schreibt der Stift");
        assert_eq!(g([180.0, 101.0], true), Some(ShapeGrip::Body));
        assert_eq!(g([500.0, 500.0], false), None);
        // Kleine Linie: in der Mitte verschieben, an den Enden ziehen.
        let line = Shape::Line { x1: 100.0, y1: 100.0, x2: 130.0, y2: 100.0 };
        let l = |p| shape_grip(&line, p, 1.0, H, false);
        assert_eq!(l([115.0, 100.0]), Some(ShapeGrip::Body));
        assert_eq!(l([136.0, 100.0]), Some(ShapeGrip::Point(1)));
        assert_eq!(l([145.0, 100.0]), Some(ShapeGrip::Point(1)));
    }

    #[test]
    fn ecke_ziehen_laesst_die_gegenecke_liegen_auch_gedreht() {
        for angle in [0.0, 0.7, -2.1] {
            let s = rotate_shape(&RECT, [200.0, 150.0], angle);
            for i in 0..4 {
                let before = points(&s);
                let out = drag_shape(&s, ShapeGrip::Point(i), [0.0, 0.0], [13.0, -9.0], 1.0, H);
                let after = points(&out);
                near(after[(i + 2) % 4], before[(i + 2) % 4]);
                near(after[i], add(before[i], [13.0, -9.0]));
            }
        }
    }

    #[test]
    fn ecke_ueber_die_gegenecke_klappt_um_und_wird_nie_null() {
        let out = drag_shape(&RECT, ShapeGrip::Point(2), [300.0, 200.0], [50.0, 100.0], 1.0, H);
        assert_eq!(out, Shape::Rect { x1: 50.0, y1: 100.0, x2: 100.0, y2: 108.0, angle: 0.0 });
        let line = Shape::Line { x1: 0.0, y1: 0.0, x2: 50.0, y2: 0.0 };
        let out = drag_shape(&line, ShapeGrip::Point(1), [50.0, 0.0], [0.0, 0.0], 1.0, H);
        assert_eq!(out, Shape::Line { x1: 0.0, y1: 0.0, x2: 8.0, y2: 0.0 });
    }

    #[test]
    fn ellipse_aendert_nur_die_gezogene_achse() {
        let out = drag_shape(&ELL, ShapeGrip::Point(1), [600.0, 500.0], [640.0, 530.0], 1.0, H);
        assert_eq!(out, Shape::Ellipse { cx: 520.0, cy: 500.0, rx: 120.0, ry: 50.0, angle: 0.0 });
    }

    #[test]
    fn drehen_rastet_gerade_ein_und_bleibt_eine_form() {
        let c = [200.0, 150.0];
        let top = [200.0, 70.0];
        let deg = |d: f64| drag_shape(&RECT, ShapeGrip::Rotate, top, turn(top, c, d.to_radians()), 1.0, H);
        assert_eq!(deg(3.0), RECT);
        assert!((deg(30.0).angle().to_degrees() - 30.0).abs() < 1e-9);
        assert!((deg(88.0).angle().to_degrees() - 90.0).abs() < 1e-9);
        // Zurückdrehen rastet wieder auf genau 0 ein: gespeichert ohne `angle`.
        let back = drag_shape(&deg(30.0), ShapeGrip::Rotate, top, turn(top, c, (-28f64).to_radians()), 1.0, H);
        assert_eq!(back.angle(), 0.0);
        let json = serde_json::to_value(&back).unwrap();
        assert!(json.get("angle").is_none());
        // Gedreht: hin und zurück über JSON, und der Griff folgt dem Finger.
        let turned = deg(30.0);
        let stroke: crate::Stroke =
            serde_json::from_value(serde_json::json!({ "id": "a", "pts": [], "shape": turned })).unwrap();
        assert_eq!(stroke.shape, Some(turned.clone()));
        near(shape_handles(&turned, 1.0, H).unwrap().rotate.unwrap().0, turn(top, c, 30f64.to_radians()));
    }

    #[test]
    fn verschieben_bleibt_auf_der_seite() {
        let out = drag_shape(&RECT, ShapeGrip::Body, [0.0, 0.0], [5000.0, -5000.0], 1.0, H);
        assert_eq!(out, Shape::Rect { x1: 980.0, y1: -80.0, x2: 1180.0, y2: 20.0, angle: 0.0 });
        assert_eq!(drag_shape(&RECT, ShapeGrip::Body, [5.0, 5.0], [5.0, 5.0], 1.0, H), RECT);
    }

    #[test]
    fn pfeilspitze_dreht_mit() {
        let a = Shape::Arrow { x1: 0.0, y1: 0.0, x2: 100.0, y2: 0.0, h1x: 80.0, h1y: -15.0, h2x: 80.0, h2y: 15.0 };
        let Shape::Arrow { x2, y2, h1x, h1y, .. } =
            drag_shape(&a, ShapeGrip::Point(1), [100.0, 0.0], [0.0, 100.0], 1.0, H)
        else {
            panic!()
        };
        near([x2, y2], [0.0, 100.0]);
        near([h1x, h1y], [15.0, 80.0]);
    }

    #[test]
    fn halten_zittern_aendert_nichts_ziehen_skaliert_und_dreht() {
        assert_eq!(pull_held_shape(&RECT, [100.0, 100.0], [105.0, 104.0], 1.0), RECT);
        // Vom Mittelpunkt weg: größer, ungedreht.
        let Shape::Ellipse { rx, ry, angle, .. } = pull_held_shape(&ELL, [600.0, 500.0], [708.0, 500.0], 1.0) else {
            panic!()
        };
        assert_eq!((rx, ry, angle), (200.0, 100.0, 0.0));
        let line = Shape::Line { x1: 0.0, y1: 0.0, x2: 50.0, y2: 0.0 };
        let out = pull_held_shape(&line, [50.0, 0.0], [52.0, 3.0], 1.0);
        assert_eq!(out, Shape::Line { x1: 0.0, y1: 0.0, x2: 52.0, y2: 3.0 });
        // Zurück auf den Startpunkt: Linie kollabiert nicht unter MIN_LEN.
        let Shape::Line { x1, y1, x2, y2 } = pull_held_shape(&line, [50.0, 0.0], [0.0, 0.0], 1.0) else {
            panic!()
        };
        assert!(len(sub([x2, y2], [x1, y1])) >= MIN_LEN - 1e-9);
    }

    #[test]
    fn dreieck_ecken_bleiben_getrennt_und_greifbar() {
        let tri = Shape::Triangle { x1: 100.0, y1: 100.0, x2: 102.0, y2: 100.0, x3: 300.0, y3: 200.0 };
        // Zwei nahe Ecken verkleinern nicht den Greifradius der fernen dritten Ecke.
        assert_eq!(shape_grip(&tri, [288.0, 200.0], 1.0, H, false), Some(ShapeGrip::Point(2)));
        // Ecke auf eine andere ziehen hält mindestens MIN_LEN Abstand.
        let regular = Shape::Triangle { x1: 100.0, y1: 100.0, x2: 200.0, y2: 100.0, x3: 150.0, y3: 200.0 };
        let Shape::Triangle { x1, y1, x2, y2, .. } =
            drag_shape(&regular, ShapeGrip::Point(0), [100.0, 100.0], [200.0, 100.0], 1.0, H)
        else {
            panic!()
        };
        assert!(len(sub([x1, y1], [x2, y2])) >= MIN_LEN - 1e-9);
    }
}
