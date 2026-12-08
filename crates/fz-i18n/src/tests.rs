//! Tests: Platzhalter, Zahlen, Sprachwahl und die Vollständigkeit der Tabellen (Suche im ganzen
//! Arbeitsbereich nach `tr("…")`, `trf!("…")`, `trc("…", "…")` und `n_("…")`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::*;

#[test]
fn placeholders_fill_and_reorder() {
    assert_eq!(fill("{} von {}", &[&1, &2]), "1 von 2");
    assert_eq!(fill("{1} of {0}", &[&1, &2]), "2 of 1");
    assert_eq!(fill("{{x}} {}", &[&"a"]), "{x} a");
    assert_eq!(fill("e^{iκ|z|²} + c", &[]), "e^{iκ|z|²} + c");
    assert_eq!(fill("fehlt {}", &[]), "fehlt {0}");
    assert_eq!(placeholder_signature("{} und {}"), placeholder_signature("{1} and {0}"));
    assert_ne!(placeholder_signature("{} und {}"), placeholder_signature("{} only"));
    assert_eq!(placeholder_signature("z²·e^{iκ|z|²}").1, vec!["{iκ|z|²}".to_string()]);
}

#[test]
fn numbers_follow_language() {
    with_lang(Lang::De, || {
        assert_eq!(dec(1.25, 1), "1,2");
        assert_eq!(thousands(1_234_567), "1.234.567");
        assert_eq!(thousands_i(-1234), "−1.234");
        assert_eq!(times_sign(), "·");
    });
    with_lang(Lang::En, || {
        assert_eq!(dec(1.25, 1), "1.2");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
        assert_eq!(localize_decimal("0.5"), "0.5");
        assert_eq!(times_sign(), "×");
    });
}

#[test]
fn language_choice() {
    assert_eq!(Lang::from_locale("de-DE"), Lang::De);
    assert_eq!(Lang::from_locale("de_AT.UTF-8"), Lang::De);
    assert_eq!(Lang::from_locale("DE-ch"), Lang::De);
    assert_eq!(Lang::from_locale("en-US"), Lang::En);
    assert_eq!(Lang::from_locale("fr-FR"), Lang::En);
    assert_eq!(Lang::from_locale(""), Lang::En);
    assert_eq!(Lang::from_code(" EN "), Some(Lang::En));
    assert_eq!(Lang::from_code("de"), Some(Lang::De));
    assert_eq!(Lang::from_code("fr"), None);
    // Thread-eigene Sprache überdeckt die gemeinsame und wird danach zurückgesetzt
    with_lang(Lang::En, || {
        assert_eq!(lang(), Lang::En);
        with_lang(Lang::De, || assert_eq!(lang(), Lang::De));
        assert_eq!(lang(), Lang::En);
    });
    let _ = system_lang();
}

// ------------------------------------------------------------------------------------------------
// Vollständigkeit der Tabellen

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Tr,
    Trf,
    Trc,
    Mark,
}

