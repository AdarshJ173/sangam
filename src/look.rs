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
    if matches!(first.as_bytes().first(), Some(b'{' | b'[')) {
        let one = crate::rt::json::parts(first.as_bytes(), &mut |_, _| {}).is_ok();
        let more = b.len() > start + first.len() + 2;
        if one && first.starts_with('{') || one && more && b[start + first.len()..].iter().any(|c| *c > b' ') {
            return Ok(json.into());
        }
        // One document: an array of records, or a single one.
        let items = "fn items(path: str) -> [str] {\n    let s = read(path).trim()\n    return [v for k, v in json_parts(s)] if s.starts_with(\"[\") else [s]\n}\n";
        return Ok(items.to_string() + &json.replace("in lines(path)", "in items(path)"));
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
        Some(s) if matches!(ending.as_str(), "csv" | "tsv") || same(s) => Ok(table(&names)),
        None if ending == "csv" => Ok(table(&[first])),
        _ => Ok(include_str!("../tools/look_text.sgm").into()),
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
