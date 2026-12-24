use serde_json::json;

use super::calculate;

fn calc(expr: &str) -> String {
    let out = calculate(&json!({ "expression": expr }));
    out.get("result").or(out.get("error")).and_then(|v| v.as_str()).unwrap_or_default().to_owned()
}

/// Erwartete Werte: `math.format(math.evaluate(…), { precision: 12 })` mit math.js 15.2.0.
#[test]
fn rechnet_und_schreibt_wie_math_js() {
    for (expr, want) in [
        ("2/3", "0.666666666667"),
        ("123456", "1.23456e+5"),
        ("99999", "99999"),
        ("0.0001234", "1.234e-4"),
        ("0.1+0.2-0.3", "5.55111512313e-17"),
        ("a = 2; b = a*3; [a, b]", "[2, 6]"),
        ("a = 2\nb = 3", "[2, 3]"),
        ("f(x, y) = x^2 + y; f(2, 3)", "7"),
        ("fak(n) = n <= 1 ? 1 : n*fak(n-1); fak(10)", "3.6288e+6"),
        ("-2^2", "-4"),
        ("2^3^2", "512"),
        ("m = 2; v = 3; 1/2 m v^2", "9"),
        ("x = 3; 2x/4x", "0.5"),
        ("6/2(1+2)", "9"),
        ("5!", "120"),
        ("100+10%", "110"),
        ("-7%5", "3"),
        ("mod(-7, 3)", "2"),
        ("round(1.005, 2)", "1.01"),
        ("sqrt(-4)", "2i"),
        ("1/(2+3i)", "0.153846153846 - 0.230769230769i"),
        ("exp(i*pi)", "-1"),
        ("(-8)^(1/3)", "1 + 1.73205080757i"),
        ("sin(30 deg)", "0.5"),
        ("log(8, 2)", "3"),
        ("[1,2;3,4]*[5,6]", "[17, 39]"),
        ("[1,2,3]*[4,5,6]", "32"),
        ("inv([1,2;3,4])", "[[-2, 1], [1.5, -0.5]]"),
        ("det([1,2;3,4])", "-2"),
        ("lusolve([1,2;3,4],[5;6])", "[[-4], [4.5]]"),
        ("A = [1,2;3,4]; A[:,1]", "[1, 3]"),
        ("[1,2;3,4]'", "[[1, 3], [2, 4]]"),
        ("std([1,2,3,4])", "1.29099444874"),
        ("sum([1,2;3,4], 1)", "[4, 6]"),
        ("map([1,2,3], f(x) = x^2)", "[1, 4, 9]"),
        ("0:0.1:0.5", "[0, 0.1, 0.2, 0.3, 0.4, 0.5]"),
        ("{a: 1/3, b: [1, 2]}", "{\"a\": 0.333333333333, \"b\": [1, 2]}"),
        ("erf(2.5)", "0.999593047983"),
        ("gamma(5.5)", "52.3427777846"),
        ("3 > 2 and not (1 > 2)", "true"),
    ] {
        assert_eq!(calc(expr), want, "{expr}");
    }
}

#[test]
fn integral_kennt_die_variablen_der_rechnung() {
    assert_eq!(calc("a = 3; integrate(\"a*x^2\", \"x\", 0, 2)"), "8");
    assert_eq!(calc("integrate(sin(x), x, 0, pi)"), "2");
    let out = calculate(&json!({ "expression": "integrate(\"x\", \"x\", 0, 1)" }));
    assert!(out["note"].as_str().unwrap().contains("Simpson"), "{out}");
    assert!(calc("integrate(\"x\", \"x\", 0, Infinity)").contains("endliche"));
}

#[test]
fn fehler_nennen_den_grund() {
    for (expr, part) in [
        ("", "expression fehlt"),
        ("1 +", "unvollständig"),
        ("(1+2", "„)“ erwartet"),
        ("U * 2", "Unbekannter Name „U“"),
        ("5 cm to m", "Einheiten"),
        ("derivative(\"x^2\", \"x\")", "Unbekannte Funktion „derivative“"),
        ("[1,2,3][5]", "außerhalb von 1 bis 3"),
        ("inv([1,2;2,4])", "nicht invertierbar"),
        ("[1,2] + [1,2,3]", "passen nicht zusammen"),
        ("5 € * 2", "Unbekanntes Zeichen „€“"),
    ] {
        assert!(calc(expr).contains(part), "{expr}: {}", calc(expr));
    }
}

/// Der Ausdruck kommt vom Modell: Nichts davon darf hängen, den Speicher füllen oder den Stapel sprengen.
#[test]
fn ausufernde_ausdruecke_enden_mit_meldung() {
    let nested = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
    assert_eq!(calc(&nested(35)), "1");
    assert_eq!(calc(&("1".to_owned() + &"+1".repeat(1900))), "1901");
    for expr in [
        "f(n) = f(n+1) + 1; f(1)".to_owned(),
        "f(n) = n < 2 ? n : f(n-1) + f(n-2); f(60)".to_owned(),
        "1:1e9".to_owned(),
        "zeros(1e6, 1e6)".to_owned(),
        nested(5000),
        "-".repeat(3000) + "1",
        "1".to_owned() + &"+1".repeat(50_000),
        "1".to_owned() + &"!".repeat(3000),
    ] {
        let out = calc(&expr);
        assert!(out.starts_with("Rechenfehler"), "{}…: {out}", expr.chars().take(40).collect::<String>());
    }
    assert!(calc(&format!("a = [1]; {} a", "a = [a, a];".repeat(60))).ends_with("(gekürzt)"));
    assert!(calc(&format!("a = [1]; {} sum(a)", "a = [a, a];".repeat(60))).contains("zu aufwendig"));
}