#[derive(Debug)]
struct Use {
    file: String,
    line: usize,
    kind: Kind,
    ctx: Option<String>,
    key: String,
}

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Quelltext ohne Kommentare (durch Leerzeichen ersetzt, Zeilenumbrüche bleiben); Zeichenketten bleiben.
fn strip_comments(src: &str) -> Vec<char> {
    let c: Vec<char> = src.chars().collect();
    let mut out = c.clone();
    let mut i = 0;
    let blank = |out: &mut Vec<char>, a: usize, b: usize| {
        for ch in out.iter_mut().take(b).skip(a) {
            if *ch != '\n' {
                *ch = ' ';
            }
        }
    };
    while i < c.len() {
        match c[i] {
            '/' if c.get(i + 1) == Some(&'/') => {
                let s = i;
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
                blank(&mut out, s, i);
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let s = i;
                let mut depth = 0;
                while i < c.len() {
                    if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
                blank(&mut out, s, i);
            }
            'r' if (c.get(i + 1) == Some(&'"') || c.get(i + 1) == Some(&'#'))
                && (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_')) =>
            {
                // Rohtext r"…" / r#"…"#
                let mut j = i + 1;
                let mut hashes = 0;
                while c.get(j) == Some(&'#') {
                    hashes += 1;
                    j += 1;
                }
                if c.get(j) != Some(&'"') {
                    i += 1;
                    continue;
                }
                j += 1;
                loop {
                    if j >= c.len() {
                        break;
                    }
                    if c[j] == '"' && (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    j += 1;
                }
                i = j;
            }
            '"' => {
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            '\'' => {
                // Zeichenliteral ('"', '\'', '\u{…}') oder Lebensdauer ('a)
                if c.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else if c.get(i + 1) == Some(&'\\') {
                    let mut j = i + 2;
                    while j < c.len() && j < i + 12 && c[j] != '\'' {
                        j += 1;
                    }
                    i = j + 1;
                } else {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// Liest ein Zeichenketten-Literal ab `c[i]` (`"…"`, `r"…"`, `r#"…"#`). Rückgabe: Inhalt und Ende.
fn read_literal(c: &[char], mut i: usize) -> Option<(String, usize)> {
    if c.get(i) == Some(&'r') {
        let mut j = i + 1;
        let mut hashes = 0;
        while c.get(j) == Some(&'#') {
            hashes += 1;
            j += 1;
        }
        if c.get(j) != Some(&'"') {
            return None;
        }
        j += 1;
        let start = j;
        while j < c.len() {
            if c[j] == '"' && (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#')) {
                return Some((c[start..j].iter().collect(), j + 1 + hashes));
            }
            j += 1;
        }
        return None;
    }
    if c.get(i) != Some(&'"') {
        return None;
    }
    i += 1;
    let mut s = String::new();
    while i < c.len() {
        match c[i] {
            '"' => return Some((s, i + 1)),
            '\\' => {
                i += 1;
                match c.get(i)? {
                    'n' => s.push('\n'),
                    'r' => s.push('\r'),
                    't' => s.push('\t'),
                    '0' => s.push('\0'),
                    '\\' => s.push('\\'),
                    '"' => s.push('"'),
                    '\'' => s.push('\''),
                    'x' => {
                        let h: String = c[i + 1..i + 3].iter().collect();
                        s.push(u8::from_str_radix(&h, 16).ok()? as char);
                        i += 2;
                    }
                    'u' => {
                        let close = (i..c.len()).find(|&k| c[k] == '}')?;
                        let h: String = c[i + 2..close].iter().collect();
                        s.push(char::from_u32(u32::from_str_radix(&h, 16).ok()?)?);
                        i = close;
                    }
                    '\n' | '\r' => {
                        // Zeilenfortsetzung: Umbruch und folgende Leerzeichen fallen weg
                        while i + 1 < c.len() && c[i + 1].is_whitespace() {
                            i += 1;
                        }
                    }
                    other => s.push(*other),
                }
                i += 1;
            }
            ch => {
                s.push(ch);
                i += 1;
            }
        }
    }
    None
}

fn skip_ws(c: &[char], mut i: usize) -> usize {
    while i < c.len() && c[i].is_whitespace() {
        i += 1;
    }
    i
}

/// Alle Aufrufe mit festem Schlüssel in einer Datei.
fn scan(file: &str, src: &str, out: &mut Vec<Use>) {
    let c = strip_comments(src);
    let line_of = |pos: usize| c[..pos].iter().filter(|&&ch| ch == '\n').count() + 1;
    let pats: [(&str, Kind); 4] = [("tr(", Kind::Tr), ("trf!(", Kind::Trf), ("trc(", Kind::Trc), ("n_(", Kind::Mark)];
    let mut i = 0;
    while i < c.len() {
        let prev_ok = i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_');
        let mut hit = None;
        if prev_ok {
            for (p, k) in pats {
                let pc: Vec<char> = p.chars().collect();
                if c[i..].starts_with(&pc) {
                    hit = Some((pc.len(), k));
                    break;
                }
            }
        }
        let Some((len, kind)) = hit else {
            i += 1;
            continue;
        };
        let at = skip_ws(&c, i + len);
        let line = line_of(i);
        if let Some((first, end)) = read_literal(&c, at) {
            if kind == Kind::Trc {
                let j = skip_ws(&c, end);
                if c.get(j) == Some(&',')
                    && let Some((key, _)) = read_literal(&c, skip_ws(&c, j + 1))
                {
                    out.push(Use { file: file.into(), line, kind, ctx: Some(first), key });
                }
            } else {
                out.push(Use { file: file.into(), line, kind, ctx: None, key: first });
            }
            i = end;
        } else {
            i += len;
        }
    }
}

/// Alle Aufrufe im Arbeitsbereich (außer in diesem Crate).
fn all_uses() -> Vec<Use> {
    let root = workspace();
    let mut files = Vec::new();
    rs_files(&root.join("crates"), &mut files);
    let mut uses = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        if rel.starts_with("crates/fz-i18n/") {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        scan(&rel, &src, &mut uses);
    }
    uses
}

/// Quellenangaben der mitgelieferten Orte (werden beim Anzeigen mit `tr` übersetzt).
fn place_sources() -> HashSet<String> {
    let p = workspace().join("crates/fz-app/data/orte.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r.get("source").and_then(|s| s.as_str()).map(str::to_string))
        .collect()
}

/// Englische Texte dürfen keine deutschen Sonderzeichen enthalten (vergessene Übersetzung), außer
/// in Eigennamen.
fn looks_german(en: &str) -> bool {
    const NAMES: &[&str] = &["Härkönen", "Sierpiński", "Mandelbrot-Menge"];
    let mut s = en.to_string();
    for n in NAMES {
        s = s.replace(n, "");
    }
    s.chars().any(|ch| matches!(ch, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü' | 'ß' | '„' | '‚'))
}

fn edge_ws(s: &str) -> (&str, &str) {
    let t = s.trim_start();
    let lead = &s[..s.len() - t.len()];
    let u = s.trim_end();
    let trail = &s[u.len()..];
    (lead, trail)
}

#[test]
fn tabellen_vollstaendig() {
    let uses = all_uses();
    assert!(uses.len() > 50, "zu wenige Aufrufe gefunden ({}) – Suche kaputt?", uses.len());

    let mut errors: Vec<String> = Vec::new();
    // Tabellen einlesen: doppelte Schlüssel nur mit gleicher Übersetzung
    let mut plain: HashMap<&str, (&str, &str)> = HashMap::new();
    let mut ctx: HashMap<(&str, &str), (&str, &str)> = HashMap::new();
    for (file, t, c) in en::NAMED {
        for (k, v) in t.iter() {
            if let Some((f0, v0)) = plain.insert(k, (file, v))
                && v0 != *v
            {
                errors.push(format!("„{k}“: verschiedene Übersetzungen in en/{f0}.rs („{v0}“) und en/{file}.rs („{v}“)"));
            }
        }
        for (cx, k, v) in c.iter() {
            if let Some((f0, v0)) = ctx.insert((cx, k), (file, v))
                && v0 != *v
            {
                errors.push(format!("[{cx}] „{k}“: verschiedene Übersetzungen in en/{f0}.rs und en/{file}.rs („{v}“)"));
            }
        }
    }
    // Jeder Eintrag: nicht leer, gleiche Platzhalter, gleiche Leerzeichen am Rand, nicht deutsch
    let mut check_entry = |where_: String, k: &str, v: &str| {
        if !k.trim().is_empty() && v.trim().is_empty() {
            errors.push(format!("{where_}: leere Übersetzung"));
        }
        if placeholder_signature(k) != placeholder_signature(v) {
            errors.push(format!("{where_}: Platzhalter passen nicht zu „{v}“"));
        }
        if edge_ws(k) != edge_ws(v) {
            errors.push(format!("{where_}: Leerzeichen am Anfang/Ende verschieden („{v}“)"));
        }
        if looks_german(v) {
            errors.push(format!("{where_}: englischer Text sieht deutsch aus: „{v}“"));
        }
    };
    for (k, (file, v)) in &plain {
        check_entry(format!("en/{file}.rs „{k}“"), k, v);
    }
    for ((cx, k), (file, v)) in &ctx {
        check_entry(format!("en/{file}.rs [{cx}] „{k}“"), k, v);
    }

    // Jeder Aufruf hat einen Eintrag
    let mut used: HashSet<&str> = HashSet::new();
    let mut used_ctx: HashSet<(&str, &str)> = HashSet::new();
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for u in &uses {
        match &u.ctx {
            Some(cx) => {
                used_ctx.insert((cx.as_str(), u.key.as_str()));
                if !ctx.contains_key(&(cx.as_str(), u.key.as_str())) {
                    missing.entry(u.file.clone()).or_default().push(format!("{}: trc(\"{cx}\", {:?})", u.line, u.key));
                }
            }
            None => {
                used.insert(u.key.as_str());
                if !plain.contains_key(u.key.as_str()) {
                    let call = match u.kind {
                        Kind::Tr => "tr",
                        Kind::Trf => "trf!",
                        Kind::Mark => "n_",
                        Kind::Trc => "trc",
                    };
                    missing.entry(u.file.clone()).or_default().push(format!("{}: {call}({:?})", u.line, u.key));
                }
            }
        }
    }
    for (file, list) in &missing {
        errors.push(format!("{file}: {} Texte ohne englischen Eintrag:\n    {}", list.len(), list.join("\n    ")));
    }
    // Verwaiste Einträge (kein Aufruf mehr; Ausnahme: Quellenangaben aus orte.json)
    let sources = place_sources();
    let mut orphans: Vec<String> = plain
        .iter()
        .filter(|(k, _)| !used.contains(*k) && !sources.contains(**k))
        .map(|(k, (f, _))| format!("en/{f}.rs: {k:?}"))
        .collect();
    orphans.extend(ctx.keys().filter(|k| !used_ctx.contains(*k)).map(|(cx, k)| format!("[{cx}] {k:?}")));
    orphans.sort();
    if !orphans.is_empty() {
        errors.push(format!("{} verwaiste Einträge (kein Aufruf mehr):\n    {}", orphans.len(), orphans.join("\n    ")));
    }
    assert!(errors.is_empty(), "{} Probleme in den Sprachtabellen:\n{}", errors.len(), errors.join("\n"));
}

#[test]
fn scanner_finds_calls() {
    let src = r##"
        // tr("Kommentar") zählt nicht
        let a = tr("Datei");
        let b = trf!("{} von {}", x, y);
        let c = fz_i18n::trc("relief", "Stärke");
        const D: &str = n_("Nachtgold");
        let e = tr(r#"roh "x""#);
        let f = str("nein");
        let g = tr(
            "über \
             zwei Zeilen",
        );
        let h = '"'; let i = tr("nach Zeichen");
        let j = tr(name);
    "##;
    let mut u = Vec::new();
    scan("x.rs", src, &mut u);
    let keys: Vec<(&str, Option<&str>)> = u.iter().map(|u| (u.key.as_str(), u.ctx.as_deref())).collect();
    assert_eq!(
        keys,
        vec![
            ("Datei", None),
            ("{} von {}", None),
            ("Stärke", Some("relief")),
            ("Nachtgold", None),
            ("roh \"x\"", None),
            ("über zwei Zeilen", None),
            ("nach Zeichen", None),
        ]
    );
    assert_eq!(u[0].line, 3);
}
