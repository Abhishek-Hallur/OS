//! Allocation-free table previews for Luma's printable ASCII documents.
//! Invalid or ragged rows fall back to the source text.
pub fn separator(name: &str) -> Option<u8> {
    let ext = name.rsplit_once('.')?.1;
    if ext.eq_ignore_ascii_case("csv") {
        Some(b',')
    } else if ext.eq_ignore_ascii_case("psv") {
        Some(b'|')
    } else {
        None
    }
}

pub fn markdown(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| {
        ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
    })
}

pub fn heading(line: &str) -> Option<&str> {
    let (prefix, body) = line.split_once(' ')?;
    ((1..=6).contains(&prefix.len()) && prefix.bytes().all(|b| b == b'#'))
        .then_some(body)
}

/// Visit cells in document order. Call with a no-op first to validate and
/// compute dimensions before painting. The visitor receives decoded text.
pub fn table(
    text: &str,
    delimiter: u8,
    mut visit: impl FnMut(usize, usize, &str),
) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || !text.is_ascii() {
        return None;
    }
    let mut rows = 0;
    let mut width = 0;
    let mut pos = 0;
    while pos < bytes.len() {
        let mut col = 0;
        loop {
            let mut cell = [0u8; 64];
            let mut len = 0;
            let quoted = bytes.get(pos) == Some(&b'"');
            pos += quoted as usize;
            loop {
                let Some(&b) = bytes.get(pos) else {
                    if quoted { return None; }
                    break;
                };
                if !quoted && (b == delimiter || b == b'\n') {
                    break;
                }
                pos += 1;
                if b == b'"' {
                    if !quoted { return None; }
                    if bytes.get(pos) != Some(&b'"') { break; }
                    pos += 1;
                }
                if len < cell.len() {
                    cell[len] = if b == b'\n' { b' ' } else { b };
                    len += 1;
                }
            }
            visit(rows, col, core::str::from_utf8(&cell[..len]).ok()?);
            col += 1;
            match bytes.get(pos) {
                None => break,
                Some(b'\n') => { pos += 1; break; }
                Some(&b) if b == delimiter => pos += 1,
                _ => return None,
            }
        }
        if col < 2 || (rows > 0 && col != width) {
            return None;
        }
        width = col;
        rows += 1;
    }
    Some((rows, width))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quoted_cells_and_empty_tail() {
        let mut values = Vec::new();
        let size = table("a,b,c\n\"1,2\",\"x\"\"y\nz\",\n", b',', |_, _, v| values.push(v.to_owned()));
        assert_eq!(size, Some((2, 3)));
        assert_eq!(values, ["a", "b", "c", "1,2", "x\"y z", ""]);
    }
    #[test]
    fn invalid_tables_fall_back() {
        for source in ["", "abc", "a,b\nc", "a,b\nc,d,e", "\"x,y", "a,\"b\"c", "a,b\""] {
            assert_eq!(table(source, b',', |_, _, _| {}), None);
        }
    }
    #[test]
    fn extension_and_bounds() {
        assert_eq!(separator("notes.CsV"), Some(b','));
        assert_eq!(separator("csv.txt"), None);
        let s = "a".repeat(2000) + "|b";
        let size = table(&s, separator("a.psv").unwrap(), |_, _, v| assert!(v.len() <= 64));
        assert_eq!(size, Some((1, 2)));
        assert!(markdown("read.MD"));
        assert_eq!(heading("## Intro"), Some("Intro"));
        assert_eq!(heading("####### Intro"), None);
    }
}
