//! `sangam look FILE`: what is in a file. The work is done by the Sangam programs in `tools/`; this picks one,
//! and writes a CSV's columns into it, since a program has to name them.

use crate::rt::{file, scan};

/// The program to run, or why there is none.
pub fn program(path: &str) -> Result<String, String> {
    let (m, md) = file::Map::open(path, true).map_err(|e| format!("can't read `{}`: {}", path, crate::rt::io_text(&e)))?;
    if !md.is_file() {
        return Err(format!("`{}` isn't a file", path));
    }
    let b = m.bytes();
    let start = b.iter().position(|c| *c > b' ').unwrap_or(b.len());
    let first = String::from_utf8_lossy(&b[start..][..b[start..].iter().position(|c| *c == b'\n').unwrap_or(b.len() - start)]).trim_end().to_string();
    let json = include_str!("../tools/look_json.sgm");
    if let Some(one) = json_line(&first) {
        let more = b.len() > start + first.len() + 2;
        if one && more && b[start + first.len()..].iter().any(|c| *c > b' ') {
            return Ok(json.into());
        }
        // One document: an array of records, or a single one.
        let mut json = json.replace("in lines(path)", "in all").replacen("reads path {\n", "reads path {\n    let all = items(path)\n", 1);
        // Most of one object may be a list of records, as in GeoJSON. Then these are what to look at.
        let mut list = None;
        let _ = crate::rt::json::parts(&b[start..], &mut |k, v| {
            let records = v.starts_with(b"[") && v[1..].iter().find(|c| **c > b' ') == Some(&b'{');
            if let (Some(k), true) = (k.filter(|k| k.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_') && !k[0].is_ascii_digit()), records && v.len() > (b.len() - start) / 2) {
                list = Some(String::from_utf8_lossy(k).into_owned());
            }
        });
        let of = match &list {
            None => "[v for k, v in json_parts(s)] if s.starts_with(\"[\") else [s]".to_string(),
            Some(k) => {
                let line = "print(\"\\nflow r in json(\\\"{path}\\\", {types}) \\{ .. }\")";
                assert!(json.contains(line));
                json = json.replace(line, &format!("print(\"\\nfor d in json(\\\"{{path}}\\\", \\{{{}: [{{types}}]}}) \\{{ for r in d.{} \\{{ .. }} }}\")", k, k)).replace("{path}: {n} record{\"s\" if n != 1 else \"\"}", &format!("{{path}}: one object, with {{n}} records in its list `{}`", k));
                format!("[x for i, x in json_parts([v for k, v in json_parts(s) if k == \"{}\"][0])]", k)
            }
        };
        return Ok(format!("fn items(path: str) -> [str] {{\n    let s = read(path).trim()\n    return {}\n}}\n{}", of, json));
    }
    let (names, sep, _) = scan::csv_head(&b[start..]);
    let sep = Some(sep).filter(|_| names.len() > 1);
    let ending = path.trim_end_matches(".gz").rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let same = |s: char| {
        // Text with commas in it isn't a table unless its lines agree on how many there are.
        let n = scan::split_csv(&first, s).len();
        let text = String::from_utf8_lossy(&b[start..b.len().min(start + (1 << 16))]).into_owned();
        let v: Vec<&str> = text.lines().skip(1).take(20).collect();
        v.len() > 1 && v[..v.len() - 1].iter().all(|l| l.is_empty() || scan::split_csv(l.trim_end_matches('\r'), s).len() == n)
    };
    match sep {
        Some(s) if matches!(ending.as_str(), "csv" | "tsv") || !first.starts_with('[') && same(s) => Ok(table(&names)),
        None if ending == "csv" => Ok(table(&[first])),
        _ => Ok(include_str!("../tools/look_text.sgm").into()),
    }
}

/// Is this line a whole JSON value (true), the beginning of one (false), or something else, as in a log
/// whose lines start with `[INFO]` or `[2026-12-01 10:00:00]`?
fn json_line(l: &str) -> Option<bool> {
    let b = l.as_bytes();
    if !matches!(b.first(), Some(b'{' | b'[')) {
        return None;
    }
    let mut known = true;
    let r = crate::rt::json::parts(b, &mut |_, v| {
        let plain = !matches!(v.first(), Some(b'"' | b'{' | b'['));
        known &= !plain || matches!(v, b"true" | b"false" | b"null") || matches!(v[0], b'-' | b'0'..=b'9') && std::str::from_utf8(v).is_ok_and(|v| v.parse::<f64>().is_ok());
    });
    match r {
        _ if !known => None,
        Ok(()) => Some(true),
        // It goes on behind this line, perhaps in the middle of a value.
        Err(at) if at >= b.len() || matches!(b[at], b'"' | b'{' | b'[') => Some(false),
        Err(_) => None,
    }
}
#[test]
fn json_or_not() {
    for (l, want) in [
        ("{\"a\": 1}", Some(true)), ("[1, 2.5, null]", Some(true)), ("[", Some(false)), ("{\"a\": 1,", Some(false)), ("[{\"a\": [1, {", Some(false)), ("[{\"a\": 1}, ", Some(false)),
        ("[INFO] started", None), ("[INFO]", None), ("[    0.000000] Linux version 6", None), ("[2026-12-01 10:00:00] [main] up", None), ("[12:00:01] {\"a\": 1}", None), ("{name} is here", None), ("plain", None), ("", None),
    ] {
        assert_eq!(json_line(l), want, "{}", l);
    }
}

fn table(names: &[String]) -> String {
    let field = scan::spell;
    let ok = |i: usize| {
        let f = field(&names[i]);
        f.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && f.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') && names.iter().enumerate().all(|(k, n)| k == i || n.trim() != f && (names[i].trim() == f || field(n) != f))
    };
    let mut loops = String::new();
    let can: Vec<usize> = (0..names.len()).filter(|i| ok(*i)).collect();
    for (at, part) in can.chunks(48).enumerate() {
        let f: Vec<String> = part.iter().map(|i| field(&names[*i])).collect();
        let head = format!("r in csv(path, {{{}}}) {{\n", f.iter().map(|f| format!("{} = \"\"", f)).collect::<Vec<_>>().join(", "));
        let cells = format!("        for j, v in [{}] {{\n            let i = [{}][j]\n", f.iter().map(|f| format!("r.{}", f)).collect::<Vec<_>>().join(", "), part.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "));
        loops += &format!("    flow {}{}{}            if v == \"\" {{ by[i].empty += 1 }} else {{
                let f = v.float_or(inf)
                if f == inf {{
                    by[i].texts += 1
                    by[i].first min= v[:41]
                    by[i].last max= v[:41]
                    if sample and len(v) < 40 {{ seen[i][v] += 1 }}
                }} else {{
                    by[i].lo min= f
                    by[i].hi max= f
                    if v.contains(\".\") or v.contains(\"e\") {{ by[i].floats += 1 }} else {{ by[i].ints += 1 }}
                }}
            }}
        }}
    }}
", head, if at == 0 { "        n += 1\n" } else { "" }, format!("        let sample = hash({}) % 64 == 0\n{}", f.iter().step_by(f.len().div_ceil(4)).map(|f| format!("r.{}", f)).collect::<Vec<_>>().join(" + "), cells));
        loops += &format!("    for k, {}        if k == 5000 {{ break }}\n{}            if v != \"\" and len(v) < 40 {{ seen[i][v] += 1 }}\n        }}\n    }}\n", head, cells);
    }
    if can.is_empty() {
        loops = "    flow l in lines(path) { n += 1 }\n    n -= 1\n".into();
    }
    let quoted: Vec<String> = names.iter().map(|n| format!("r#\"{}\"#", n.replace("\"#", "\""))).collect();
    let fields: Vec<String> = (0..names.len()).map(|i| format!("\"{}\"", if ok(i) { field(&names[i]) } else { String::new() })).collect();
    include_str!("../tools/look_table.sgm").replace("FIELDS", &format!("[{}]", fields.join(", "))).replace("NAMES", &format!("[{}]", quoted.join(", "))).replace("    #LOOPS\n", &loops)
}
