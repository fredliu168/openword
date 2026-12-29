//! Editing API and document statistics.

use serde::{Deserialize, Serialize};

use crate::model::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentStats {
    pub paragraphs: usize,
    pub tables: usize,
    pub headings: usize,
    pub list_items: usize,
    pub hyperlinks: usize,
    pub words: usize,
    pub characters: usize,
    pub characters_with_spaces: usize,
    /// Rough single-column estimate; the original WPS layout engine is not reproduced.
    pub pages_estimate: usize,
    #[serde(default)]
    pub images: usize,
    #[serde(default)]
    pub charts: usize,
    #[serde(default)]
    pub ole_objects: usize,
    #[serde(default)]
    pub footnotes: usize,
    #[serde(default)]
    pub endnotes: usize,
    #[serde(default)]
    pub comments: usize,
    #[serde(default)]
    pub revisions: usize,
    #[serde(default)]
    pub columns: u16,
    #[serde(default)]
    pub has_watermark: bool,
}

#[derive(Default)]
struct Acc {
    paragraphs: usize,
    tables: usize,
    headings: usize,
    list_items: usize,
    hyperlinks: usize,
    words: usize,
    characters: usize,
    characters_with_spaces: usize,
    images: usize,
    charts: usize,
    ole_objects: usize,
    footnote_refs: usize,
    endnote_refs: usize,
    revisions: usize,
}

fn is_cjk(c: char) -> bool {
    let u = c as u32;
    (0x3400..=0x4DBF).contains(&u)
        || (0x4E00..=0x9FFF).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0x20000..=0x2FA1F).contains(&u)
}

pub fn count_words(s: &str) -> usize {
    let mut words = 0usize;
    let mut in_word = false;
    for c in s.chars() {
        if is_cjk(c) {
            if in_word {
                words += 1;
                in_word = false;
            }
            words += 1;
        } else if c.is_alphanumeric() || c == '_' || c == '\'' {
            if !in_word {
                words += 1;
                in_word = true;
            }
        } else {
            in_word = false;
        }
    }
    words
}

fn scan_blocks(blocks: &[Block], acc: &mut Acc) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                acc.paragraphs += 1;
                if p.format.outline_level.is_some() || p.style_id.as_deref().map(|s| s.to_ascii_lowercase().starts_with("heading")).unwrap_or(false) {
                    acc.headings += 1;
                }
                if p.format.numbering.is_some() {
                    acc.list_items += 1;
                }
                for i in &p.inlines {
                    let text = match i {
                        Inline::Run(r) => r.text.clone(),
                        Inline::Hyperlink(h) => {
                            acc.hyperlinks += 1;
                            h.text()
                        }
                        Inline::Image(_) => {
                            acc.images += 1;
                            String::new()
                        }
                        Inline::Chart(_) => {
                            acc.charts += 1;
                            String::new()
                        }
                        Inline::Ole(_) => {
                            acc.ole_objects += 1;
                            String::new()
                        }
                        Inline::FootnoteReference { .. } => {
                            acc.footnote_refs += 1;
                            String::new()
                        }
                        Inline::EndnoteReference { .. } => {
                            acc.endnote_refs += 1;
                            String::new()
                        }
                        Inline::CommentReference { .. } => String::new(),
                        Inline::Change(c) => {
                            acc.revisions += 1;
                            c.text()
                        }
                    };
                    acc.words += count_words(&text);
                    acc.characters += text.chars().filter(|c| !c.is_whitespace()).count();
                    acc.characters_with_spaces += text.chars().count();
                }
            }
            Block::Table(t) => {
                acc.tables += 1;
                for row in &t.rows {
                    for c in &row.cells {
                        scan_blocks(&c.blocks, acc);
                    }
                }
            }
        }
    }
}

pub fn document_stats(doc: &Document) -> DocumentStats {
    let mut acc = Acc::default();
    scan_blocks(&doc.blocks, &mut acc);
    let pages_estimate = if acc.characters_with_spaces == 0 {
        1
    } else {
        (acc.characters_with_spaces + 799) / 800
    };
    DocumentStats {
        paragraphs: acc.paragraphs,
        tables: acc.tables,
        headings: acc.headings,
        list_items: acc.list_items,
        hyperlinks: acc.hyperlinks,
        words: acc.words,
        characters: acc.characters,
        characters_with_spaces: acc.characters_with_spaces,
        pages_estimate,
        images: acc.images,
        charts: acc.charts,
        ole_objects: acc.ole_objects,
        footnotes: doc.footnotes.len().max(acc.footnote_refs),
        endnotes: doc.endnotes.len().max(acc.endnote_refs),
        comments: doc.comments.len(),
        revisions: acc.revisions,
        columns: doc.page.columns,
        has_watermark: doc.page.watermark.as_ref().map(|w| !w.text.trim().is_empty()).unwrap_or(false),
    }
}

