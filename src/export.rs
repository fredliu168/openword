//! Lossy/structured exporters: plain text, Markdown and standalone HTML.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::model::*;
use crate::writer::esc_text;

fn heading_level(p: &Paragraph) -> Option<u8> {
    if let Some(l) = p.format.outline_level {
        if l <= 5 {
            return Some(l);
        }
    }
    if let Some(id) = &p.style_id {
        let lower = id.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("heading") {
            if let Ok(n) = rest.trim().parse::<u8>() {
                if (1..=6).contains(&n) {
                    return Some(n - 1);
                }
            }
        }
    }
    None
}

fn table_md(table: &Table) -> String {
    let mut rows: Vec<Vec<String>> = Vec::new();
    for row in &table.rows {
        let mut cells = Vec::new();
        for cell in &row.cells {
            let mut parts = Vec::new();
            for b in &cell.blocks {
                match b {
                    Block::Paragraph(p) => parts.push(md_inlines(&p.inlines, false)),
                    Block::Table(t) => parts.push(md_escape(&t.text()).replace('\n', "<br>")),
                }
            }
            let s = parts.join("<br>").trim().to_string();
            cells.push(if s.is_empty() { " ".to_string() } else { s });
        }
        rows.push(cells);
    }
    if rows.is_empty() {
        return String::new();
    }
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
    for r in &mut rows {
        while r.len() < cols {
            r.push(" ".into());
        }
    }
    let mut out = String::new();
    let fmt_row = |cells: &[String]| -> String {
        let mut s = String::from("|");
        for c in cells {
            s.push(' ');
            s.push_str(c);
            s.push_str(" |");
        }
        s
    };
    out.push_str(&fmt_row(&rows[0]));
    out.push('\n');
    out.push('|');
    for _ in 0..cols {
        out.push_str(" --- |");
    }
    out.push('\n');
    for r in &rows[1..] {
        out.push_str(&fmt_row(r));
        out.push('\n');
    }
    out
}

/// Markdown for an entire document (GFM tables, ATX headings, emphasis).
pub fn to_markdown(doc: &Document) -> String {
    let mut out = String::new();
    for b in &doc.blocks {
        match b {
            Block::Paragraph(p) => {
                let text = md_inlines(&p.inlines, heading_level(p).is_some());
                if let Some(lvl) = heading_level(p) {
                    let _ = writeln!(out, "{} {}", "#".repeat(lvl as usize + 1), text.replace('\n', " ").trim());
                    out.push('\n');
                } else if let Some(list) = &p.format.numbering {
                    let indent = "  ".repeat(list.level as usize);
                    let marker = match list.kind {
                        ListKind::Bullet => "- ".to_string(),
                        _ => "1. ".to_string(),
                    };
                    let _ = writeln!(out, "{indent}{marker}{text}");
                    if list.level == 0 && text.trim().is_empty() {
                        // keep list spacing predictable
                    }
                    out.push('\n');
                } else if !text.trim().is_empty() {
                    out.push_str(&text);
                    out.push_str("\n\n");
                } else {
                    out.push('\n');
                }
            }
            Block::Table(t) => {
                let md = table_md(t);
                if !md.is_empty() {
                    out.push_str(&md);
                    out.push('\n');
                }
            }
        }
    }
    while out.ends_with("\n\n\n") {
        out.pop();
    }
    out.trim_end().to_string() + "\n"
}

pub fn md_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '<' | '>' | '#' | '+' | '-' | '!' | '|' => {
                o.push('\\');
                o.push(c);
            }
            _ => o.push(c),
        }
    }
    o
}

fn md_run(r: &Run, in_heading: bool) -> String {
    if r.text.is_empty() {
        return String::new();
    }
    let mut t = md_escape(&r.text);
    if r.format.all_caps {
        t = t.to_uppercase();
    }
    t = t.replace('\n', if in_heading { " " } else { "  \n" });
    match r.format.vert_align {
        VertAlign::Superscript => t = format!("<sup>{t}</sup>"),
        VertAlign::Subscript => t = format!("<sub>{t}</sub>"),
        VertAlign::Baseline => {}
    }
    if r.format.strike {
        t = format!("~~{t}~~");
    }
    if r.format.underline {
        t = format!("<u>{t}</u>");
    }
    if r.format.italic {
        t = format!("*{t}*");
    }
    if r.format.bold && !in_heading {
        t = format!("**{t}**");
    }
    t
}

