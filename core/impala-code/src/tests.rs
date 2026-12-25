use super::*;

/// Läufe lesbar machen: `k‹def› t‹fib›(…)`. Buchstabe = Farbgruppe.
fn show(language: &str, text: &str) -> String {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let part = |a: u32, b: u32| String::from_utf16(&utf16[a as usize..b as usize]).expect("Lauf auf Zeichengrenze");
    let (mut out, mut at) = (String::new(), 0);
    for r in code_runs(language, text) {
        assert!(r.start >= at && r.end > r.start, "Läufe steigen: {r:?}");
        out.push_str(&part(at, r.start));
        let mark = match r.token {
            Token::Keyword => 'k',
            Token::Title => 't',
            Token::Constant => 'c',
            Token::Text => 's',
            Token::Builtin => 'b',
            Token::Comment => '#',
            Token::Tag => 'n',
            Token::Section => 'h',
            Token::Bullet => '*',
            Token::Emphasis => 'i',
            Token::Strong => 'f',
            Token::Addition => '+',
            Token::Deletion => '-',
        };
        out.push_str(&format!("{mark}‹{}›", part(r.start, r.end)));
        at = r.end;
    }
    out + &part(at, utf16.len() as u32)
}

#[test]
fn python() {
    assert_eq!(show("py", "def fib(n):  # Größe 😀"), "k‹def› t‹fib›(n):  #‹# Größe 😀›");
    assert_eq!(show("python", "x = f\"a {n + 1} b\""), "x = s‹f\"a ›{n + c‹1›}s‹ b\"›");
    assert_eq!(show("python", "\"\"\"a\nb\"\"\" r'\\d' None"), "s‹\"\"\"a\nb\"\"\"› s‹r'\\d'› c‹None›");
    assert_eq!(show("python", "@cache\nre.compile(x)"), "c‹@cache›\nre.compile(x)");
}

#[test]
fn java() {
    assert_eq!(
        show("java", "public List<String> namen(int a) { return new Foo(a); }"),
        "k‹public› k‹List›<String> t‹namen›(k‹int› a) { k‹return› k‹new› t‹Foo›(a); }"
    );
    assert_eq!(show("java", "@Override int x = 1_0L;"), "c‹@Override› k‹int› c‹x› = c‹1_0L›;");
}

#[test]
fn c_family() {
    assert_eq!(
        show("c", "#include <stdio.h>\nint main(void) { foo(1); }"),
        "c‹#›k‹include›c‹ ›s‹<stdio.h>›\nk‹int› t‹main›(k‹void›) { foo(c‹1›); }"
    );
    assert_eq!(show("c++", "auto s = R\"x(a\"b)x\"; // z"), "k‹auto› s = s‹R\"x(a\"b)x\"›; #‹// z›");
    assert_eq!(show("c#", "[Flags]\nvar s = $\"a {b}\";"), "c‹[Flags]›\nk‹var› s = s‹$\"a ›{b}s‹\"›;");
}

#[test]
fn javascript() {
    assert_eq!(
        show("js", "const f = async (a) => `x ${a.length / 2}`;"),
        "k‹const› t‹f› = k‹async› (a) => s‹`x ›${a.length / c‹2›}s‹`›;"
    );
    assert_eq!(show("js", "x = /[/\"]+/g.test(y) / 2"), "x = s‹/[/\"]+/g›.t‹test›(y) / c‹2›");
    assert_eq!(
        show("jsx", "return <p className=\"a\">Don't {n + 1}</p>;"),
        "k‹return› <n‹p› c‹className›=s‹\"a\"›>Don't {n + c‹1›}</n‹p›>;"
    );
    assert_eq!(show("js", "if (a < b && c > d) {}"), "k‹if› (a < b && c > d) {}");
}