impl Document {
    fn new_run(&self, style_id: Option<&str>, run_style: Option<&str>, direct: &RunProps) -> RunFormat {
        self.resolve_run(style_id, run_style, direct)
    }

    /// Append a paragraph using a paragraph style (e.g. `Heading1`, `Quote`).
    pub fn push_paragraph(&mut self, text: &str, style_id: Option<&str>) -> Result<usize, String> {
        if let Some(sid) = style_id {
            match self.styles.get(sid) {
                Some(s) if s.kind == StyleKind::Paragraph => {}
                Some(_) => return Err(format!("style {sid} is not a paragraph style")),
                None => return Err(format!("unknown style: {sid}")),
            }
        }
        let format = self.resolve_para(style_id, &ParaProps::default());
        let run_format = self.new_run(style_id, None, &RunProps::default());
        let p = Paragraph {
            style_id: style_id.map(str::to_string),
            format,
            inlines: if text.is_empty() { Vec::new() } else { vec![Inline::Run(Run::new(text, run_format))] },
        };
        self.blocks.push(Block::Paragraph(p));
        Ok(self.blocks.len() - 1)
    }

    pub fn push_heading(&mut self, text: &str, level: u8) -> Result<usize, String> {
        if !(1..=6).contains(&level) {
            return Err("heading level must be 1..=6".into());
        }
        self.push_paragraph(text, Some(&format!("Heading{level}")))
    }

    /// Append a list item. `level` is 0..=8.
    pub fn push_list_item(&mut self, text: &str, kind: ListKind, level: u8) -> Result<usize, String> {
        let level = level.min(8);
        let mut format = self.resolve_para(None, &ParaProps::default());
        format.numbering = Some(ListRef { level, kind });
        let indent = 720 * (level as i32 + 1);
        format.indent_left = indent;
        format.first_line = -360;
        let run_format = self.new_run(None, None, &RunProps::default());
        self.blocks.push(Block::Paragraph(Paragraph {
            style_id: None,
            format,
            inlines: if text.is_empty() { Vec::new() } else { vec![Inline::Run(Run::new(text, run_format))] },
        }));
        Ok(self.blocks.len() - 1)
    }

    /// Append a paragraph from explicit inline objects.
    pub fn push_inlines(&mut self, inlines: Vec<Inline>, style_id: Option<&str>) -> Result<usize, String> {
        let format = self.resolve_para(style_id, &ParaProps::default());
        self.blocks.push(Block::Paragraph(Paragraph { style_id: style_id.map(str::to_string), format, inlines }));
        Ok(self.blocks.len() - 1)
    }

    /// Append a table from plain text cells. First row can be formatted bold as a header.
    pub fn push_table(&mut self, rows: &[Vec<String>], bold_header: bool) -> usize {
        let mut table = Table::default();
        for (ri, row) in rows.iter().enumerate() {
            let mut out_row = Row::default();
            for text in row {
                let mut fmt = self.default_run.clone();
                if bold_header && ri == 0 {
                    fmt.bold = true;
                    fmt.color = "FFFFFF".into();
                }
                let mut cell = Cell::with_text(text.clone(), fmt);
                if bold_header && ri == 0 {
                    cell.shading = Some("4472C4".into());
                }
                out_row.cells.push(cell);
            }
            table.rows.push(out_row);
        }
        self.blocks.push(Block::Table(table));
        self.blocks.len() - 1
    }

    /// Replace all occurrences of `find` across runs without breaking run formatting.
    /// The replacement text inherits the formatting of the run where the match starts.
    pub fn replace_text(&mut self, find: &str, replace: &str) -> usize {
        if find.is_empty() {
            return 0;
        }
        let mut total = 0;
        for b in &mut self.blocks {
            if let Block::Paragraph(p) = b {
                total += replace_in_paragraph(p, find, replace);
            }
        }
        total += replace_in_nested_tables(&mut self.blocks, find, replace);
        // Header/footer are also editable text containers.
        for p in blocks_paragraphs_mut(&mut self.header) {
            total += replace_in_paragraph(p, find, replace);
        }
        for p in blocks_paragraphs_mut(&mut self.footer) {
            total += replace_in_paragraph(p, find, replace);
        }
        total
    }

