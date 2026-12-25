use super::*;

#[test]
fn test_shortcut_type() {
    assert_eq!(shortcut_type("# Title"), Some((ShortcutType::H1, "Title".to_string())));
    assert_eq!(shortcut_type("- item"), Some((ShortcutType::Bullet, "item".to_string())));
    assert_eq!(shortcut_type("1. first"), Some((ShortcutType::Number, "first".to_string())));
    assert_eq!(shortcut_type("[ ] task"), Some((ShortcutType::Todo { checked: false }, "task".to_string())));
    assert_eq!(shortcut_type("> quote"), Some((ShortcutType::Quote, "quote".to_string())));
    assert_eq!(shortcut_type("```rust"), Some((ShortcutType::Code, "rust".to_string())));
    assert_eq!(shortcut_type("normal"), None);
}

#[test]
fn test_convert_block() {
    let b = Block::new("123".to_string(), BlockKind::Paragraph { text: "Hello".to_string() });
    let conv = convert_block(&b, "h1");
    assert_eq!(conv.id, "123");
    assert!(matches!(conv.kind, BlockKind::Heading { level: HeadingLevel::H1, ref text } if text == "Hello"));
}

#[test]
fn umwandeln_verliert_nichts() {
    let mut n = 0;
    let mut uid = || {
        n += 1;
        format!("n{n}")
    };
    let table = Block::new(
        "t".into(),
        BlockKind::Table { rows: vec![vec!["a".into(), "b".into()], vec!["1".into(), "2".into()]] },
    );
    let p = turn_into(&table, "p", &mut uid);
    assert!(matches!(p.kind, BlockKind::Paragraph { ref text } if text == "a b\n1 2"));
    let code = Block::new("c".into(), BlockKind::Code { language: "rust".into(), text: "fn x() {}".into() });
    let t = turn_into(&code, "toggle", &mut uid);
    let BlockKind::Toggle { children, .. } = &t.kind else { panic!() };
    assert_eq!(t.id, "c");
    assert!(matches!(&children[0].kind, BlockKind::Code { text, .. } if text == "fn x() {}"));
    let toggle = Block::new(
        "g".into(),
        BlockKind::Toggle { summary: "Titel".into(), open: false, children: vec![code.clone()] },
    );
    let c = turn_into(&toggle, "callout", &mut uid);
    let BlockKind::Callout { children, .. } = &c.kind else { panic!() };
    assert_eq!(children.len(), 2);
    assert!(matches!(&children[1].kind, BlockKind::Code { .. }));
    let h = turn_into(&toggle, "h2", &mut uid);
    assert!(matches!(h.kind, BlockKind::Heading { ref text, .. } if text.starts_with("Titel")));
    let para = Block::new("p".into(), BlockKind::Paragraph { text: "x".into() });
    assert!(
        matches!(turn_into(&para, "code", &mut uid).kind, BlockKind::Code { ref language, .. } if language == "javascript")
    );
    assert!(matches!(turn_into(&para, "table", &mut uid).kind, BlockKind::Paragraph { .. }));
}

#[test]
fn unveraenderte_bloecke_behalten_ihre_id() {
    let mut n = 0;
    let mut uid = || {
        n += 1;
        format!("a{n}")
    };
    let old = crate::parse("# T\n\nEins\n\nZwei\n\nEins", &mut uid);
    let mut m = 0;
    let mut uid2 = || {
        m += 1;
        format!("b{m}")
    };
    let new = crate::parse("# T\n\nEins geändert\n\nZwei\n\nEins", &mut uid2);
    let ids: Vec<String> = keep_ids(&old, new).into_iter().map(|b| b.id).collect();
    assert_eq!(ids, ["a1", "b2", "a3", "a2"]);
}

#[test]
fn test_list_numbers() {
    let blocks = vec![
        Block::new("1".to_string(), BlockKind::List { style: ListStyle::Number, indent: 0, text: "A".to_string() }),
        Block::new("2".to_string(), BlockKind::List { style: ListStyle::Number, indent: 0, text: "B".to_string() }),
    ];
    let nums = list_numbers(&blocks);
    assert_eq!(nums, vec![("1".to_string(), 1), ("2".to_string(), 2)]);
}

#[test]
fn test_wrap_markers() {
    let (text, caret) = wrap_markers("Hello world", 0, 5, "**", "**");
    assert_eq!(text, "**Hello** world");
    assert_eq!(caret, 9);
    // Kursiv in einem fetten Wort: fett + kursiv statt Fett zu verlieren
    assert_eq!(wrap_markers("**Hallo**", 2, 7, "*", "*").0, "***Hallo***");
    assert_eq!(wrap_markers("***Hallo***", 3, 8, "*", "*").0, "**Hallo**");
    assert_eq!(wrap_markers("*Hallo*", 1, 6, "*", "*").0, "Hallo");
    assert_eq!(wrap_markers("***Hallo***", 3, 8, "**", "**").0, "*Hallo*");
}