fn md_inlines(inlines: &[Inline], in_heading: bool) -> String {
    let mut out = String::new();
    for i in inlines {
        match i {
            Inline::Run(r) => out.push_str(&md_run(r, in_heading)),
            Inline::Hyperlink(h) => {
                let text: String = h.runs.iter().map(|r| md_run(r, in_heading)).collect();
                if let Some(url) = &h.url {
                    let dest = if url.contains([' ', '(', ')']) { format!("<{url}>") } else { url.clone() };
                    let _ = write!(out, "[{text}]({dest})");
                } else if let Some(a) = &h.anchor {
                    let _ = write!(out, "[{text}](#{a})");
                } else {
                    out.push_str(&text);
                }
            }
            Inline::Image(im) => {
                let alt = if im.alt.is_empty() { &im.name } else { &im.alt };
                let _ = write!(out, "![{}]({})", md_escape(alt), md_escape(&im.media_id));
            }
            Inline::Chart(ch) => {
                let _ = write!(out, "[图表：{}]", md_escape(if ch.title.is_empty() { "未命名图表" } else { &ch.title }));
            }
            Inline::Ole(ole) => {
                let _ = write!(out, "[OLE 对象：{}]", md_escape(if ole.name.is_empty() { &ole.prog_id } else { &ole.name }));
            }
            Inline::FootnoteReference { id } => {
                let _ = write!(out, "[^{id}]");
            }
            Inline::EndnoteReference { id } => {
                let _ = write!(out, "[^endnote-{id}]");
            }
            Inline::CommentReference { .. } => {}
            Inline::Change(c) => {
                let inner: String = c.runs.iter().map(|r| md_run(r, in_heading)).collect();
                match c.kind {
                    ChangeKind::Insertion => {
                        let _ = write!(out, "<ins>{inner}</ins>");
                    }
                    ChangeKind::Deletion => {
                        let _ = write!(out, "<del>{inner}</del>");
                    }
                }
            }
        }
    }
    out
}

/// Plain text projection: one line per paragraph, tab-separated table cells.
pub fn to_text(doc: &Document) -> String {
    let mut out = String::new();
    for b in &doc.blocks {
        match b {
            Block::Paragraph(p) => {
                out.push_str(&p.text());
                out.push('\n');
            }
            Block::Table(t) => {
                out.push_str(&t.text());
                out.push('\n');
            }
        }
    }
    out
}

fn sanitize_font(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\' | '<' | '>' | ';' | '{' | '}' | '\n' | '\r'))
        .collect()
}

fn pt(twips: i32) -> String {
    let v = twips as f32 / 20.0;
    if (v - v.round()).abs() < 0.001 {
        format!("{}pt", v.round() as i32)
    } else {
        format!("{v:.2}pt")
    }
}

fn font_size_css(half_points: u32) -> String {
    let v = half_points as f32 / 2.0;
    if (v - v.round()).abs() < 0.001 {
        format!("{}pt", v.round() as i32)
    } else {
        format!("{v:.1}pt")
    }
}

fn css_highlight(v: &str) -> String {
    if v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("#{}", v.to_ascii_uppercase());
    }
    let hex = match v.to_ascii_lowercase().as_str() {
        "yellow" => "#ffff00",
        "green" => "#00ff00",
        "cyan" => "#00ffff",
        "magenta" => "#ff00ff",
        "blue" => "#0000ff",
        "red" => "#ff0000",
        "darkblue" => "#000080",
        "darkcyan" => "#008080",
        "darkgreen" => "#008000",
        "darkmagenta" => "#800080",
        "darkred" => "#800000",
        "darkyellow" => "#808000",
        "darkgray" => "#808080",
        "lightgray" => "#c0c0c0",
        "black" => "#000000",
        "white" => "#ffffff",
        _ => "#ffff00",
    };
    hex.to_string()
}

fn run_css(f: &RunFormat) -> String {
    let mut s = String::new();
    let _ = write!(
        s,
        "font-family:'{}','{}',sans-serif;",
        sanitize_font(&f.font_ascii),
        sanitize_font(&f.font_east_asia)
    );
    let _ = write!(s, "font-size:{};", font_size_css(f.size_half_points));
    let _ = write!(s, "font-weight:{};", if f.bold { 700 } else { 400 });
    let _ = write!(s, "font-style:{};", if f.italic { "italic" } else { "normal" });
    let mut deco = Vec::new();
    if f.underline {
        deco.push("underline");
    }
    if f.strike {
        deco.push("line-through");
    }
    if deco.is_empty() {
        s.push_str("text-decoration:none;");
    } else {
        let _ = write!(s, "text-decoration:{};", deco.join(" "));
    }
    if let Some(c) = clean_css_color(&f.color) {
        if c != "#000000" {
            let _ = write!(s, "color:{c};");
        }
    }
    if let Some(h) = &f.highlight {
        if !h.eq_ignore_ascii_case("none") && !h.is_empty() {
            let _ = write!(s, "background-color:{};", css_highlight(h));
        }
    }
    match f.vert_align {
        VertAlign::Superscript => s.push_str("vertical-align:super;font-size:75%;"),
        VertAlign::Subscript => s.push_str("vertical-align:sub;font-size:75%;"),
        VertAlign::Baseline => {}
    }
    if f.all_caps {
        s.push_str("text-transform:uppercase;");
    }
    if f.small_caps {
        s.push_str("font-variant:small-caps;");
    }
    s
}

fn clean_css_color(c: &str) -> Option<String> {
    let t = c.trim().trim_start_matches('#');
    if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", t.to_ascii_uppercase()))
    } else {
        None
    }
}

