//! Small text/Markdown importers used by the CLI (DOCX is the primary format).

use crate::model::*;

/// One paragraph per input line (CRLF and LF both accepted).
pub fn from_plain_text(text: &str) -> Document {
    let mut doc = Document::new();
    for line in text.split('\n') {
        let _ = doc.push_paragraph(line.trim_end_matches('\r'), None);
    }
    doc
}

/// Subset importer: ATX headings, bullet/ordered lists, block quotes, fenced
/// code blocks and plain paragraphs. Inline markdown emphasis is left literal.
pub fn from_markdown(text: &str) -> Document {
    let mut doc = Document::new();
    let mut para = String::new();
    let mut in_code = false;
    let flush = |doc: &mut Document, para: &mut String| {
        if !para.trim().is_empty() {
            let _ = doc.push_paragraph(para.trim(), None);
        }
        para.clear();
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let raw = lines[i];
        let line = raw.trim_end_matches('\r');
        if line.trim_start().starts_with("```") {
            flush(&mut doc, &mut para);
            in_code = !in_code;
            i += 1;
            continue;
        }
        if in_code {
            if !line.trim().is_empty() {
                let mut r = doc.default_run.clone();
                r.font_ascii = "Consolas".into();
                r.font_hansi = "Consolas".into();
                let _ = doc.push_inlines(vec![Inline::Run(Run::new(line.to_string(), r))], None);
            } else {
                let _ = doc.push_paragraph("", None);
            }
            i += 1;
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            flush(&mut doc, &mut para);
            i += 1;
            continue;
        }
        // ATX heading
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            flush(&mut doc, &mut para);
            let title = trimmed[hashes..].trim().trim_end_matches('#').trim();
            let _ = doc.push_heading(title, hashes as u8);
            i += 1;
            continue;
        }
        // block quote
        if let Some(rest) = trimmed.strip_prefix("> ").or_else(|| if trimmed == ">" { Some("") } else { None }) {
            flush(&mut doc, &mut para);
            let _ = doc.push_paragraph(rest, Some("Quote"));
            i += 1;
            continue;
        }
        // bullets
        let indent = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
        let body = &line[indent..];
        if let Some(rest) = body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")).or_else(|| body.strip_prefix("+ ")) {
            flush(&mut doc, &mut para);
            let _ = doc.push_list_item(rest.trim(), ListKind::Bullet, (indent / 2).min(8) as u8);
            i += 1;
            continue;
        }
        let digits = body.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            let after = &body[digits..];
            if let Some(rest) = after.strip_prefix(". ").or_else(|| after.strip_prefix(") ")) {
                flush(&mut doc, &mut para);
                let _ = doc.push_list_item(rest.trim(), ListKind::Decimal, (indent / 2).min(8) as u8);
                i += 1;
                continue;
            }
        }
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(trimmed);
        i += 1;
    }
    flush(&mut doc, &mut para);
    doc
}
