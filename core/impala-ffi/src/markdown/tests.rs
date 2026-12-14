use super::*;

const MD: &str = "# Titel\n\
\n\
Ein Absatz\n\
\n\
- eins\n\
- zwei\n\
\n\
- [x] erledigt\n\
- [ ] offen\n\
\n\
```rust\n\
fn main() {}\n\
```\n\
\n\
| a | b |\n\
| --- | --- |\n\
| 1 | 2 |\n\
\n\
> [!blue] Hinweis\n\
> Inhalt im Kasten\n\
\n\
<details>\n\
<summary>Mehr</summary>\n\
\n\
Versteckt\n\
\n\
</details>\n";

#[test]
fn rundreise_entspricht_normalize() {
    let blocks = markdown_to_blocks(MD.to_owned());
    assert_eq!(blocks_to_markdown(blocks), impala_markdown::normalize(MD));
}

#[test]
fn todo_kommt_als_abgehakt_an() {
    let blocks = markdown_to_blocks("- [x] erledigt\n- [ ] offen".to_owned());
    assert!(matches!(
        &blocks[0].kind,
        MdBlockKind::ListItem { style: MdListStyle::Todo { checked: true }, text, .. } if text == "erledigt"
    ));
    assert!(matches!(&blocks[1].kind, MdBlockKind::ListItem { style: MdListStyle::Todo { checked: false }, .. }));
}

#[test]
fn kind_bloecke_sind_verschachtelt() {
    let blocks = markdown_to_blocks(MD.to_owned());
    let callout = blocks.iter().find_map(|b| match &b.kind {
        MdBlockKind::Callout { children, .. } => Some(children),
        _ => None,
    });
    assert!(callout.is_some_and(|c| !c.is_empty()));
    let toggle = blocks.iter().find_map(|b| match &b.kind {
        MdBlockKind::Toggle { children, .. } => Some(children),
        _ => None,
    });
    assert!(toggle.is_some_and(|c| !c.is_empty()));
}

#[test]
fn ids_sind_eindeutig_und_farben_bleiben() {
    let blocks = markdown_to_blocks("- a\n- b".to_owned());
    assert_eq!(blocks.len(), 2);
    assert_ne!(blocks[0].id, blocks[1].id);
    assert!(blocks.iter().all(|b| b.text_color.is_none() && b.bg_color.is_none()));
}

#[test]
fn plain_text_ohne_markup() {
    assert_eq!(markdown_plain_text("# Titel\n\nText".to_owned()), "Titel\nText");
}

#[test]
fn klartext_eines_blocks_behaelt_tabellen() {
    let blocks = markdown_to_blocks("| a | b |\n| --- | --- |\n| 1 | 2 |".to_owned());
    assert_eq!(editor::md_plain_text(blocks[0].clone()), "a b\n1 2");
}