fn para_css(f: &ParaFormat) -> String {
    let mut s = String::new();
    if f.alignment != Alignment::Left {
        let a = match f.alignment {
            Alignment::Center => "center",
            Alignment::Right => "right",
            Alignment::Justify => "justify",
            Alignment::Left => "left",
        };
        let _ = write!(s, "text-align:{a};");
    }
    if f.spacing_before > 0 {
        let _ = write!(s, "margin-top:{};", pt(f.spacing_before as i32));
    }
    if f.spacing_after > 0 {
        let _ = write!(s, "margin-bottom:{};", pt(f.spacing_after as i32));
    }
    if f.indent_left != 0 {
        let _ = write!(s, "margin-left:{};", pt(f.indent_left));
    }
    if f.indent_right != 0 {
        let _ = write!(s, "margin-right:{};", pt(f.indent_right));
    }
    if f.first_line != 0 {
        let _ = write!(s, "text-indent:{};", pt(f.first_line));
    }
    if let Some(line) = f.line {
        match f.line_rule.unwrap_or(LineRule::Auto) {
            LineRule::Auto => {
                let _ = write!(s, "line-height:{:.2};", line as f32 / 240.0);
            }
            LineRule::Exact | LineRule::AtLeast => {
                let _ = write!(s, "line-height:{};", pt(line as i32));
            }
        }
    }
    if let Some(sh) = &f.shading {
        if let Some(c) = clean_css_color(sh) {
            let _ = write!(s, "background-color:{c};");
        }
    }
    if f.page_break_before {
        s.push_str("break-before:page;");
    }
    s
}

fn safe_href(url: &str) -> Option<String> {
    let t = url.trim();
    if t.is_empty() {
        return None;
    }
    if t.starts_with('#') {
        return Some(t.to_string());
    }
    if let Some(colon) = t.find(':') {
        let scheme = t[..colon].to_ascii_lowercase();
        let allowed = ["http", "https", "mailto", "tel", "ftp", "ftps"];
        if !allowed.contains(&scheme.as_str()) {
            return None;
        }
    }
    Some(t.to_string())
}

struct HtmlRenderer<'a> {
    counters: HashMap<(u8, ListKind), u32>,
    doc: &'a Document,
}

impl<'a> HtmlRenderer<'a> {
    fn new(doc: &'a Document) -> Self {
        Self { counters: HashMap::new(), doc }
    }

    fn list_marker(&mut self, list: &ListRef) -> String {
        match list.kind {
            ListKind::Bullet => ["•", "◦", "▪"][(list.level as usize) % 3].to_string(),
            kind => {
                // reset deeper-level counters
                let keys: Vec<(u8, ListKind)> = self.counters.keys().copied().collect();
                for k in keys {
                    if k.0 > list.level {
                        self.counters.remove(&k);
                    }
                }
                let c = self.counters.entry((list.level, kind)).or_insert(0);
                *c += 1;
                let n = *c;
                match kind {
                    ListKind::Decimal => format!("{n}."),
                    ListKind::LowerLetter => format!("{}.", to_alpha(n).to_ascii_lowercase()),
                    ListKind::UpperLetter => format!("{}.", to_alpha(n)),
                    ListKind::LowerRoman => format!("{}.", to_roman(n).to_ascii_lowercase()),
                    ListKind::UpperRoman => format!("{}.", to_roman(n)),
                    ListKind::ChineseCounting => format!("{}、", to_chinese(n)),
                    ListKind::Bullet => unreachable!(),
                }
            }
        }
    }

    fn run_html(&self, r: &Run, out: &mut String) {
        let css = run_css(&r.format);
        let text = html_text(&r.text);
        let _ = write!(out, "<span style=\"{}\">{}</span>", esc_attr_style(&css), text);
    }

    fn hyperlink_html(&self, h: &Hyperlink, out: &mut String) {
        let href = h
            .url
            .as_deref()
            .and_then(safe_href)
            .or_else(|| h.anchor.as_deref().map(|a| format!("#{a}")));
        let mut inner = String::new();
        for r in &h.runs {
            self.run_html(r, &mut inner);
        }
        if let Some(href) = href {
            let _ = write!(out, "<a href=\"{}\"", esc_attr(&href));
            if let Some(t) = &h.tooltip {
                let _ = write!(out, " title=\"{}\"", esc_attr(t));
            }
            if href.starts_with("http://") || href.starts_with("https://") {
                out.push_str(" target=\"_blank\" rel=\"noopener noreferrer\"");
            }
            let _ = write!(out, ">{inner}</a>");
        } else {
            let _ = write!(out, "<span class=\"link-text\">{inner}</span>");
        }
    }