/// Seite aus Markdown; IDs sind `a1`, `a2` … in Lesereihenfolge, neue Blöcke heißen `n1`, `n2` …
fn page(md: &str) -> Vec<Block> {
    let mut n = 0;
    crate::parse(md, &mut || {
        n += 1;
        format!("a{n}")
    })
}

/// ID des Blocks mit diesem Text, auch in Containern.
fn id_of(list: &[Block], text: &str) -> String {
    fn find<'a>(list: &'a [Block], text: &str) -> Option<&'a Block> {
        list.iter().find_map(|b| {
            if b.rich_text() == Some(text) {
                return Some(b);
            }
            b.child_lists().iter().find_map(|l| find(l, text))
        })
    }
    find(list, text).map(|b| b.id.clone()).unwrap_or_else(|| panic!("„{text}“ fehlt"))
}

/// Befehl ausführen; liefert Markdown danach und den Caret.
fn run(list: &mut Vec<Block>, cmd: EditCommand) -> (String, Option<Focus>) {
    let before = list.clone();
    let mut n = 0;
    let out = apply(list, &cmd, &mut || {
        n += 1;
        format!("n{n}")
    });
    assert_eq!(out.changed, *list != before, "`changed` stimmt nicht: {cmd:?}");
    (crate::serialize(list), out.focus)
}

fn enter(list: &mut Vec<Block>, text: &str, at: usize) -> (String, Option<Focus>) {
    let id = id_of(list, text);
    run(
        list,
        EditCommand::Split { id, lines: vec![text[..at].into(), text[at..].into()], tail: len16(&text[at..]) as u32 },
    )
}

fn backspace_in(list: &mut Vec<Block>, text: &str) -> (String, Option<Focus>) {
    let id = id_of(list, text);
    run(list, EditCommand::Backspace { id })
}

fn at(f: &Option<Focus>) -> (&str, FocusAt, u32) {
    let f = f.as_ref().expect("Caret erwartet");
    (&f.id, f.at, f.offset)
}

#[test]
fn enter_teilt_und_setzt_listen_fort() {
    let (md, f) = enter(&mut page("- [x] eins zwei"), "eins zwei", 5);
    assert_eq!(md, "- [x] eins \n- [ ] zwei");
    assert_eq!(at(&f), ("n1", FocusAt::Offset, 0));
    assert_eq!(enter(&mut page("# Titel Rest"), "Titel Rest", 6).0, "# Titel \n\nRest");
}

#[test]
fn enter_am_anfang_laesst_den_block_stehen() {
    let (md, f) = enter(&mut page("- [x] fertig"), "fertig", 0);
    assert_eq!(md, "- [ ] \n- [x] fertig");
    assert_eq!(at(&f), ("a1", FocusAt::Offset, 0));
}

#[test]
fn enter_in_leerer_liste_rueckt_erst_aus() {
    let mut p = page("- eins\n  - zwei");
    let id = p[1].id.clone();
    p[1].set_rich_text(String::new());
    let cmd = EditCommand::Split { id, lines: vec![String::new(), String::new()], tail: 0 };
    assert_eq!(run(&mut p, cmd.clone()).0, "- eins\n- ");
    run(&mut p, cmd);
    assert!(matches!(p[1].kind, BlockKind::Paragraph { .. }));
}

#[test]
fn enter_im_leeren_letzten_absatz_verlaesst_den_callout() {
    let mut p = page("> [!blue]\n> eins\n\nEnde");
    let BlockKind::Callout { children, .. } = &mut p[0].kind else { panic!() };
    children.push(Block::paragraph("leer".into(), String::new()));
    let (_, f) =
        run(&mut p, EditCommand::Split { id: "leer".into(), lines: vec![String::new(), String::new()], tail: 0 });
    assert_eq!(p.iter().map(|b| b.id.as_str()).nth(1), Some("leer"));
    assert_eq!(p[0].child_lists()[0].len(), 1);
    assert_eq!(at(&f), ("leer", FocusAt::Offset, 0));
}

#[test]
fn eingefuegte_zeilen_mit_caret_vor_dem_rest() {
    let mut p = page("- a");
    let lines = vec!["a1".into(), "b".into(), "c😀rest".into()];
    let (md, f) = run(&mut p, EditCommand::Split { id: "a1".into(), lines, tail: 4 });
    assert_eq!(md, "- a1\n- b\n- c😀rest");
    assert_eq!(at(&f), ("n2", FocusAt::Offset, 3));
}