    /// Replace a top-level paragraph's whole text, preserving its first run format.
    pub fn set_block_text(&mut self, block_index: usize, text: &str) -> Result<(), String> {
        let default_run = self.default_run.clone();
        let Some(block) = self.blocks.get_mut(block_index) else {
            return Err(format!("block index {block_index} out of range"));
        };
        match block {
            Block::Paragraph(p) => {
                let fmt = p.runs().first().map(|r| r.format.clone()).unwrap_or(default_run);
                p.inlines = if text.is_empty() {
                    Vec::new()
                } else {
                    vec![Inline::Run(Run::new(text, fmt))]
                };
                Ok(())
            }
            Block::Table(_) => Err(format!("block {block_index} is a table, not a paragraph")),
        }
    }

    pub fn set_alignment(&mut self, block_index: usize, alignment: Alignment) -> Result<(), String> {
        match self.blocks.get_mut(block_index) {
            Some(Block::Paragraph(p)) => {
                p.format.alignment = alignment;
                Ok(())
            }
            Some(Block::Table(t)) => {
                t.alignment = alignment;
                Ok(())
            }
            None => Err(format!("block index {block_index} out of range")),
        }
    }

    pub fn remove_block(&mut self, block_index: usize) -> Result<(), String> {
        if block_index >= self.blocks.len() {
            return Err(format!("block index {block_index} out of range"));
        }
        self.blocks.remove(block_index);
        Ok(())
    }

    pub fn insert_paragraph(&mut self, at: usize, text: &str, style_id: Option<&str>) -> Result<(), String> {
        let before = self.blocks.len();
        self.push_paragraph(text, style_id)?;
        let p = self.blocks.pop().ok_or("internal error")?;
        let at = at.min(before);
        self.blocks.insert(at, p);
        Ok(())
    }

    /// Set the default header (replacing existing content).
    pub fn set_header_text(&mut self, text: &str) {
        self.header = vec![Block::Paragraph(Paragraph::plain(text, self.default_run.clone()))];
    }

    /// Set the default footer (replacing existing content).
    pub fn set_footer_text(&mut self, text: &str) {
        self.footer = vec![Block::Paragraph(Paragraph::plain(text, self.default_run.clone()))];
    }

    /// Convenience: title metadata + Title-styled paragraph + optional subtitle/body.
    pub fn make_report(title: &str, author: &str, paragraphs: &[&str]) -> Self {
        let mut doc = Document::new();
        doc.metadata.title = title.to_string();
        doc.metadata.creator = author.to_string();
        doc.metadata.last_modified_by = author.to_string();
        if !title.is_empty() {
            let _ = doc.push_paragraph(title, Some("Title"));
        }
        for p in paragraphs {
            let _ = doc.push_paragraph(p, None);
        }
        doc
    }
}

fn blocks_paragraphs_mut(blocks: &mut [Block]) -> Vec<&mut Paragraph> {
    let mut out = Vec::new();
    for b in blocks {
        match b {
            Block::Paragraph(p) => out.push(p),
            Block::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        out.extend(blocks_paragraphs_mut(&mut cell.blocks));
                    }
                }
            }
        }
    }
    out
}

fn replace_in_nested_tables(blocks: &mut [Block], find: &str, replace: &str) -> usize {
    let mut total = 0;
    for b in blocks {
        if let Block::Table(t) = b {
            for row in &mut t.rows {
                for cell in &mut row.cells {
                    for cb in &mut cell.blocks {
                        if let Block::Paragraph(p) = cb {
                            total += replace_in_paragraph(p, find, replace);
                        }
                    }
                    total += replace_in_nested_tables(&mut cell.blocks, find, replace);
                }
            }
        }
    }
    total
}

fn replace_in_paragraph(p: &mut Paragraph, find: &str, replace: &str) -> usize {
    let mut count = 0usize;
    let mut cursor = 0usize;
    loop {
        let mut runs = p.runs_mut();
        let mut full = String::new();
        for r in &runs {
            full.push_str(&r.text);
        }
        if cursor >= full.len() {
            break;
        }
        let Some(rel) = full[cursor..].find(find) else { break };
        let start = cursor + rel;
        let end = start + find.len();
        // Byte ranges of each run inside the concatenated paragraph text.
        let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(runs.len());
        let mut pos = 0usize;
        for r in &runs {
            let start_r = pos;
            pos += r.text.len();
            ranges.push((start_r, pos));
        }
        let mut first = true;
        for (r, (rs, re)) in runs.iter_mut().zip(ranges.iter().copied()) {
            if re <= start || rs >= end {
                continue;
            }
            let ls = start.saturating_sub(rs);
            let le = end.min(re) - rs;
            if ls > r.text.len() || le > r.text.len() || ls > le {
                continue;
            }
            if first {
                r.text.replace_range(ls..le, replace);
                first = false;
            } else {
                r.text.replace_range(ls..le, "");
            }
        }
        count += 1;
        cursor = start + replace.len();
    }
    count
}