    fn inline_html(&self, i: &Inline, out: &mut String) {
        match i {
            Inline::Run(r) => self.run_html(r, out),
            Inline::Hyperlink(h) => self.hyperlink_html(h, out),
            Inline::Image(im) => {
                if let Some(asset) = self.doc.media(&im.media_id) {
                    let ct = if asset.content_type.is_empty() { mime_for_ext(&asset.filename) } else { &asset.content_type };
                    let alt = if im.alt.is_empty() { &im.name } else { &im.alt };
                    let mut style = String::from("vertical-align:middle;max-width:100%;height:auto;");
                    if im.width_emu > 0 {
                        let _ = write!(style, "width:{:.2}px;", im.width_emu as f64 / 9525.0);
                    }
                    if im.height_emu > 0 {
                        let _ = write!(style, "height:{:.2}px;", im.height_emu as f64 / 9525.0);
                    }
                    let _ = write!(out, "<img class=\"doc-inline-image\" src=\"data:{};base64,{}\" alt=\"{}\" style=\"{}\">", esc_attr(ct), base64_encode(&asset.data), esc_attr(alt), esc_attr(&style));
                } else {
                    let _ = write!(out, "<span class=\"doc-image-missing\">[图片：{}]</span>", html_text(&im.name));
                }
            }
            Inline::Chart(ch) => {
                out.push_str(&chart_svg_html(ch));
            }
            Inline::Ole(ole) => {
                if let Some(mid) = &ole.preview_media_id {
                    if let Some(asset) = self.doc.media(mid) {
                        let ct = if asset.content_type.is_empty() { mime_for_ext(&asset.filename) } else { &asset.content_type };
                        let _ = write!(out, "<img class=\"doc-ole-preview\" src=\"data:{};base64,{}\" alt=\"OLE\" style=\"vertical-align:middle;max-width:100%;height:auto\">", esc_attr(ct), base64_encode(&asset.data));
                        return;
                    }
                }
                let label = if ole.name.is_empty() { &ole.prog_id } else { &ole.name };
                let _ = write!(out, "<span class=\"doc-ole-object\" style=\"display:inline-flex;align-items:center;gap:6px;padding:4px 9px;border:1px solid #bfd0e6;border-radius:6px;background:#f4f8fe;color:#26517f;font-size:10pt\">◈ OLE 对象 · {}</span>", html_text(label));
            }
            Inline::FootnoteReference { id } => {
                let _ = write!(out, "<sup class=\"footnote-ref\" style=\"color:#1f5fc9;font-size:75%;vertical-align:super\">[{id}]</sup>");
            }
            Inline::EndnoteReference { id } => {
                let _ = write!(out, "<sup class=\"endnote-ref\" style=\"color:#1f5fc9;font-size:75%;vertical-align:super\">[e{id}]</sup>");
            }
            Inline::CommentReference { id } => {
                let (author, text) = self
                    .doc
                    .comments
                    .iter()
                    .find(|c| c.id == *id)
                    .map(|c| {
                        let txt = c.blocks.iter().map(|b| b.text()).collect::<Vec<_>>().join(" ");
                        (c.author.clone(), txt)
                    })
                    .unwrap_or_else(|| ("".into(), "".into()));
                let title = format!("批注 {id} · {author}: {text}");
                let _ = write!(out, "<sup class=\"comment-ref\" title=\"{}\" style=\"color:#d97706;font-size:75%;vertical-align:super\">[批注{id}]</sup>", esc_attr(&title));
            }
            Inline::Change(c) => {
                let mut inner = String::new();
                for r in &c.runs {
                    self.run_html(r, &mut inner);
                }
                let author = esc_attr(if c.info.author.is_empty() { "Author" } else { &c.info.author });
                match c.kind {
                    ChangeKind::Insertion => {
                        let _ = write!(out, "<ins class=\"track-change track-insert\" data-author=\"{author}\" style=\"text-decoration:underline;background:#e8f8ee;color:#126b3a\">{inner}</ins>");
                    }
                    ChangeKind::Deletion => {
                        let _ = write!(out, "<del class=\"track-change track-delete\" data-author=\"{author}\" style=\"text-decoration:line-through;background:#fdeaea;color:#9b1c1c\">{inner}</del>");
                    }
                }
            }
        }
    }

    fn paragraph_html(&mut self, p: &Paragraph, out: &mut String) {
        let lvl = heading_level(p);
        let mut css = para_css(&p.format);
        let tag: String;
        let mut extra_class = String::new();
        if let Some(l) = lvl {
            tag = format!("h{}", l + 1);
        } else if p.style_id.as_deref() == Some("Title") {
            tag = "h1".into();
            extra_class = " title".into();
        } else if p.style_id.as_deref() == Some("Subtitle") {
            tag = "p".into();
            extra_class = " subtitle".into();
        } else if p.style_id.as_deref() == Some("Quote") {
            tag = "blockquote".into();
        } else {
            tag = "p".into();
        }
        if let Some(list) = &p.format.numbering {
            let marker = self.list_marker(list);
            if css.is_empty() {
                css.push_str(&format!("padding-left:{};", pt((list.level as i32 + 1) * 720)));
            }
            let _ = write!(out, "<{tag} class=\"list-item{extra_class}\"");
            if let Some(s) = &p.style_id {
                let _ = write!(out, " data-style=\"{}\"", esc_attr(s));
            }
            if !css.is_empty() {
                let _ = write!(out, " style=\"{}\"", esc_attr_style(&css));
            }
            out.push('>');
            let _ = write!(out, "<span class=\"list-marker\">{}</span>", html_text(&marker));
            for i in &p.inlines {
                self.inline_html(i, out);
            }
            let _ = write!(out, "</{tag}>");
            return;
        }
        self.counters.clear(); // ordered numbering restarts after a non-list paragraph
        let _ = write!(out, "<{tag} class=\"doc-paragraph{extra_class}\"");
        if let Some(s) = &p.style_id {
            let _ = write!(out, " data-style=\"{}\"", esc_attr(s));
        }
        if !css.is_empty() {
            let _ = write!(out, " style=\"{}\"", esc_attr_style(&css));
        }
        out.push('>');
        if p.inlines.is_empty() {
            out.push_str("<br>");
        } else {
            for i in &p.inlines {
                self.inline_html(i, out);
            }
        }
        let _ = write!(out, "</{tag}>");
    }