#[test]
fn ruecktaste_verschmilzt_text() {
    let (md, f) = backspace_in(&mut page("Hallo 😀\n\nWelt"), "Welt");
    assert_eq!(md, "Hallo 😀Welt");
    assert_eq!(at(&f), ("a1", FocusAt::Join, 8));
    assert_eq!(backspace_in(&mut page("- eins\n- zwei"), "zwei").0, "- einszwei");
    assert_eq!(backspace_in(&mut page("- eins\n  - zwei"), "zwei").0, "- eins\n- zwei");
    assert_eq!(backspace_in(&mut page("Text\n\n## Titel"), "Titel").0, "Text\n\nTitel");
}

#[test]
fn ruecktaste_im_ersten_block_tut_nichts() {
    assert_eq!(backspace_in(&mut page("# Titel"), "Titel"), ("# Titel".into(), None));
}

#[test]
fn ruecktaste_zieht_text_nie_in_struktur() {
    let (md, f) = backspace_in(&mut page("---\n\nText"), "Text");
    assert_eq!((md.as_str(), at(&f).1), ("---\n\nText", FocusAt::Select));
    let (md, f) = backspace_in(&mut page("```js\nx\n```\n\nText"), "Text");
    assert_eq!((md.as_str(), at(&f).1), ("```js\nx\n```\n\nText", FocusAt::Inside));
    // Leerer Absatz verschwindet
    let mut p = page("---\n\nText");
    p[1].set_rich_text(String::new());
    assert_eq!(run(&mut p, EditCommand::Backspace { id: "a2".into() }).0, "---");
}

#[test]
fn ruecktaste_im_container_waehlt_ihn_nicht_ueber_ein_bild_aus() {
    let mut p = page("> [!blue]\n> ![x](img:1)\n>\n> Text");
    let before = p.clone();
    assert_eq!(backspace_in(&mut p, "Text").1, None);
    assert_eq!(p, before);
}

#[test]
fn ruecktaste_am_anfang_eines_toggles_geht_in_den_titel() {
    let mut p = page("<details>\n<summary>Mehr</summary>\n\nText\n\n</details>");
    let f = backspace_in(&mut p, "Text").1;
    assert_eq!(at(&f), (p[0].id.as_str(), FocusAt::Summary, 0));
}

#[test]
fn entf_haengt_den_naechsten_text_an() {
    let (md, f) = run(&mut page("a\n\n# b"), EditCommand::MergeNext { id: "a1".into() });
    assert_eq!(md, "ab");
    assert_eq!(at(&f), ("a1", FocusAt::Join, 1));
    let (md, f) = run(&mut page("a\n\n---"), EditCommand::MergeNext { id: "a1".into() });
    assert_eq!((md.as_str(), at(&f).1), ("a\n\n---", FocusAt::Select));
}

#[test]
fn einruecken_nur_unter_einem_listenpunkt() {
    let tab = |md: &str, id: &str, delta| run(&mut page(md), EditCommand::Indent { id: id.into(), delta }).0;
    assert_eq!(tab("- a\n- b", "a2", 1), "- a\n  - b");
    assert_eq!(tab("- a\n  - b", "a2", 1), "- a\n  - b");
    assert_eq!(tab("- a", "a1", 1), "- a");
    assert_eq!(tab("Text\n\n- b", "a2", 1), "Text\n\n- b");
    assert_eq!(tab("- a\n  - b", "a2", -1), "- a\n- b");
}

#[test]
fn verschieben_duplizieren_loeschen() {
    assert_eq!(run(&mut page("a\n\nb"), EditCommand::Move { id: "a2".into(), delta: -1 }).0, "b\n\na");
    assert_eq!(run(&mut page("a\n\nb"), EditCommand::Move { id: "a2".into(), delta: 1 }).0, "a\n\nb");
    let place = |id: &str, before: Option<&str>| {
        run(&mut page("a\n\nb\n\nc"), EditCommand::Place { id: id.into(), before: before.map(str::to_owned) }).0
    };
    assert_eq!(place("a1", None), "b\n\nc\n\na");
    assert_eq!(place("a1", Some("a3")), "b\n\na\n\nc");
    assert_eq!(place("a3", Some("a1")), "c\n\na\n\nb");
    assert_eq!(place("a2", Some("a3")), "a\n\nb\n\nc");
    assert_eq!(place("a2", Some("fehlt")), "a\n\nb\n\nc");
    let mut p = page("> [!blue]\n> eins");
    let id = p[0].id.clone();
    run(&mut p, EditCommand::Duplicate { id });
    assert_eq!(p.len(), 2);
    assert_ne!(p[0].child_lists()[0][0].id, p[1].child_lists()[0][0].id);
    let (_, f) = run(&mut page("a\n\nb"), EditCommand::Delete { id: "a2".into() });
    assert_eq!(at(&f), ("a1", FocusAt::End, 0));
    // Der letzte Block eines Callouts hinterlässt einen leeren Absatz.
    let mut p = page("> [!blue]\n> eins");
    let id = id_of(&p, "eins");
    run(&mut p, EditCommand::Delete { id });
    assert_eq!(p[0].child_lists()[0].len(), 1);
}
