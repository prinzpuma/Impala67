//! Lesen ohne Warten ([`crate::view`]): Lesende bekommen immer einen ganzen Stand, warten nie auf
//! die Kern-Sperre und sehen die eigene Änderung sofort.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::ImpalaCore;

struct TempDb {
    dir: PathBuf,
    path: String,
}

impl TempDb {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("impala-view-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("impala.db").to_string_lossy().into_owned();
        Self { dir, path }
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Hält die Schreibsperre auf einem anderen Thread, bis `release` gesendet wird – wie ein langer
/// Sync-Import oder Checkpoint.
fn hold_write_lock(core: &Arc<ImpalaCore>) -> (mpsc::Sender<()>, thread::JoinHandle<()>) {
    let (locked_tx, locked_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let bg = Arc::clone(core);
    let handle = thread::spawn(move || {
        let _guard = bg.lock();
        locked_tx.send(()).unwrap();
        release_rx.recv().unwrap();
    });
    locked_rx.recv().unwrap();
    (release_tx, handle)
}

/// Führt `read` auf einem eigenen Thread aus und verlangt, dass es fertig wird, solange die
/// Sperre noch gehalten wird (sonst hinge es bis zum Zeitlimit).
fn finishes_while_locked<T: Send + 'static>(read: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(read()).unwrap());
    rx.recv_timeout(Duration::from_secs(5)).expect("Lesen hat auf die Kern-Sperre gewartet")
}

#[test]
fn lesen_wartet_nicht_auf_die_schreibsperre() {
    let db = TempDb::new("lesen");
    let core = ImpalaCore::open(db.path.clone()).unwrap();
    let note = core.create_page("Analysis".into(), "Riemann-Summe".into(), None, None).unwrap();
    let heft = core.create_heft("Heft".into(), None, None).unwrap();
    let hp = core.heft_page_ids(heft.clone())[0].clone();
    core.heft_add_stroke(
        heft.clone(),
        hp.clone(),
        "pen".into(),
        "#111".into(),
        2.0,
        vec![1.0, 2.0, 0.5, 9.0, 9.0, 0.5],
    )
    .unwrap();
    let file = core.add_file(vec![1, 2, 3], "application/pdf".into(), "a.pdf".into()).unwrap();

    let (release, writer) = hold_write_lock(&core);
    let c = Arc::clone(&core);
    let (title, recent, hits, strokes, bytes, conflicts, check) = finishes_while_locked(move || {
        (
            c.page(note.clone()).unwrap().summary.title,
            c.recent_pages(10).len(),
            c.search("riemann".into(), false).len(),
            c.heft_page(heft, hp).unwrap().strokes.len(),
            c.file(file).unwrap().unwrap().bytes,
            c.conflict_count(),
            c.storage_check().unwrap().ok,
        )
    });
    release.send(()).unwrap();
    writer.join().unwrap();

    assert_eq!(title, "Analysis");
    assert_eq!(recent, 2);
    assert_eq!(hits, 1);
    assert_eq!(strokes, 1);
    assert_eq!(bytes, [1, 2, 3]);
    assert_eq!(conflicts, 0);
    assert!(check);
}

#[test]
fn eigene_aenderung_ist_sofort_sichtbar() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let heft = core.create_heft("Heft".into(), None, None).unwrap();
    let hp = core.heft_page_ids(heft.clone())[0].clone();
    for i in 0..50 {
        let id = core.create_page(format!("Seite {i}"), String::new(), None, None).unwrap();
        assert_eq!(core.page(id.clone()).unwrap().summary.title, format!("Seite {i}"));
        core.update_page(id.clone(), Some(format!("Neu {i}")), None).unwrap();
        assert_eq!(core.page(id).unwrap().summary.title, format!("Neu {i}"));
        core.heft_add_stroke(
            heft.clone(),
            hp.clone(),
            "pen".into(),
            "#111".into(),
            2.0,
            vec![0.0, 0.0, 0.5, 5.0, 5.0, 0.5],
        )
        .unwrap();
        assert_eq!(core.heft_page(heft.clone(), hp.clone()).unwrap().strokes.len(), i + 1);
    }
}

#[test]
fn schnappschuss_bleibt_beim_aendern_unveraendert() {
    let core = ImpalaCore::open_in_memory().unwrap();
    let note = core.create_page("Alt".into(), "alt".into(), None, None).unwrap();
    let heft = core.create_heft("Heft".into(), None, None).unwrap();
    let first = core.heft_page_ids(heft.clone())[0].clone();
    let second = core.heft_add_page(heft.clone(), None, None).unwrap();
    core.heft_add_stroke(
        heft.clone(),
        first.clone(),
        "pen".into(),
        "#111".into(),
        2.0,
        vec![0.0, 0.0, 0.5, 5.0, 5.0, 0.5],
    )
    .unwrap();
    let before = core.read();

    core.update_page(note.clone(), Some("Neu".into()), Some("neu".into())).unwrap();
    core.heft_add_stroke(
        heft.clone(),
        second.clone(),
        "pen".into(),
        "#222".into(),
        2.0,
        vec![1.0, 1.0, 0.5, 6.0, 6.0, 0.5],
    )
    .unwrap();
    core.create_page("Weitere".into(), String::new(), None, None).unwrap();
    let after = core.read();

    let state = before.model.state();
    assert_eq!(state.pages.get(&note).unwrap().title(), "Alt", "alter Stand bleibt");
    assert_eq!(state.pages.len(), 2);
    let old_doc = state.hefte.get(&heft).unwrap();
    assert!(old_doc.pages[1].strokes.is_empty());
    assert_eq!(after.model.state().pages.get(&note).unwrap().title(), "Neu");
    assert_eq!(after.model.state().pages.len(), 3);
    let new_doc = after.model.state().hefte.get(&heft).unwrap();
    assert_eq!(new_doc.pages[1].strokes.len(), 1);
    // Die nicht berührte Heftseite teilen sich beide Stände (nichts kopiert).
    assert!(impala_model::Shared::ptr_eq(&old_doc.pages[0], &new_doc.pages[0]));
    assert!(!impala_model::Shared::ptr_eq(&old_doc.pages[1], &new_doc.pages[1]));
}

/// Härtetest: Ein Thread schreibt (Seiten, Striche, Checkpoints), mehrere lesen dauernd. Jeder
/// gelesene Stand ist ganz (Seitenzahl wächst nur), und kein Lesen dauert auch nur annähernd so
/// lange wie ein Schreibvorgang unter der Sperre.
#[test]
fn paralleles_schreiben_und_lesen() {
    let db = TempDb::new("parallel");
    let core = ImpalaCore::open(db.path.clone()).unwrap();
    let heft = core.create_heft("Heft".into(), None, None).unwrap();
    let hp = core.heft_page_ids(heft.clone())[0].clone();

    let writer = {
        let core = Arc::clone(&core);
        let (heft, hp) = (heft.clone(), hp.clone());
        thread::spawn(move || {
            for i in 0..200 {
                core.create_page(format!("P{i}"), "x".repeat(200), None, None).unwrap();
                core.heft_add_stroke(
                    heft.clone(),
                    hp.clone(),
                    "pen".into(),
                    "#111".into(),
                    2.0,
                    vec![0.0, 0.0, 0.5, 5.0, 5.0, 0.5],
                )
                .unwrap();
                if i % 50 == 0 {
                    core.save_checkpoint().unwrap();
                }
            }
        })
    };
    let readers: Vec<_> = (0..3)
        .map(|_| {
            let core = Arc::clone(&core);
            let (heft, hp) = (heft.clone(), hp.clone());
            thread::spawn(move || {
                let (mut last_pages, mut last_strokes, mut slowest) = (0, 0, Duration::ZERO);
                for _ in 0..400 {
                    let t = Instant::now();
                    let pages = core.recent_pages(u32::MAX).len();
                    let strokes = core.heft_page(heft.clone(), hp.clone()).unwrap().strokes.len();
                    slowest = slowest.max(t.elapsed());
                    assert!(pages >= last_pages, "Seitenzahl ging zurück");
                    assert!(strokes >= last_strokes, "Strichzahl ging zurück");
                    (last_pages, last_strokes) = (pages, strokes);
                }
                slowest
            })
        })
        .collect();
    writer.join().unwrap();
    for r in readers {
        let slowest = r.join().unwrap();
        assert!(slowest < Duration::from_secs(1), "Lesen dauerte {slowest:?}");
    }
    assert_eq!(core.recent_pages(u32::MAX).len(), 201);
    assert_eq!(core.heft_page(heft, hp).unwrap().strokes.len(), 200);
}
