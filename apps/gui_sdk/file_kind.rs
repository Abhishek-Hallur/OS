/// Labels describe the available preview. File contents still need validation.
pub fn label(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    for (suffix, label) in [
        ("md", "Markdown"), ("markdown", "Markdown"), ("csv", "Table"),
        ("psv", "Table"), ("pbm", "PBM"), ("txt", "Text"),
    ] {
        if ext.eq_ignore_ascii_case(suffix) { return label; }
    }
    "Document"
}