#[test]
fn rust_go_kotlin() {
    assert_eq!(
        show("rs", "impl<'a> P<'a> { fn neu() { println!(\"x\") } }"),
        "k‹impl›<b‹'a›> t‹P›<b‹'a›> { k‹fn› t‹neu›() { b‹println!›(s‹\"x\"›) } }"
    );
    assert_eq!(show("go", "func (s *T) Start() {}"), "k‹func› (s *T) t‹Start›() {}");
    assert_eq!(show("kt", "fun List<T>.neu() = \"a $b\""), "k‹fun› List<T>.t‹neu›() = s‹\"a ›c‹$b›s‹\"›");
}

#[test]
fn shell_and_sql() {
    assert_eq!(
        show("sh", "# a\nif [ $# -gt 1 ]; then echo \"$x\"; fi"),
        "#‹# a›\nk‹if› [ c‹$#› -gt 1 ]; k‹then› b‹echo› s‹\"›c‹$x›s‹\"›; k‹fi›"
    );
    assert_eq!(show("console", "$ ls -la\nif"), "c‹$ ›b‹ls› -la\nif");
    assert_eq!(show("SQL", "select COUNT(*) from t"), "k‹select› b‹COUNT›(c‹*›) k‹from› t");
}

#[test]
fn data_formats() {
    assert_eq!(show("json", "{\"a\": [\"b\", 1.5, true]}"), "{c‹\"a\"›: [s‹\"b\"›, c‹1.5›, k‹true›]}");
    assert_eq!(
        show("yml", "a: 1 # x\nb:\n  - run: |\n      c: d\n  - \"e: f\""),
        "c‹a:› c‹1› #‹# x›\nc‹b:›\n  *‹-› c‹run:› s‹|›\n      s‹c: d›\n  *‹-› s‹\"e: f\"›"
    );
    assert_eq!(show("toml", "[a.b]\nc = \"d\" # e"), "h‹[a.b]›\nc‹c› = s‹\"d\"› #‹# e›");
    assert_eq!(show("css", ".a:hover { color: #ff0; }"), "c‹.a›n‹:hover› { c‹color›: c‹#ff0›; }");
}

#[test]
fn markup() {
    assert_eq!(
        show("html", "<p class=\"a\">&amp;</p><script>let x;</script>"),
        "<n‹p› c‹class›=s‹\"a\"›>b‹&amp;›</n‹p›><n‹script›>k‹let› x;</n‹script›>"
    );
    assert_eq!(show("md", "# T\n- **a** `b`"), "h‹# T›\n*‹-› f‹**a**› #‹`b`›");
    assert_eq!(show("diff", "--- a\n-x\n+y\n z"), "#‹--- a›\n-‹-x›\n+‹+y›\n z");
}

#[test]
fn unknown_or_empty_language_stays_plain() {
    for language in ["", "text", "brainfuck", "mermaid"] {
        assert!(code_runs(language, "if (x) return 1;").is_empty());
    }
    assert!(code_runs("js", "").is_empty());
}

/// Unfertiger Code beim Tippen: jede Länge muss ohne Abbruch durchlaufen.
#[test]
fn every_prefix_is_accepted() {
    let samples = [
        "f(`a ${b(`c ${d}`)} ß`) /x[/]/ <A b={1}>é</A> /* ü",
        "r#\"a\"# b'\\'' '\\u{1F600}' R\"x(😀)x\" @\"\\\"\" $\"{a}\" #{b}",
        "<!-- ä --><style>a{b:url(ü)}</style><a b='ö' c=ä>&auml;",
        "a: 'ü\n- |\n   ß\n[x]\n\"\"\"é\n```ä\n![ö](ü)\n@@ -1 @@",
        "#define A \\\n \"ä\n$ $x ${ü} $(A) \\",
    ];
    let languages = "c cpp cs java kt swift go rs js ts json py rb php perl r lua sql sh make gql vb objc \
                     console pycon html md diff css yaml toml";
    for language in languages.split_whitespace() {
        for sample in samples {
            for (end, _) in sample.char_indices() {
                show(language, &sample[..end]);
            }
        }
    }
}

/// Lauter offene Klammern dürfen nicht quadratisch lange dauern.
#[test]
fn deep_nesting_is_bounded() {
    let text = "`${".repeat(3_000) + &"<a>{".repeat(3_000);
    show("js", &text);
}
