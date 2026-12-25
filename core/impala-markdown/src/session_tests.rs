use super::*;
use crate::block::BlockKind;

fn page(md: &str) -> Vec<Block> {
    let mut n = 0;
    crate::parse(md, &mut || {
        n += 1;
        format!("a{n}")
    })
}

fn para(id: &str, text: &str) -> Vec<Block> {
    vec![Block::new(id.into(), BlockKind::Paragraph { text: text.into() })]
}

/// App-Kopie, die nur Patches anwendet: Sie muss immer dem Stand der Sitzung entsprechen.
struct App {
    session: EditSession,
    shown: Vec<Block>,
    n: u32,
}

impl App {
    fn open(md: &str) -> Self {
        App { session: EditSession::new(page(md)), shown: page(md), n: 0 }
    }

    fn patch(&mut self, p: Patch) {
        let new: Vec<Block> = p.blocks.iter().map(|b| b.as_ref().clone()).collect();
        self.shown.splice(p.from..p.from + p.removed, new);
        self.check();
    }

    fn check(&self) {
        assert!(self.session.blocks().eq(self.shown.iter()), "Anzeige und Sitzung laufen auseinander");
        assert_eq!(self.session.serialize(), crate::serialize(&self.shown));
    }

    fn typed(&mut self, i: usize, text: &str, now: f64) {
        let new = para(&self.shown[i].id, text);
        self.shown[i] = new[0].clone();
        assert!(self.session.splice(self.shown.len(), i..i + 1, new, true, now, String::new()));
        self.check();
    }

    fn run(&mut self, cmd: EditCommand, now: f64) -> Edit {
        let n = &mut self.n;
        let mut uid = || {
            *n += 1;
            format!("n{n}")
        };
        let edit = self.session.run(&cmd, &mut uid, now, String::new());
        if let Some(p) = edit.patch.clone() {
            self.patch(p);
        }
        edit
    }

    fn step(&mut self, redo: bool) -> bool {
        let Some((p, _)) = self.session.step(redo, String::new()) else { return false };
        self.patch(p);
        true
    }
}

#[test]
fn tippen_ist_bis_zur_pause_ein_schritt() {
    let mut a = App::open("x");
    a.typed(0, "xa", 0.0);
    a.typed(0, "xab", 600.0);
    a.typed(0, "xabc", 1200.0);
    a.typed(0, "xabcd", 2000.0);
    assert!(a.step(false));
    assert_eq!(a.session.serialize(), "xabc");
    assert!(a.step(false));
    assert_eq!(a.session.serialize(), "x");
    assert!(!a.step(false));
}

#[test]
fn enter_und_tippen_sind_getrennte_schritte() {
    let mut a = App::open("eins");
    a.typed(0, "einszwei", 0.0);
    a.run(EditCommand::Split { id: "a1".into(), lines: vec!["eins".into(), "zwei".into()], tail: 4 }, 100.0);
    a.typed(1, "zweidrei", 200.0);
    let mut seen = Vec::new();
    while a.step(false) {
        seen.push(a.session.serialize());
    }
    assert_eq!(seen, ["eins\n\nzwei", "einszwei", "eins"]);
    while a.step(true) {}
    assert_eq!(a.session.serialize(), "eins\n\nzweidrei");
}

#[test]
fn neue_aenderung_verwirft_wiederholen() {
    let mut a = App::open("a\n\nb");
    a.run(EditCommand::Delete { id: "a2".into() }, 0.0);
    a.step(false);
    a.typed(0, "c", 0.0);
    assert!(!a.step(true));
}

#[test]
fn patch_enthaelt_nur_geaenderte_bloecke() {
    let md = (0..500).map(|k| format!("Absatz {k}")).collect::<Vec<_>>().join("\n\n");
    let mut a = App::open(&md);
    let edit = a.run(EditCommand::Split { id: "a250".into(), lines: vec!["x".into(), "y".into()], tail: 1 }, 0.0);
    let p = edit.patch.unwrap();
    assert_eq!((p.from, p.removed, p.blocks.len()), (249, 1, 2));
    let (p, _) = a.session.step(false, String::new()).unwrap();
    assert_eq!((p.from, p.removed, p.blocks.len()), (249, 2, 1));
}

#[test]
fn falscher_stand_der_app_aendert_nichts() {
    let mut s = EditSession::new(page("a\n\nb"));
    assert!(!s.splice(3, 0..1, para("x", "x"), false, 0.0, String::new()));
    assert!(!s.splice(2, 1..3, para("x", "x"), false, 0.0, String::new()));
    assert_eq!(s.serialize(), "a\n\nb");
    assert!(s.peek(false).is_none());
}

#[test]
fn verlauf_ist_begrenzt_und_ohne_wirkung_entsteht_kein_schritt() {
    let mut s = EditSession::new(page("a"));
    for k in 0..HISTORY_LIMIT + 5 {
        s.splice(1, 0..1, para("a1", &k.to_string()), false, 0.0, k.to_string());
    }
    let mut n = 0;
    while s.step(false, String::new()).is_some() {
        n += 1;
    }
    assert_eq!(n, HISTORY_LIMIT);
    let mut s = EditSession::new(page("- a"));
    let edit = s.run(&EditCommand::Indent { id: "a1".into(), delta: 1 }, &mut String::new, 0.0, String::new());
    assert!(edit.patch.is_none() && s.peek(false).is_none());
}

/// Zufällige Befehle: Patches, Rückgängig und Wiederholen müssen den Stand immer genau treffen.
#[test]
fn zufaellige_befehle_bleiben_synchron() {
    let md = "# T\n\n- a\n  - b\n- [x] c\n\n> [!blue]\n> eins\n>\n> - zwei\n\n---\n\n```js\nx\n```\n\n<details>\n<summary>S</summary>\n\nText\n\n</details>\n\nEnde";
    let mut seed = 7u32;
    let mut rnd = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    fn ids(list: &[Block], out: &mut Vec<String>) {
        for b in list {
            out.push(b.id.clone());
            match &b.kind {
                BlockKind::Callout { children, .. } | BlockKind::Toggle { children, .. } => ids(children, out),
                _ => {}
            }
        }
    }
    for _ in 0..60 {
        let mut a = App::open(md);
        let start = a.session.serialize();
        let mut states = vec![start];
        for step in 0..80 {
            let mut all = Vec::new();
            ids(&a.shown, &mut all);
            if all.is_empty() {
                break;
            }
            let id = all.swap_remove(rnd(all.len()));
            let line = |k: usize| ["", "x", "yz"][k].to_owned();
            let other = (rnd(4) > 0).then(|| all.first().cloned()).flatten();
            let cmd = match rnd(9) {
                0 | 1 => EditCommand::Split { id, lines: vec![line(rnd(3)), line(rnd(3))], tail: 0 },
                2 | 3 => EditCommand::Backspace { id },
                4 => EditCommand::MergeNext { id },
                5 => EditCommand::Move { id, delta: if rnd(2) == 0 { 1 } else { -1 } },
                6 => EditCommand::Duplicate { id },
                7 => EditCommand::Place { id, before: other },
                _ => EditCommand::Delete { id },
            };
            if a.run(cmd, f64::from(step) * 1000.0).patch.is_some() {
                states.push(a.session.serialize());
            }
        }
        let end = states.len() - 1;
        for k in (0..end).rev() {
            assert!(a.step(false));
            assert_eq!(a.session.serialize(), states[k]);
        }
        for s in &states[1..] {
            assert!(a.step(true));
            assert_eq!(&a.session.serialize(), s);
        }
    }
}