    fn blocks_html(&mut self, blocks: &[Block], out: &mut String) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => self.paragraph_html(p, out),
                Block::Table(t) => self.table_html(t, out),
            }
        }
    }

    fn table_html(&mut self, t: &Table, out: &mut String) {
        let mut class = String::from("doc-table");
        if t.borders {
            class.push_str(" bordered");
        }
        let mut style = String::new();
        if let Some(w) = t.width_twips {
            let _ = write!(style, "width:{};", pt(w as i32));
        }
        match t.alignment {
            Alignment::Center => style.push_str("margin-left:auto;margin-right:auto;"),
            Alignment::Right => style.push_str("margin-left:auto;margin-right:0;"),
            _ => {}
        }
        let _ = write!(out, "<table class=\"{class}\"");
        if !style.is_empty() {
            let _ = write!(out, " style=\"{}\"", esc_attr_style(&style));
        }
        out.push_str("><tbody>");
        for (ri, row) in t.rows.iter().enumerate() {
            out.push_str("<tr>");
            for (ci, cell) in row.cells.iter().enumerate() {
                if cell.v_merge == VMerge::Continue {
                    continue;
                }
                let mut attrs = String::new();
                if cell.grid_span > 1 {
                    let _ = write!(attrs, " colspan=\"{}\"", cell.grid_span);
                }
                if cell.v_merge == VMerge::Restart {
                    let mut span = 1;
                    for next in &t.rows[ri + 1..] {
                        if let Some(nc) = next.cells.get(ci) {
                            if nc.v_merge == VMerge::Continue {
                                span += 1;
                                continue;
                            }
                        }
                        break;
                    }
                    if span > 1 {
                        let _ = write!(attrs, " rowspan=\"{span}\"");
                    }
                }
                let mut cs = String::new();
                if let Some(w) = cell.width_twips {
                    let _ = write!(cs, "width:{};", pt(w as i32));
                }
                if let Some(fill) = &cell.shading {
                    if let Some(c) = clean_css_color(fill) {
                        let _ = write!(cs, "background-color:{c};");
                    }
                }
                match cell.vertical_align {
                    CellVAlign::Top => cs.push_str("vertical-align:top;"),
                    CellVAlign::Center => cs.push_str("vertical-align:middle;"),
                    CellVAlign::Bottom => cs.push_str("vertical-align:bottom;"),
                }
                out.push_str("<td");
                out.push_str(&attrs);
                if !cs.is_empty() {
                    let _ = write!(out, " style=\"{}\"", esc_attr_style(&cs));
                }
                out.push('>');
                if cell.blocks.is_empty() {
                    out.push_str("<br>");
                } else {
                    self.blocks_html(&cell.blocks, out);
                }
                out.push_str("</td>");
            }
            out.push_str("</tr>");
        }
        out.push_str("</tbody></table>");
    }
}

