//! Titel für die Karte umbrechen: überall gleich, statt in jeder Oberfläche nach Schriftbreite.

const LINE: usize = 19;

/// Höchstens zwei Zeilen; was nicht passt, endet auf „…“.
pub fn wrap(title: &str) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut words = title.split_whitespace();
    while let Some(word) = words.next() {
        let line = lines.last().map_or(0, |l| l.chars().count());
        let len = word.chars().count();
        if line == 0 || line + 1 + len <= LINE {
            push_word(&mut lines, word);
        } else if lines.len() < 2 {
            lines.push(String::new());
            push_word(&mut lines, word);
        } else {
            let rest = [word].into_iter().chain(words.by_ref()).collect::<Vec<_>>().join(" ");
            push_word(&mut lines, &rest);
        }
    }
    for line in &mut lines {
        if line.chars().count() > LINE {
            let cut: String = line.chars().take(LINE - 1).collect();
            *line = format!("{}…", cut.trim_end());
        }
    }
    lines
}

fn push_word(lines: &mut [String], word: &str) {
    if let Some(line) = lines.last_mut() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn hoechstens_zwei_zeilen() {
        assert_eq!(wrap("Kettenregel"), ["Kettenregel"]);
        assert_eq!(wrap("Satz über implizite Funktionen"), ["Satz über implizite", "Funktionen"]);
        assert_eq!(
            wrap("Partielle Integration und Substitution im Mehrdimensionalen"),
            ["Partielle", "Integration und Su…"]
        );
        assert_eq!(wrap("Donaudampfschifffahrtsgesellschaft"), ["Donaudampfschifffa…"]);
        assert_eq!(wrap("  "), [""]);
    }
}