fn to_alpha(mut n: u32) -> String {
    // 1 -> A, 26 -> Z, 27 -> AA
    let mut chars = Vec::new();
    while n > 0 {
        n -= 1;
        chars.push((b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    chars.iter().rev().collect()
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn chart_svg_html(ch: &Chart) -> String {
    let w = (ch.width_emu as f64 / 9525.0).clamp(320.0, 900.0);
    let h = (ch.height_emu as f64 / 9525.0).clamp(200.0, 620.0);
    let colors = ["#1769F2", "#FF6B3D", "#10B981", "#8B5CF6", "#F59E0B", "#EC4899", "#0EA5E9", "#64748B"];
    let title = if ch.title.is_empty() { "图表" } else { ch.title.as_str() };
    let cats: Vec<String> = if ch.categories.is_empty() {
        let n = ch.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
        (1..=n).map(|i| i.to_string()).collect()
    } else { ch.categories.clone() };
    let vals: Vec<f64> = ch.series.iter().flat_map(|s| s.values.iter().copied()).filter(|v| v.is_finite()).collect();
    let vmin = vals.iter().cloned().fold(0.0f64, f64::min);
    let mut vmax = vals.iter().cloned().fold(0.0f64, f64::max);
    if (vmax - vmin).abs() < 1e-9 { vmax = vmin + 1.0; }
    let top = 46.0;
    let legend_h = if ch.series.len() > 1 || matches!(ch.kind, ChartKind::Pie) { 26.0 } else { 8.0 };
    let left = 54.0;
    let right = 20.0;
    let bottom = 34.0 + legend_h;
    let pw = w - left - right;
    let ph = h - top - bottom;
    let mut s = String::new();
    let _ = write!(s, "<figure class=\"doc-chart\" style=\"margin:10pt 0;display:inline-block;max-width:100%\"><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\" role=\"img\" aria-label=\"{}\">", esc_attr(title));
    let _ = write!(s, "<rect x=\"0.5\" y=\"0.5\" width=\"{:.1}\" height=\"{:.1}\" rx=\"8\" fill=\"#ffffff\" stroke=\"#d7e2f0\"/><text x=\"{:.1}\" y=\"25\" text-anchor=\"middle\" font-family=\"Segoe UI, Microsoft YaHei, sans-serif\" font-size=\"15\" font-weight=\"600\" fill=\"#1b3358\">{}</text>", w - 1.0, h - 1.0, w / 2.0, esc_text(title));
    if matches!(ch.kind, ChartKind::Pie) {
        let r = (ph.min(pw) / 2.0 - 12.0).max(20.0);
        let cx = w / 2.0;
        let cy = top + ph / 2.0;
        let first = ch.series.first();
        let series_vals = first.map(|x| x.values.clone()).unwrap_or_default();
        let total: f64 = series_vals.iter().filter(|v| **v > 0.0).sum();
        if total > 0.0 {
            let mut a0 = -std::f64::consts::FRAC_PI_2;
            for (i, v) in series_vals.iter().enumerate() {
                if *v <= 0.0 { continue; }
                let a1 = a0 + *v / total * std::f64::consts::TAU;
                let large = if a1 - a0 > std::f64::consts::PI { 1 } else { 0 };
                let x0 = cx + r * a0.cos();
                let y0 = cy + r * a0.sin();
                let x1 = cx + r * a1.cos();
                let y1 = cy + r * a1.sin();
                let col = colors[i % colors.len()];
                let _ = write!(s, "<path d=\"M {cx:.2} {cy:.2} L {x0:.2} {y0:.2} A {r:.2} {r:.2} 0 {large} 1 {x1:.2} {y1:.2} Z\" fill=\"{col}\" stroke=\"#fff\" stroke-width=\"1.5\"/>");
                if *v / total > 0.05 {
                    let am = (a0 + a1) / 2.0;
                    let _ = write!(s, "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"11\" fill=\"#fff\" font-family=\"Segoe UI, sans-serif\">{:.0}%</text>", cx + r * 0.68 * am.cos(), cy + r * 0.68 * am.sin() + 4.0, *v / total * 100.0);
                }
                a0 = a1;
            }
        }
        let ly = h - 12.0;
        let mut lx = 14.0;
        for (i, c) in cats.iter().take(first.map(|f| f.values.len()).unwrap_or(0)).enumerate() {
            let _ = write!(s, "<rect x=\"{lx:.1}\" y=\"{:.1}\" width=\"9\" height=\"9\" rx=\"2\" fill=\"{}\"/><text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" fill=\"#475569\" font-family=\"Segoe UI, Microsoft YaHei, sans-serif\">{}</text>", ly - 8.0, colors[i % colors.len()], lx + 13.0, ly, esc_text(c));
            lx += 30.0 + c.chars().count() as f64 * 10.0;
            if lx > w - 60.0 { break; }
        }
    } else {
        for i in 0..=4 {
            let y = top + ph * i as f64 / 4.0;
            let val = vmax - (vmax - vmin) * i as f64 / 4.0;
            let _ = write!(s, "<line x1=\"{left:.1}\" y1=\"{y:.1}\" x2=\"{:.1}\" y2=\"{y:.1}\" stroke=\"{}\" stroke-width=\"1\"/>", w - right, if i == 4 { "#94a3b8" } else { "#e7edf5" });
            let _ = write!(s, "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"10\" fill=\"#64748b\" font-family=\"Segoe UI, sans-serif\">{:.3}</text>", left - 6.0, y + 3.0, val);
        }
        let y_of = |v: f64| top + ph - (v - vmin) / (vmax - vmin) * ph;
        let ncat = cats.len().max(1);
        let slot = pw / ncat as f64;
        if matches!(ch.kind, ChartKind::Column | ChartKind::Bar) {
            let ns = ch.series.len().max(1);
            let gw = slot * 0.68;
            let bw = (gw / ns as f64).max(2.0);
            for (si, ser) in ch.series.iter().enumerate() {
                for (ci, v) in ser.values.iter().enumerate() {
                    if !v.is_finite() { continue; }
                    let x = left + ci as f64 * slot + (slot - gw) / 2.0 + si as f64 * bw;
                    let yv = y_of(*v);
                    let y0 = yv.min(y_of(0.0));
                    let hh = (yv - y_of(0.0)).abs().max(1.0);
                    let _ = write!(s, "<rect x=\"{x:.1}\" y=\"{y0:.1}\" width=\"{:.1}\" height=\"{hh:.1}\" rx=\"2\" fill=\"{}\"/>", (bw - 1.0).max(1.0), colors[si % colors.len()]);
                }
            }
        } else {
            for (si, ser) in ch.series.iter().enumerate() {
                let col = colors[si % colors.len()];
                let mut pts = String::new();
                for (ci, v) in ser.values.iter().enumerate() {
                    if !v.is_finite() { continue; }
                    let x = left + (ci as f64 + 0.5) * slot;
                    let y = y_of(*v);
                    if !pts.is_empty() { pts.push(' '); }
                    let _ = write!(pts, "{x:.1},{y:.1}");
                }
                if matches!(ch.kind, ChartKind::Area) && !pts.is_empty() {
                    let first_x = left + 0.5 * slot;
                    let last_x = left + (ser.values.len() as f64 - 0.5) * slot;
                    let _ = write!(s, "<polygon points=\"{first_x:.1},{:.1} {pts} {last_x:.1},{:.1}\" fill=\"{col}\" fill-opacity=\"0.18\"/>", y_of(0.0), y_of(0.0));
                }
                if !pts.is_empty() {
                    let _ = write!(s, "<polyline points=\"{pts}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"2.2\" stroke-linejoin=\"round\" stroke-linecap=\"round\"/>");
                }
                if matches!(ch.kind, ChartKind::Line | ChartKind::Scatter) {
                    for (ci, v) in ser.values.iter().enumerate() {
                        if !v.is_finite() { continue; }
                        let x = left + (ci as f64 + 0.5) * slot;
                        let y = y_of(*v);
                        let _ = write!(s, "<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"3\" fill=\"#fff\" stroke=\"{col}\" stroke-width=\"2\"/>");
                    }
                }
            }
        }
        for (ci, c) in cats.iter().enumerate() {
            let x = left + (ci as f64 + 0.5) * slot;
            let _ = write!(s, "<text x=\"{x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10.5\" fill=\"#475569\" font-family=\"Segoe UI, Microsoft YaHei, sans-serif\">{}</text>", top + ph + 17.0, esc_text(c));
        }
        if ch.series.len() > 1 || ch.series.first().map(|s| !s.name.is_empty()).unwrap_or(false) {
            let mut lx = left + 4.0;
            let ly = h - 11.0;
            for (si, ser) in ch.series.iter().enumerate() {
                let label = if ser.name.is_empty() { format!("系列 {}", si + 1) } else { ser.name.clone() };
                let _ = write!(s, "<rect x=\"{lx:.1}\" y=\"{:.1}\" width=\"9\" height=\"9\" rx=\"2\" fill=\"{}\"/><text x=\"{:.1}\" y=\"{ly:.1}\" font-size=\"10.5\" fill=\"#475569\" font-family=\"Segoe UI, Microsoft YaHei, sans-serif\">{}</text>", ly - 8.0, colors[si % colors.len()], lx + 13.0, esc_text(&label));
                lx += 34.0 + label.chars().count() as f64 * 10.5;
                if lx > w - 80.0 { break; }
            }
        }
    }
    s.push_str("</svg></figure>");
    s
}

/// Chinese numerals below 10000 (一、二、……十、十一、二十、一百零一).
fn to_chinese(n: u32) -> String {
    if n == 0 {
        return "零".into();
    }
    if n >= 10000 {
        return n.to_string();
    }
    const DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    const UNITS: [&str; 4] = ["千", "百", "十", ""];
    let mut out = String::new();
    let mut pending_zero = false;
    let mut started = false;
    for (pos, div) in [1000u32, 100, 10, 1].into_iter().enumerate() {
        let d = (n / div) % 10;
        if d == 0 {
            if started && n % div != 0 {
                pending_zero = true;
            }
            continue;
        }
        if pending_zero {
            out.push('零');
            pending_zero = false;
        }
        // 10..19 are conventionally written 十, 十一 ... without a leading 一.
        if !(pos == 2 && d == 1 && !started) {
            out.push(DIGITS[d as usize]);
        }
        out.push_str(UNITS[pos]);
        started = true;
    }
    out
}

fn to_roman(mut n: u32) -> String {
    if n == 0 {
        return "0".into();
    }
    let table = [
        (1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"),
        (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I"),
    ];
    let mut s = String::new();
    for (v, sym) in table {
        while n >= v {
            s.push_str(sym);
            n -= v;
        }
    }
    s
}

fn html_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\n' => o.push_str("<br>"),
            '\t' => o.push_str("&emsp;"),
            _ => o.push(c),
        }
    }
    o
}

fn esc_attr(s: &str) -> String {
    crate::writer::esc_attr(s)
}

fn esc_attr_style(s: &str) -> String {
    crate::writer::esc_attr(s)
}

/// A standalone HTML rendering that preserves phrasing/paragraph/table formatting.
pub fn to_html(doc: &Document) -> String {
    let title = if doc.metadata.title.trim().is_empty() {
        "Document".to_string()
    } else {
        doc.metadata.title.clone()
    };
    let mut r = HtmlRenderer::new(doc);
    let mut body = String::new();
    if !doc.header.is_empty() {
        body.push_str("<header class=\"doc-header\">");
        r.blocks_html(&doc.header, &mut body);
        body.push_str("</header>");
    }
    body.push_str("<main class=\"doc-body\">");
    r.blocks_html(&doc.blocks, &mut body);
    body.push_str("</main>");
    if !doc.footnotes.is_empty() {
        body.push_str("<section class=\"doc-footnotes\"><h3>脚注</h3><ol>");
        for note in &doc.footnotes {
            body.push_str("<li value=\"");
            let _ = write!(body, "{}\">", note.id.max(1));
            r.blocks_html(&note.blocks, &mut body);
            body.push_str("</li>");
        }
        body.push_str("</ol></section>");
    }
    if !doc.endnotes.is_empty() {
        body.push_str("<section class=\"doc-footnotes\"><h3>尾注</h3><ol>");
        for note in &doc.endnotes {
            body.push_str("<li>");
            r.blocks_html(&note.blocks, &mut body);
            body.push_str("</li>");
        }
        body.push_str("</ol></section>");
    }
    if !doc.comments.is_empty() {
        body.push_str("<section class=\"doc-comments\"><h3>批注</h3>");
        for c in &doc.comments {
            let _ = write!(body, "<aside class=\"doc-comment\"><header>批注 #{} · {} · {}</header>", c.id, crate::writer::esc_text(&c.author), crate::writer::esc_text(&c.date));
            r.blocks_html(&c.blocks, &mut body);
            body.push_str("</aside>");
        }
        body.push_str("</section>");
    }
    if !doc.footer.is_empty() {
        body.push_str("<footer class=\"doc-footer\">");
        r.blocks_html(&doc.footer, &mut body);
        body.push_str("</footer>");
    }
    let pg = &doc.page;
    let css = format!(
        "*{{box-sizing:border-box}}html{{background:#e5e7eb}}body{{margin:0;color:#111827;font-family:'Segoe UI','Microsoft YaHei','PingFang SC',sans-serif;line-height:1.6}}article.document{{background:#fff;width:{};max-width:100%;min-height:70vh;margin:28px auto;padding:{} {} {} {};box-shadow:0 2px 10px rgba(15,23,42,.14)}}main.doc-body,.doc-header,.doc-footer{{white-space:pre-wrap;overflow-wrap:break-word}}p{{margin:0 0 10px}}h1,h2,h3,h4,h5,h6{{line-height:1.28;margin:0 0 10px;font-weight:700}}h1{{font-size:16pt}}h2{{font-size:13pt}}h3{{font-size:12pt}}h4,h5,h6{{font-size:11pt}}.title{{font-size:26pt!important;color:#17365d;margin-bottom:8pt}}.subtitle{{font-size:13pt;color:#595959;font-style:italic}}blockquote{{margin:8pt 36pt;padding-left:12pt;border-left:3px solid #cbd5e1;color:#374151;font-style:italic}}.list-marker{{display:inline-block;min-width:1.4em;text-indent:0;font-weight:600}}table.doc-table{{border-collapse:collapse;margin:10px 0 16px;max-width:100%}}table.doc-table td{{padding:4pt 6pt;vertical-align:top;min-width:24pt}}table.doc-table td p:last-child{{margin-bottom:0}}table.bordered td{{border:1px solid #6b7280}}a{{color:#0563c1}}.doc-header,.doc-footer{{font-size:9pt;color:#6b7280;margin-bottom:10pt}}.doc-footer{{margin-top:18pt;border-top:1px solid #d1d5db;padding-top:6pt}}.doc-footnotes,.doc-comments{{margin-top:24pt;padding-top:10pt;border-top:1px solid #d1d5db;font-size:10pt;color:#374151}}.doc-footnotes h3,.doc-comments h3{{font-size:12pt;margin:0 0 8pt}}.doc-comments{{font-family:'Segoe UI','Microsoft YaHei',sans-serif}}.doc-comment{{border:1px solid #f3d38a;background:#fffbeb;border-radius:8px;padding:8pt 10pt;margin-bottom:8pt}}.doc-comment header{{font-size:9pt;color:#92400e;font-weight:600;margin-bottom:4pt}}.doc-chart{{max-width:100%}}.doc-inline-image,.doc-ole-preview{{max-width:100%;height:auto}}.track-change{{padding:0 1px}}.comment-anchor{{background:#fef3c7}}.watermark-layer{{display:none}}@media print{{html{{background:#fff}}article.document{{box-shadow:none;margin:0;width:auto;max-width:none;min-height:0;padding:0}} }}",
        pt(pg.width_twips as i32),
        pt(pg.margin_top as i32),
        pt(pg.margin_right as i32),
        pt(pg.margin_bottom as i32),
        pt(pg.margin_left as i32)
    );
    format!(
        "<!DOCTYPE html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{}</style></head><body><article class=\"document\" data-producer=\"wps-word-rs\">{}</article></body></html>\n",
        crate::writer::esc_text(&title),
        css,
        body
    )
}
