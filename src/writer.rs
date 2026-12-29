//! DOCX (WordprocessingML / OPC) exporter.
//!
//! Emits a complete, standards-shaped package:
//!   [Content_Types].xml, _rels/.rels, docProps/core.xml, docProps/app.xml,
//!   word/document.xml, word/_rels/document.xml.rels, word/styles.xml,
//!   word/settings.xml, word/numbering.xml, optional header/footer parts.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::error::Result;
use crate::model::*;
use crate::zip::write_zip;

pub const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

fn xml_char_ok(c: char) -> bool {
    let u = c as u32;
    u == 0x9 || u == 0xA || u == 0xD || (0x20..=0xD7FF).contains(&u) || (0xE000..=0xFFFD).contains(&u) || (0x10000..=0x10FFFF).contains(&u)
}

pub fn esc_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if !xml_char_ok(c) {
            continue;
        }
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            _ => o.push(c),
        }
    }
    o
}

pub fn esc_attr(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if !xml_char_ok(c) {
            continue;
        }
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' => o.push_str("&#9;"),
            '\n' => o.push_str("&#10;"),
            '\r' => o.push_str("&#13;"),
            _ => o.push(c),
        }
    }
    o
}

fn color_or_black(c: &str) -> String {
    let t = c.trim().trim_start_matches('#');
    if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) {
        t.to_ascii_uppercase()
    } else {
        "000000".into()
    }
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn named_highlight(v: &str) -> &str {
    match v.to_ascii_uppercase().as_str() {
        "DARKBLUE" => "darkBlue",
        "DARKCYAN" => "darkCyan",
        "DARKGREEN" => "darkGreen",
        "DARKMAGENTA" => "darkMagenta",
        "DARKRED" => "darkRed",
        "DARKYELLOW" => "darkYellow",
        "DARKGRAY" => "darkGray",
        "LIGHTGRAY" => "lightGray",
        "YELLOW" => "yellow",
        "GREEN" => "green",
        "CYAN" => "cyan",
        "MAGENTA" => "magenta",
        "BLUE" => "blue",
        "RED" => "red",
        "BLACK" => "black",
        "WHITE" => "white",
        "NONE" => "none",
        _ => "yellow",
    }
}

fn bool_el(out: &mut String, name: &str, val: Option<bool>) {
    if let Some(v) = val {
        if v {
            let _ = write!(out, "<w:{name}/>");
        } else {
            let _ = write!(out, "<w:{name} w:val=\"0\"/>");
        }
    }
}

fn run_props_inner(out: &mut String, p: &RunProps) {
    if let Some(v) = p.bold {
        bool_el(out, "b", Some(v));
        bool_el(out, "bCs", Some(v));
    }
    if let Some(v) = p.italic {
        bool_el(out, "i", Some(v));
        bool_el(out, "iCs", Some(v));
    }
    match p.strike {
        Some(true) => out.push_str("<w:strike/>"),
        Some(false) => out.push_str("<w:strike w:val=\"0\"/>"),
        None => {}
    }
    if let Some(v) = p.all_caps {
        bool_el(out, "caps", Some(v));
    }
    if let Some(v) = p.small_caps {
        bool_el(out, "smallCaps", Some(v));
    }
    if p.font_ascii.is_some() || p.font_hansi.is_some() || p.font_east_asia.is_some() {
        out.push_str("<w:rFonts");
        if let Some(v) = &p.font_ascii {
            let _ = write!(out, " w:ascii=\"{}\"", esc_attr(v));
        }
        if let Some(v) = &p.font_hansi {
            let _ = write!(out, " w:hAnsi=\"{}\"", esc_attr(v));
        }
        if let Some(v) = &p.font_east_asia {
            let _ = write!(out, " w:eastAsia=\"{}\"", esc_attr(v));
        }
        out.push_str("/>");
    }
    if let Some(v) = p.size_half_points {
        let _ = write!(out, "<w:sz w:val=\"{v}\"/><w:szCs w:val=\"{v}\"/>");
    }
    if let Some(v) = &p.color {
        let _ = write!(out, "<w:color w:val=\"{}\"/>", color_or_black(v));
    }
    if let Some(v) = &p.underline {
        if *v {
            out.push_str("<w:u w:val=\"single\"/>");
        } else {
            out.push_str("<w:u w:val=\"none\"/>");
        }
    }
    if let Some(h) = &p.highlight {
        if is_hex_color(h) {
            let _ = write!(out, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", h.to_ascii_uppercase());
        } else if !h.eq_ignore_ascii_case("none") {
            let _ = write!(out, "<w:highlight w:val=\"{}\"/>", named_highlight(h));
        }
    }
    if let Some(v) = p.vert_align {
        let s = match v {
            VertAlign::Baseline => "baseline",
            VertAlign::Superscript => "superscript",
            VertAlign::Subscript => "subscript",
        };
        let _ = write!(out, "<w:vertAlign w:val=\"{s}\"/>");
    }
}

fn run_props_xml(out: &mut String, p: &RunProps) {
    if p.is_empty() && p.highlight.is_some() {
        // highlight with a named value might be the only property
    }
    if p.is_empty() {
        return;
    }
    out.push_str("<w:rPr>");
    run_props_inner(out, p);
    out.push_str("</w:rPr>");
}

fn format_to_props(f: &RunFormat) -> RunProps {
    RunProps {
        bold: Some(f.bold),
        italic: Some(f.italic),
        underline: Some(f.underline),
        strike: Some(f.strike),
        font_ascii: Some(f.font_ascii.clone()),
        font_hansi: Some(f.font_hansi.clone()),
        font_east_asia: Some(f.font_east_asia.clone()),
        size_half_points: Some(f.size_half_points),
        color: Some(color_or_black(&f.color)),
        highlight: f.highlight.clone().or(Some("none".into())),
        vert_align: Some(f.vert_align),
        all_caps: Some(f.all_caps),
        small_caps: Some(f.small_caps),
    }
}

fn list_num_id(kind: ListKind) -> u32 {
    match kind {
        ListKind::Bullet => 1,
        ListKind::Decimal => 2,
        ListKind::LowerLetter => 3,
        ListKind::UpperLetter => 4,
        ListKind::LowerRoman => 5,
        ListKind::UpperRoman => 6,
        ListKind::ChineseCounting => 7,
    }
}

fn para_props_inner(out: &mut String, p: &ParaProps) {
    bool_el(out, "keepNext", p.keep_next);
    bool_el(out, "pageBreakBefore", p.page_break_before);
    bool_el(out, "widowControl", p.widow_control);
    if let Some(num) = &p.numbering {
        match num {
            Some(n) => {
                let _ = write!(
                    out,
                    "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                    n.level.min(8),
                    list_num_id(n.kind)
                );
            }
            None => out.push_str("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"0\"/></w:numPr>"),
        }
    }
    if let Some(fill) = &p.shading {
        let _ = write!(out, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", esc_attr(fill));
    }
    if p.spacing_before.is_some() || p.spacing_after.is_some() || p.line.is_some() {
        out.push_str("<w:spacing");
        if let Some(v) = p.spacing_before {
            let _ = write!(out, " w:before=\"{v}\"");
        }
        if let Some(v) = p.spacing_after {
            let _ = write!(out, " w:after=\"{v}\"");
        }
        if let Some(v) = p.line {
            let _ = write!(out, " w:line=\"{v}\" w:lineRule=\"{}\"", match p.line_rule.unwrap_or(LineRule::Auto) {
                LineRule::Auto => "auto",
                LineRule::Exact => "exact",
                LineRule::AtLeast => "atLeast",
            });
        }
        out.push_str("/>");
    }
    if p.indent_left.is_some() || p.indent_right.is_some() || p.first_line.is_some() {
        out.push_str("<w:ind");
        if let Some(v) = p.indent_left {
            let _ = write!(out, " w:left=\"{v}\"");
        }
        if let Some(v) = p.indent_right {
            let _ = write!(out, " w:right=\"{v}\"");
        }
        if let Some(v) = p.first_line {
            if v < 0 {
                let _ = write!(out, " w:hanging=\"{}\"", v.abs());
            } else {
                let _ = write!(out, " w:firstLine=\"{v}\"");
            }
        }
        out.push_str("/>");
    }
    if let Some(v) = p.alignment {
        let s = match v {
            Alignment::Left => "left",
            Alignment::Center => "center",
            Alignment::Right => "right",
            Alignment::Justify => "both",
        };
        let _ = write!(out, "<w:jc w:val=\"{s}\"/>");
    }
    if let Some(v) = p.outline_level {
        if v <= 8 {
            let _ = write!(out, "<w:outlineLvl w:val=\"{v}\"/>");
        }
    }
}

fn para_props_xml(out: &mut String, p: &ParaProps) {
    if p.is_empty() {
        return;
    }
    out.push_str("<w:pPr>");
    para_props_inner(out, p);
    out.push_str("</w:pPr>");
}

fn format_to_para_props(f: &ParaFormat) -> ParaProps {
    ParaProps {
        alignment: Some(f.alignment),
        indent_left: Some(f.indent_left),
        indent_right: Some(f.indent_right),
        first_line: Some(f.first_line),
        spacing_before: Some(f.spacing_before),
        spacing_after: Some(f.spacing_after),
        line: f.line,
        line_rule: f.line_rule,
        outline_level: f.outline_level,
        keep_next: Some(f.keep_next),
        page_break_before: Some(f.page_break_before),
        widow_control: Some(f.widow_control),
        shading: f.shading.clone(),
        numbering: f.numbering.clone().map(Some),
    }
}

pub fn styles_xml(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str(XML_DECL);
    let _ = write!(out, "<w:styles xmlns:w=\"{W_NS}\">");
    out.push_str("<w:docDefaults><w:rPrDefault>");
    if doc.styles.doc_default_run.is_empty() {
        out.push_str("<w:rPr/>");
    } else {
        run_props_xml(&mut out, &doc.styles.doc_default_run);
    }
    out.push_str("</w:rPrDefault><w:pPrDefault>");
    if doc.styles.doc_default_para.is_empty() {
        out.push_str("<w:pPr/>");
    } else {
        para_props_xml(&mut out, &doc.styles.doc_default_para);
    }
    out.push_str("</w:pPrDefault></w:docDefaults>");
    for s in &doc.styles.styles {
        let _ = write!(out, "<w:style w:type=\"{}\" w:styleId=\"{}\"", s.kind.ooxml(), esc_attr(&s.id));
        if s.default {
            out.push_str(" w:default=\"1\"");
        }
        out.push('>');
        let _ = write!(out, "<w:name w:val=\"{}\"/>", esc_attr(&s.name));
        if let Some(b) = &s.based_on {
            let _ = write!(out, "<w:basedOn w:val=\"{}\"/>", esc_attr(b));
        }
        if let Some(n) = &s.next_style {
            let _ = write!(out, "<w:next w:val=\"{}\"/>", esc_attr(n));
        }
        if s.q_format {
            out.push_str("<w:qFormat/>");
        }
        para_props_xml(&mut out, &s.para);
        run_props_xml(&mut out, &s.run);
        out.push_str("</w:style>");
    }
    out.push_str("</w:styles>");
    out
}

pub fn numbering_xml() -> String {
    let mut out = String::new();
    out.push_str(XML_DECL);
    let _ = write!(out, "<w:numbering xmlns:w=\"{W_NS}\">");
    let kinds: [ListKind; 7] = [
        ListKind::Bullet,
        ListKind::Decimal,
        ListKind::LowerLetter,
        ListKind::UpperLetter,
        ListKind::LowerRoman,
        ListKind::UpperRoman,
        ListKind::ChineseCounting,
    ];
    for (idx, kind) in kinds.iter().enumerate() {
        let _ = write!(out, "<w:abstractNum w:abstractNumId=\"{idx}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
        for lvl in 0..9u32 {
            let _ = write!(out, "<w:lvl w:ilvl=\"{lvl}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{}\"/>", kind.ooxml());
            let fmt = match kind {
                ListKind::Bullet => ["•", "o", "▪"][(lvl % 3) as usize].to_string(),
                ListKind::ChineseCounting => format!("%{}、", lvl + 1),
                other => {
                    let code = match other {
                        ListKind::Decimal => "%{}.",
                        ListKind::LowerLetter => "%{}.",
                        ListKind::UpperLetter => "%{}.",
                        ListKind::LowerRoman => "%{}.",
                        ListKind::UpperRoman => "%{}.",
                        ListKind::Bullet | ListKind::ChineseCounting => unreachable!(),
                    };
                    code.replace("{}", &(lvl + 1).to_string())
                }
            };
            let _ = write!(out, "<w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/>", esc_attr(&fmt));
            let left = 720 * (lvl + 1);
            let _ = write!(out, "<w:pPr><w:ind w:left=\"{left}\" w:hanging=\"360\"/></w:pPr>");
            out.push_str("</w:lvl>");
        }
        out.push_str("</w:abstractNum>");
    }
    for (idx, kind) in kinds.iter().enumerate() {
        let num_id = list_num_id(*kind);
        let _ = write!(out, "<w:num w:numId=\"{num_id}\"><w:abstractNumId w:val=\"{idx}\"/></w:num>");
    }
    out.push_str("</w:numbering>");
    out
}

#[derive(Default)]
struct RichCollector {
    next_chart: usize,
    next_ole: usize,
    next_drawing: usize,
    next_revision: u32,
    charts: Vec<(String, String)>,
    ole_parts: Vec<(String, Vec<u8>)>,
    media_targets: HashMap<String, String>,
}

fn sanitize_part_name(name: &str) -> String {
    let base = name.rsplit('/').next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' })
        .collect();
    if cleaned.trim_matches('.').is_empty() { "media.bin".into() } else { cleaned }
}

impl RichCollector {
    fn from_doc(doc: &Document) -> Self {
        let mut c = RichCollector::default();
        let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (i, m) in doc.media.iter().enumerate() {
            let fallback_name = format!("media{}", i + 1);
            let source_name = if m.filename.is_empty() { fallback_name.as_str() } else { m.filename.as_str() };
            let mut name = sanitize_part_name(source_name);
            if !name.contains('.') {
                let by_ct = match m.content_type.as_str() {
                    "image/png" => "png", "image/jpeg" => "jpg", "image/gif" => "gif", "image/bmp" => "bmp",
                    "image/webp" => "webp", "image/svg+xml" => "svg", "image/tiff" => "tiff", _ => "bin",
                };
                name.push('.');
                name.push_str(by_ct);
            }
            let mut candidate = name.clone();
            let mut n = 2;
            while used.contains(&candidate.to_ascii_lowercase()) {
                let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "bin"));
                candidate = format!("{stem}_{n}.{ext}");
                n += 1;
            }
            used.insert(candidate.to_ascii_lowercase());
            c.media_targets.insert(m.id.clone(), format!("media/{candidate}"));
        }
        c
    }
}

struct PartWriter<'a> {
    doc: &'a Document,
    links: Vec<(String, String)>,
    link_ids: HashMap<String, String>,
    rels: Vec<(String, String, String, bool)>,
    rel_ids: HashMap<String, String>,
    next_media: usize,
    collector: &'a std::cell::RefCell<RichCollector>,
}

impl<'a> PartWriter<'a> {
    fn new(doc: &'a Document, collector: &'a std::cell::RefCell<RichCollector>) -> Self {
        Self { doc, links: Vec::new(), link_ids: HashMap::new(), rels: Vec::new(), rel_ids: HashMap::new(), next_media: 0, collector }
    }

    fn link_id(&mut self, url: &str) -> String {
        if let Some(id) = self.link_ids.get(url) {
            return id.clone();
        }
        let id = format!("rIdLink{}", self.links.len() + 1);
        self.links.push((id.clone(), url.to_string()));
        self.link_ids.insert(url.to_string(), id.clone());
        id
    }

    fn write_run(&mut self, r: &Run, out: &mut String) {
        self.write_run_tag(r, out, "t");
    }

    fn write_run_tag(&mut self, r: &Run, out: &mut String, text_tag: &str) {
        out.push_str("<w:r>");
        let props = format_to_props(&r.format);
        out.push_str("<w:rPr>");
        if let Some(id) = &r.style_id {
            if self.doc.styles.get(id).is_some() {
                let _ = write!(out, "<w:rStyle w:val=\"{}\"/>", esc_attr(id));
            }
        }
        run_props_inner(out, &props);
        out.push_str("</w:rPr>");
        let mut buf = String::new();
        let flush = |buf: &mut String, out: &mut String| {
            if !buf.is_empty() {
                let _ = write!(out, "<w:{text_tag} xml:space=\"preserve\">{}</w:{text_tag}>", esc_text(buf));
                buf.clear();
            }
        };
        for c in r.text.chars() {
            match c {
                '\r' => {}
                '\n' => {
                    flush(&mut buf, out);
                    out.push_str("<w:br/>");
                }
                '\t' => {
                    flush(&mut buf, out);
                    out.push_str("<w:tab/>");
                }
                _ => buf.push(c),
            }
        }
        flush(&mut buf, out);
        out.push_str("</w:r>");
    }

    fn media_rel(&mut self, media_id: &str) -> Option<String> {
        if let Some(id) = self.rel_ids.get(media_id) {
            return Some(id.clone());
        }
        let target = self.collector.borrow().media_targets.get(media_id).cloned()?;
        self.next_media += 1;
        let rid = format!("rIdMedia{}", self.next_media);
        self.rels.push((rid.clone(), format!("{REL_BASE}image"), target, false));
        self.rel_ids.insert(media_id.to_string(), rid.clone());
        Some(rid)
    }

    fn write_image(&mut self, im: &Image, out: &mut String) {
        let Some(rid) = self.media_rel(&im.media_id) else {
            let r = Run::new(format!("[Image: {}]", im.name), self.doc.default_run.clone());
            self.write_run(&r, out);
            return;
        };
        let cx = if im.width_emu > 0 { im.width_emu } else { 2_743_200 };
        let cy = if im.height_emu > 0 { im.height_emu } else { 1_828_800 };
        let id = {
            let mut c = self.collector.borrow_mut();
            c.next_drawing += 1;
            c.next_drawing
        };
        let name = esc_attr(if im.name.is_empty() { "Picture" } else { &im.name });
        let alt = esc_attr(&im.alt);
        let _ = write!(out, "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{id}\" name=\"{name}\" descr=\"{alt}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>");
    }

    fn write_chart(&mut self, chart: &Chart, out: &mut String) {
        let cx = if chart.width_emu > 0 { chart.width_emu } else { 5_029_200 };
        let cy = if chart.height_emu > 0 { chart.height_emu } else { 3_048_000 };
        let (rid, target, drawing_id, xml) = {
            let mut c = self.collector.borrow_mut();
            c.next_chart += 1;
            let n = c.next_chart;
            c.next_drawing += 1;
            let rid = format!("rIdChart{n}");
            let target = format!("charts/chart{n}.xml");
            let xml = chart_xml(chart);
            c.charts.push((target.clone(), xml.clone()));
            (rid, target, c.next_drawing, xml)
        };
        let _ = xml;
        self.rels.push((rid.clone(), format!("{REL_BASE}chart"), target, false));
        let name = esc_attr(if chart.title.is_empty() { "Chart" } else { &chart.title });
        let _ = write!(out, "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{drawing_id}\" name=\"{name}\"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:r=\"{R_NS}\" r:id=\"{rid}\"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>");
    }

    fn write_ole(&mut self, ole: &OleObject, out: &mut String) {
        let (rid, n) = {
            let mut c = self.collector.borrow_mut();
            c.next_ole += 1;
            c.next_drawing += 1;
            let n = c.next_ole;
            let target = format!("embeddings/oleObject{n}.bin");
            c.ole_parts.push((target.clone(), ole.data.clone()));
            (format!("rIdOle{n}"), c.next_drawing)
        };
        let _ = n;
        let target = format!("embeddings/oleObject{}.bin", self.collector.borrow().next_ole);
        self.rels.push((rid.clone(), format!("{REL_BASE}oleObject"), target, false));
        let shape_id = esc_attr(if ole.shape_id.is_empty() { "_x0000_i1025" } else { &ole.shape_id });
        let object_id = esc_attr(if ole.id.is_empty() { "_0" } else { &ole.id });
        let prog_id = esc_attr(if ole.prog_id.is_empty() { "Package" } else { &ole.prog_id });
        let preview_rid = ole.preview_media_id.as_deref().and_then(|id| self.media_rel(id));
        out.push_str("<w:r><w:object xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" w:dxaOrig=\"1440\" w:dyaOrig=\"1440\">");
        let _ = write!(out, "<v:shape id=\"{shape_id}\" type=\"#_x0000_t75\" style=\"width:120pt;height:90pt\" o:ole=\"\">");
        if let Some(prid) = preview_rid {
            let _ = write!(out, "<v:imagedata r:id=\"{prid}\" o:title=\"\"/>");
        }
        out.push_str("</v:shape>");
        let ole_name = esc_attr(if ole.name.is_empty() { "OLE Object" } else { &ole.name });
        let _ = write!(out, "<o:OLEObject Type=\"Embed\" ProgID=\"{prog_id}\" ShapeID=\"{shape_id}\" DrawAspect=\"Content\" ObjectID=\"{object_id}\" name=\"{ole_name}\" r:id=\"{rid}\"/>");
        out.push_str("</w:object></w:r>");
    }

    fn write_inline(&mut self, i: &Inline, out: &mut String) {
        match i {
            Inline::Run(r) => self.write_run(r, out),
            Inline::Hyperlink(h) => self.write_hyperlink(h, out),
            Inline::Image(im) => self.write_image(im, out),
            Inline::Chart(ch) => self.write_chart(ch, out),
            Inline::Ole(ole) => self.write_ole(ole, out),
            Inline::FootnoteReference { id } => {
                let _ = write!(out, "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/><w:vertAlign w:val=\"superscript\"/></w:rPr><w:footnoteReference w:id=\"{id}\"/></w:r>");
            }
            Inline::EndnoteReference { id } => {
                let _ = write!(out, "<w:r><w:rPr><w:rStyle w:val=\"EndnoteReference\"/><w:vertAlign w:val=\"superscript\"/></w:rPr><w:endnoteReference w:id=\"{id}\"/></w:r>");
            }
            Inline::CommentReference { id } => {
                let _ = write!(out, "<w:commentRangeStart w:id=\"{id}\"/><w:r><w:rPr><w:rStyle w:val=\"CommentReference\"/></w:rPr><w:commentReference w:id=\"{id}\"/></w:r><w:commentRangeEnd w:id=\"{id}\"/>");
            }
            Inline::Change(tc) => {
                let id: u32 = tc.info.id.parse().unwrap_or_else(|_| {
                    let mut c = self.collector.borrow_mut();
                    c.next_revision += 1;
                    9000 + c.next_revision
                });
                let tag = match tc.kind { ChangeKind::Insertion => "ins", ChangeKind::Deletion => "del" };
                let author = if tc.info.author.is_empty() { "Author" } else { &tc.info.author };
                let _ = write!(out, "<w:{tag} w:id=\"{id}\" w:author=\"{}\"", esc_attr(author));
                if !tc.info.date.is_empty() {
                    let _ = write!(out, " w:date=\"{}\"", esc_attr(&tc.info.date));
                }
                out.push('>');
                for r in &tc.runs {
                    if matches!(tc.kind, ChangeKind::Deletion) {
                        self.write_run_tag(r, out, "delText");
                    } else {
                        self.write_run(r, out);
                    }
                }
                let _ = write!(out, "</w:{tag}>");
            }
        }
    }

    fn write_hyperlink(&mut self, h: &Hyperlink, out: &mut String) {
        out.push_str("<w:hyperlink");
        if let Some(url) = &h.url {
            let id = self.link_id(url);
            let _ = write!(out, " r:id=\"{}\"", esc_attr(&id));
        }
        if let Some(anchor) = &h.anchor {
            let _ = write!(out, " w:anchor=\"{}\"", esc_attr(anchor));
        }
        if let Some(t) = &h.tooltip {
            let _ = write!(out, " w:tooltip=\"{}\"", esc_attr(t));
        }
        out.push('>');
        for r in &h.runs {
            self.write_run(r, out);
        }
        out.push_str("</w:hyperlink>");
    }

    fn write_paragraph(&mut self, p: &Paragraph, out: &mut String) {
        out.push_str("<w:p><w:pPr>");
        if let Some(id) = &p.style_id {
            if self.doc.styles.get(id).is_some() {
                let _ = write!(out, "<w:pStyle w:val=\"{}\"/>", esc_attr(id));
            }
        }
        let props = format_to_para_props(&p.format);
        para_props_inner(out, &props);
        out.push_str("</w:pPr>");
        for i in &p.inlines {
            self.write_inline(i, out);
        }
        out.push_str("</w:p>");
    }

    fn write_table(&mut self, t: &Table, out: &mut String) {
        out.push_str("<w:tbl><w:tblPr>");
        if let Some(id) = &t.style_id {
            if self.doc.styles.get(id).is_some() {
                let _ = write!(out, "<w:tblStyle w:val=\"{}\"/>", esc_attr(id));
            }
        }
        if let Some(w) = t.width_twips {
            let _ = write!(out, "<w:tblW w:w=\"{w}\" w:type=\"dxa\"/>");
        } else {
            out.push_str("<w:tblW w:w=\"0\" w:type=\"auto\"/>");
        }
        let jc = match t.alignment {
            Alignment::Center => "center",
            Alignment::Right => "right",
            _ => "left",
        };
        let _ = write!(out, "<w:jc w:val=\"{jc}\"/>");
        if t.borders {
            out.push_str("<w:tblBorders>");
            for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                let _ = write!(out, "<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>");
            }
            out.push_str("</w:tblBorders>");
        }
        out.push_str("<w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr>");
        let cols = t.column_count().max(1);
        let total = t.width_twips.unwrap_or_else(|| self.doc.page.usable_width_twips().max(7200));
        let base_w = (total / cols as u32).max(240);
        out.push_str("<w:tblGrid>");
        for _ in 0..cols {
            let _ = write!(out, "<w:gridCol w:w=\"{base_w}\"/>");
        }
        out.push_str("</w:tblGrid>");
        for row in &t.rows {
            out.push_str("<w:tr>");
            for cell in &row.cells {
                out.push_str("<w:tc><w:tcPr>");
                let span = cell.grid_span.max(1);
                // tcW is optional; omitting it keeps the table-grid default and preserves
                // round-trip fidelity for documents that did not specify per-cell widths.
                if let Some(w) = cell.width_twips {
                    let _ = write!(out, "<w:tcW w:w=\"{w}\" w:type=\"dxa\"/>");
                }
                if span > 1 {
                    let _ = write!(out, "<w:gridSpan w:val=\"{span}\"/>");
                }
                match cell.v_merge {
                    VMerge::None => {}
                    VMerge::Restart => out.push_str("<w:vMerge w:val=\"restart\"/>"),
                    VMerge::Continue => out.push_str("<w:vMerge/>"),
                }
                if let Some(fill) = &cell.shading {
                    let _ = write!(out, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{}\"/>", esc_attr(fill));
                }
                match cell.vertical_align {
                    CellVAlign::Top => {}
                    CellVAlign::Center => out.push_str("<w:vAlign w:val=\"center\"/>"),
                    CellVAlign::Bottom => out.push_str("<w:vAlign w:val=\"bottom\"/>"),
                }
                out.push_str("</w:tcPr>");
                if cell.blocks.is_empty() {
                    out.push_str("<w:p/>");
                } else {
                    self.write_blocks(&cell.blocks, out, true);
                }
                out.push_str("</w:tc>");
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
    }

    fn write_blocks(&mut self, blocks: &[Block], out: &mut String, ensure_trailing_para: bool) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => self.write_paragraph(p, out),
                Block::Table(t) => self.write_table(t, out),
            }
        }
        if ensure_trailing_para && matches!(blocks.last(), Some(Block::Table(_))) {
            out.push_str("<w:p/>");
        }
    }
}

fn relationships_xml(rels: &[(String, String, String, bool)]) -> String {
    // (Id, Type URI, Target, external)
    let mut out = String::new();
    out.push_str(XML_DECL);
    let _ = write!(out, "<Relationships xmlns=\"{REL_NS}\">");
    for (id, typ, target, external) in rels {
        let _ = write!(
            out,
            "<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"{} />",
            esc_attr(id),
            esc_attr(typ),
            esc_attr(target),
            if *external { " TargetMode=\"External\"" } else { "" }
        );
    }
    out.push_str("</Relationships>");
    out
}

fn core_xml(m: &Metadata) -> String {
    let mut out = String::new();
    out.push_str(XML_DECL);
    out.push_str("<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">");
    let _ = write!(out, "<dc:title>{}</dc:title>", esc_text(&m.title));
    let _ = write!(out, "<dc:subject>{}</dc:subject>", esc_text(&m.subject));
    let _ = write!(out, "<dc:creator>{}</dc:creator>", esc_text(&m.creator));
    let _ = write!(out, "<cp:keywords>{}</cp:keywords>", esc_text(&m.keywords));
    let _ = write!(out, "<dc:description>{}</dc:description>", esc_text(&m.description));
    let _ = write!(out, "<cp:lastModifiedBy>{}</cp:lastModifiedBy>", esc_text(&m.last_modified_by));
    if !m.revision.is_empty() {
        let _ = write!(out, "<cp:revision>{}</cp:revision>", esc_text(&m.revision));
    }
    if !m.created.is_empty() {
        let _ = write!(out, "<dcterms:created xsi:type=\"dcterms:W3CDTF\">{}</dcterms:created>", esc_text(&m.created));
    }
    if !m.modified.is_empty() {
        let _ = write!(out, "<dcterms:modified xsi:type=\"dcterms:W3CDTF\">{}</dcterms:modified>", esc_text(&m.modified));
    }
    out.push_str("</cp:coreProperties>");
    out
}

fn app_xml(doc: &Document) -> String {
    let stats = crate::edit::document_stats(doc);
    let mut out = String::new();
    out.push_str(XML_DECL);
    out.push_str("<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\">");
    out.push_str("<Template>Normal.dotm</Template><TotalTime>0</TotalTime>");
    let _ = write!(out, "<Pages>{}</Pages><Words>{}</Words><Characters>{}</Characters><Application>wps-word-rs</Application><DocSecurity>0</DocSecurity><Lines>0</Lines><Paragraphs>{}</Paragraphs><ScaleCrop>false</ScaleCrop><Company></Company><LinksUpToDate>false</LinksUpToDate><SharedDoc>false</SharedDoc><HyperlinksChanged>false</HyperlinksChanged><AppVersion>1.0</AppVersion></Properties>",
        stats.pages_estimate, stats.words, stats.characters, stats.paragraphs);
    out
}

fn content_types_xml(doc: &Document, collector: &RichCollector, has_footnotes: bool, has_endnotes: bool, has_comments: bool) -> String {
    let mut out = String::new();
    out.push_str(XML_DECL);
    out.push_str("<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">");
    out.push_str("<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>");
    out.push_str("<Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    let _ = write!(out, "<Default Extension=\"bin\" ContentType=\"application/vnd.openxmlformats-officedocument.oleObject\"/>");
    let mut defaults: HashMap<String, String> = HashMap::new();
    for m in &doc.media {
        let mut ext = m.filename.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if ext == m.filename.to_ascii_lowercase() || ext.is_empty() {
            ext = match m.content_type.as_str() {
                "image/png" => "png", "image/jpeg" => "jpg", "image/gif" => "gif", "image/bmp" => "bmp",
                "image/webp" => "webp", "image/svg+xml" => "svg", "image/tiff" => "tif", _ => "bin",
            }.to_string();
        }
        let ct = if m.content_type.is_empty() { mime_for_ext(&ext).to_string() } else { m.content_type.clone() };
        defaults.insert(ext, ct);
    }
    for (ext, ct) in defaults {
        if ext == "xml" || ext == "rels" { continue; }
        let _ = write!(out, "<Default Extension=\"{}\" ContentType=\"{}\"/>", esc_attr(&ext), esc_attr(&ct));
    }
    out.push_str("<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>");
    out.push_str("<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>");
    out.push_str("<Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>");
    out.push_str("<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>");
    if !doc.header.is_empty() || doc.page.watermark.is_some() {
        out.push_str("<Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>");
    }
    if !doc.footer.is_empty() {
        out.push_str("<Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>");
    }
    if has_footnotes {
        out.push_str("<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/>");
    }
    if has_endnotes {
        out.push_str("<Override PartName=\"/word/endnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml\"/>");
    }
    if has_comments {
        out.push_str("<Override PartName=\"/word/comments.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml\"/>");
    }
    for (target, _) in &collector.charts {
        let _ = write!(out, "<Override PartName=\"/word/{}\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>", esc_attr(target));
    }
    out.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>");
    out.push_str("<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>");
    out.push_str("</Types>");
    out
}

fn settings_xml(doc: &Document) -> String {
    let mut out = String::new();
    out.push_str(XML_DECL);
    let _ = write!(out, "<w:settings xmlns:w=\"{W_NS}\"><w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"420\"/><w:characterSpacingControl w:val=\"compressPunctuation\"/>");
    if doc.track_changes {
        out.push_str("<w:trackChanges/>");
    }
    out.push_str("<w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat><w:themeFontLang w:val=\"en-US\" w:eastAsia=\"zh-CN\"/></w:settings>");
    out
}

fn chart_title_xml(title: &str) -> String {
    let mut s = String::new();
    let _ = write!(s, "<c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"zh-CN\" sz=\"1400\" b=\"1\"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title>", esc_text(title));
    s
}

fn chart_str_pts(cats: &[String]) -> String {
    let mut s = String::new();
    for (i, c) in cats.iter().enumerate() {
        let _ = write!(s, "<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", esc_text(c));
    }
    s
}

fn chart_num_pts(values: &[f64]) -> String {
    let mut s = String::new();
    for (i, v) in values.iter().enumerate() {
        let _ = write!(s, "<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>");
    }
    s
}

fn chart_ser_xml(idx: usize, ser: &ChartSeries, cats: &[String], x_numeric: bool) -> String {
    let mut s = String::new();
    let _ = write!(s, "<c:ser><c:idx val=\"{idx}\"/><c:order val=\"{idx}\"/><c:tx><c:v>{}</c:v></c:tx>", esc_text(&ser.name));
    if x_numeric {
        let xs: Vec<f64> = cats.iter().enumerate().map(|(i, c)| c.trim().parse::<f64>().unwrap_or((i + 1) as f64)).collect();
        let _ = write!(s, "<c:xVal><c:numRef><c:f>Sheet1!$A$2:$A${}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>{}</c:numCache></c:numRef></c:xVal>", xs.len() + 1, xs.len(), chart_num_pts(&xs));
    } else {
        let _ = write!(s, "<c:cat><c:strRef><c:f>Sheet1!$A$2:$A${}</c:f><c:strCache><c:ptCount val=\"{}\"/>{}</c:strCache></c:strRef></c:cat>", cats.len() + 1, cats.len(), chart_str_pts(cats));
    }
    let tag = if x_numeric { "yVal" } else { "val" };
    let _ = write!(s, "<c:{tag}><c:numRef><c:f>Sheet1!$B$2:$B${}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>{}</c:numCache></c:numRef></c:{tag}>", ser.values.len() + 1, ser.values.len(), chart_num_pts(&ser.values));
    if !x_numeric {
        s.push_str("<c:invertIfNegative val=\"0\"/>");
    }
    s.push_str("</c:ser>");
    s
}

fn chart_cat_axes(horizontal_bar: bool) -> String {
    let (cat_pos, val_pos, cross_between) = if horizontal_bar { ("l", "b", "between") } else { ("b", "l", "between") };
    format!("<c:catAx><c:axId val=\"111111111\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{cat_pos}\"/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"222222222\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx><c:valAx><c:axId val=\"222222222\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{val_pos}\"/><c:majorGridlines/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"111111111\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"{cross_between}\"/></c:valAx>")
}

fn chart_val_axes_xy() -> &'static str {
    "<c:valAx><c:axId val=\"111111111\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:majorGridlines/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"222222222\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"midCat\"/></c:valAx><c:valAx><c:axId val=\"222222222\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"111111111\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"midCat\"/></c:valAx>"
}

fn chart_xml(ch: &Chart) -> String {
    let mut cats = ch.categories.clone();
    if cats.is_empty() {
        let n = ch.series.iter().map(|s| s.values.len()).max().unwrap_or(0);
        cats = (1..=n).map(|i| i.to_string()).collect();
    }
    let mut out = String::new();
    out.push_str(XML_DECL);
    out.push_str("<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:chart>");
    if !ch.title.is_empty() {
        out.push_str(&chart_title_xml(&ch.title));
        out.push_str("<c:autoTitleDeleted val=\"0\"/>");
    } else {
        out.push_str("<c:autoTitleDeleted val=\"1\"/>");
    }
    out.push_str("<c:plotArea><c:layout/>");
    match ch.kind {
        ChartKind::Column | ChartKind::Bar => {
            let horizontal = matches!(ch.kind, ChartKind::Bar);
            let _ = write!(out, "<c:barChart><c:barDir val=\"{}\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>", if horizontal { "bar" } else { "col" });
            for (i, s) in ch.series.iter().enumerate() { out.push_str(&chart_ser_xml(i, s, &cats, false)); }
            out.push_str("<c:gapWidth val=\"150\"/><c:axId val=\"111111111\"/><c:axId val=\"222222222\"/></c:barChart>");
            out.push_str(&chart_cat_axes(horizontal));
        }
        ChartKind::Line => {
            out.push_str("<c:lineChart><c:grouping val=\"standard\"/><c:varyColors val=\"0\"/>");
            for (i, s) in ch.series.iter().enumerate() { out.push_str(&chart_ser_xml(i, s, &cats, false)); }
            out.push_str("<c:marker val=\"1\"/><c:smooth val=\"0\"/><c:axId val=\"111111111\"/><c:axId val=\"222222222\"/></c:lineChart>");
            out.push_str(&chart_cat_axes(false));
        }
        ChartKind::Area => {
            out.push_str("<c:areaChart><c:grouping val=\"standard\"/><c:varyColors val=\"0\"/>");
            for (i, s) in ch.series.iter().enumerate() { out.push_str(&chart_ser_xml(i, s, &cats, false)); }
            out.push_str("<c:axId val=\"111111111\"/><c:axId val=\"222222222\"/></c:areaChart>");
            out.push_str(&chart_cat_axes(false));
        }
        ChartKind::Pie => {
            out.push_str("<c:pieChart><c:varyColors val=\"1\"/>");
            for (i, s) in ch.series.iter().enumerate() { out.push_str(&chart_ser_xml(i, s, &cats, false)); }
            out.push_str("</c:pieChart>");
        }
        ChartKind::Scatter => {
            out.push_str("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>");
            for (i, s) in ch.series.iter().enumerate() { out.push_str(&chart_ser_xml(i, s, &cats, true)); }
            out.push_str("<c:axId val=\"111111111\"/><c:axId val=\"222222222\"/></c:scatterChart>");
            out.push_str(chart_val_axes_xy());
        }
    }
    out.push_str("</c:plotArea>");
    if !matches!(ch.kind, ChartKind::Pie) && !ch.series.is_empty() {
        out.push_str("<c:legend><c:legendPos val=\"r\"/><c:overlay val=\"0\"/></c:legend>");
    }
    out.push_str("<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>");
    out
}

fn watermark_xml(wm: &Watermark) -> String {
    let color = norm_hex_color(&wm.color);
    let rotation = if wm.diagonal { 315 } else { 0 };
    let opacity = wm.opacity.clamp(0.02, 1.0);
    let size = wm.font_size_pt.max(8);
    let mut out = String::new();
    let _ = write!(
        out,
        "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:pict><v:shape id=\"PowerPlusWaterMarkObject\" o:spid=\"_x0000_s2049\" type=\"#_x0000_t136\" style=\"position:absolute;margin-left:0;margin-top:0;width:468pt;height:117pt;rotation:{rotation};z-index:-251658752;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" fillcolor=\"#{color}\" o:opacity=\"{opacity}\"><v:fill opacity=\"{opacity}\" color=\"#{color}\"/><v:textpath style=\"font-family:宋体;font-size:{size}pt\" string=\"{}\"/></v:shape></w:pict></w:r></w:p>",
        esc_attr(&wm.text)
    );
    out
}

fn norm_hex_color(c: &str) -> String {
    let t = c.trim().trim_start_matches('#');
    if t.len() == 6 && t.chars().all(|ch| ch.is_ascii_hexdigit()) { t.to_ascii_uppercase() } else { "BFBFBF".into() }
}

pub fn write_docx(doc: &Document) -> Result<Vec<u8>> {
    let has_watermark = doc.page.watermark.is_some();
    let has_header = !doc.header.is_empty() || has_watermark;
    let has_footer = !doc.footer.is_empty();
    let collector_cell = std::cell::RefCell::new(RichCollector::from_doc(doc));
    let collector = &collector_cell;

    // Body
    let mut body_writer = PartWriter::new(doc, collector);
    let mut body = String::new();
    if doc.blocks.is_empty() {
        body.push_str("<w:p/>");
    } else {
        body_writer.write_blocks(&doc.blocks, &mut body, true);
    }

    let mut hdr_xml = String::new();
    let mut hdr_links: Vec<(String, String)> = Vec::new();
    let mut hdr_rels: Vec<(String, String, String, bool)> = Vec::new();
    if has_header {
        hdr_xml.push_str(XML_DECL);
        let _ = write!(hdr_xml, "<w:hdr xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">");
        let mut hw = PartWriter::new(doc, collector);
        hw.write_blocks(&doc.header, &mut hdr_xml, true);
        if let Some(wm) = &doc.page.watermark {
            hdr_xml.push_str(&watermark_xml(wm));
        }
        hdr_links = hw.links;
        hdr_rels = hw.rels;
        hdr_xml.push_str("</w:hdr>");
    }
    let mut ftr_xml = String::new();
    let mut ftr_links: Vec<(String, String)> = Vec::new();
    let mut ftr_rels: Vec<(String, String, String, bool)> = Vec::new();
    if has_footer {
        ftr_xml.push_str(XML_DECL);
        let _ = write!(ftr_xml, "<w:ftr xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">");
        let mut fw = PartWriter::new(doc, collector);
        fw.write_blocks(&doc.footer, &mut ftr_xml, true);
        ftr_links = fw.links;
        ftr_rels = fw.rels;
        ftr_xml.push_str("</w:ftr>");
    }

    // Notes and comments parts.
    let (need_fn, need_en, need_cm) = document_rich_flags(doc);
    let has_footnotes = need_fn || !doc.footnotes.is_empty();
    let has_endnotes = need_en || !doc.endnotes.is_empty();
    let has_comments = need_cm || !doc.comments.is_empty();
    let mut footnotes_xml = String::new();
    let mut fn_links: Vec<(String, String)> = Vec::new();
    let mut fn_rels: Vec<(String, String, String, bool)> = Vec::new();
    if has_footnotes {
        let mut nw = PartWriter::new(doc, collector);
        footnotes_xml = notes_part_xml("footnotes", "footnote", &doc.footnotes, &mut nw);
        fn_links = nw.links;
        fn_rels = nw.rels;
    }
    let mut endnotes_xml = String::new();
    let mut en_links: Vec<(String, String)> = Vec::new();
    let mut en_rels: Vec<(String, String, String, bool)> = Vec::new();
    if has_endnotes {
        let mut nw = PartWriter::new(doc, collector);
        endnotes_xml = notes_part_xml("endnotes", "endnote", &doc.endnotes, &mut nw);
        en_links = nw.links;
        en_rels = nw.rels;
    }
    let mut comments_xml = String::new();
    let mut cm_links: Vec<(String, String)> = Vec::new();
    let mut cm_rels: Vec<(String, String, String, bool)> = Vec::new();
    if has_comments {
        let mut cw = PartWriter::new(doc, collector);
        comments_xml = comments_part_xml(&doc.comments, &mut cw);
        cm_links = cw.links;
        cm_rels = cw.rels;
    }

    // document.xml
    let mut document = String::new();
    document.push_str(XML_DECL);
    let _ = write!(document, "<w:document xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\"><w:body>");
    document.push_str(&body);
    document.push_str("<w:sectPr>");
    if has_header {
        document.push_str("<w:headerReference w:type=\"default\" r:id=\"rIdHeader\"/>");
    }
    if has_footer {
        document.push_str("<w:footerReference w:type=\"default\" r:id=\"rIdFooter\"/>");
    }
    let pg = &doc.page;
    let _ = write!(document, "<w:pgSz w:w=\"{}\" w:h=\"{}\"", pg.width_twips.max(1), pg.height_twips.max(1));
    if pg.landscape {
        document.push_str(" w:orient=\"landscape\"");
    }
    document.push_str("/>");
    let _ = write!(document, "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"{}\"/>",
        pg.margin_top, pg.margin_right, pg.margin_bottom, pg.margin_left, pg.header_distance, pg.footer_distance, pg.gutter);
    let _ = write!(document, "<w:cols w:num=\"{}\" w:space=\"{}\"{}/>", pg.columns.max(1), pg.column_space_twips, if pg.column_separator { " w:sep=\"1\"" } else { "" });
    document.push_str("</w:sectPr></w:body></w:document>");

    // Relationships
    let mut drels: Vec<(String, String, String, bool)> = vec![
        ("rIdStyle".into(), format!("{REL_BASE}styles"), "styles.xml".into(), false),
        ("rIdSettings".into(), format!("{REL_BASE}settings"), "settings.xml".into(), false),
        ("rIdNumbering".into(), format!("{REL_BASE}numbering"), "numbering.xml".into(), false),
    ];
    if has_header {
        drels.push(("rIdHeader".into(), format!("{REL_BASE}header"), "header1.xml".into(), false));
    }
    if has_footer {
        drels.push(("rIdFooter".into(), format!("{REL_BASE}footer"), "footer1.xml".into(), false));
    }
    if has_footnotes {
        drels.push(("rIdFootnotes".into(), format!("{REL_BASE}footnotes"), "footnotes.xml".into(), false));
    }
    if has_endnotes {
        drels.push(("rIdEndnotes".into(), format!("{REL_BASE}endnotes"), "endnotes.xml".into(), false));
    }
    if has_comments {
        drels.push(("rIdComments".into(), format!("{REL_BASE}comments"), "comments.xml".into(), false));
    }
    for rel in &body_writer.rels {
        drels.push(rel.clone());
    }
    for (id, url) in &body_writer.links {
        drels.push((id.clone(), format!("{REL_BASE}hyperlink"), url.clone(), true));
    }
    let doc_rels = relationships_xml(&drels);

    let root_rels = relationships_xml(&[
        ("rId1".into(), format!("{REL_BASE}officeDocument"), "word/document.xml".into(), false),
        ("rId2".into(), "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties".into(), "docProps/core.xml".into(), false),
        ("rId3".into(), format!("{REL_BASE}extended-properties"), "docProps/app.xml".into(), false),
    ]);

    let coll = collector.borrow();
    let content_types = content_types_xml(doc, &coll, has_footnotes, has_endnotes, has_comments);
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    let mut add = |name: &str, content: String| parts.push((name.to_string(), content.into_bytes()));
    add("[Content_Types].xml", content_types);
    add("_rels/.rels", root_rels);
    add("word/document.xml", document);
    add("word/_rels/document.xml.rels", doc_rels);
    add("word/styles.xml", styles_xml(doc));
    add("word/settings.xml", settings_xml(doc));
    add("word/numbering.xml", numbering_xml());
    if has_header {
        add("word/header1.xml", hdr_xml);
        let mut rels = hdr_rels.clone();
        for (id, url) in &hdr_links {
            rels.push((id.clone(), format!("{REL_BASE}hyperlink"), url.clone(), true));
        }
        if !rels.is_empty() {
            add("word/_rels/header1.xml.rels", relationships_xml(&rels));
        }
    }
    if has_footer {
        add("word/footer1.xml", ftr_xml);
        let mut rels = ftr_rels.clone();
        for (id, url) in &ftr_links {
            rels.push((id.clone(), format!("{REL_BASE}hyperlink"), url.clone(), true));
        }
        if !rels.is_empty() {
            add("word/_rels/footer1.xml.rels", relationships_xml(&rels));
        }
    }
    if has_footnotes {
        add("word/footnotes.xml", footnotes_xml);
        let mut rels = fn_rels.clone();
        for (id, url) in &fn_links {
            rels.push((id.clone(), format!("{REL_BASE}hyperlink"), url.clone(), true));
        }
        if !rels.is_empty() {
            add("word/_rels/footnotes.xml.rels", relationships_xml(&rels));
        }
    }
    if has_endnotes {
        add("word/endnotes.xml", endnotes_xml);
        let mut rels = en_rels.clone();
        for (id, url) in &en_links {
            rels.push((id.clone(), format!("{REL_BASE}hyperlink"), url.clone(), true));
        }
        if !rels.is_empty() {
            add("word/_rels/endnotes.xml.rels", relationships_xml(&rels));
        }
    }
    if has_comments {
        add("word/comments.xml", comments_xml);
        let mut rels = cm_rels.clone();
        for (id, url) in &cm_links {
            rels.push((id.clone(), format!("{REL_BASE}hyperlink"), url.clone(), true));
        }
        if !rels.is_empty() {
            add("word/_rels/comments.xml.rels", relationships_xml(&rels));
        }
    }
    for (target, xml) in &coll.charts {
        add(&format!("word/{target}"), xml.clone());
    }
    add("docProps/core.xml", core_xml(&doc.metadata));
    add("docProps/app.xml", app_xml(doc));
    drop(add);
    for m in &doc.media {
        if let Some(target) = coll.media_targets.get(&m.id) {
            parts.push((format!("word/{target}"), m.data.clone()));
        }
    }
    for (target, data) in &coll.ole_parts {
        parts.push((format!("word/{target}"), data.clone()));
    }
    drop(coll);
    Ok(write_zip(&parts))
}

fn notes_part_xml(root_tag: &str, item_tag: &str, notes: &[Note], writer: &mut PartWriter<'_>) -> String {
    let mut out = String::new();
    out.push_str(XML_DECL);
    let _ = write!(out, "<w:{root_tag} xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\">");
    let _ = write!(out, "<w:{item_tag} w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:{item_tag}>");
    let _ = write!(out, "<w:{item_tag} w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{item_tag}>");
    for note in notes {
        let _ = write!(out, "<w:{item_tag} w:id=\"{}\">", note.id);
        let mut inner = String::new();
        writer.write_blocks(&note.blocks, &mut inner, false);
        if inner.is_empty() {
            out.push_str("<w:p/>");
        } else {
            out.push_str(&inner);
        }
        let _ = write!(out, "</w:{item_tag}>");
    }
    let _ = write!(out, "</w:{root_tag}>");
    out
}

fn comments_part_xml(comments: &[Comment], writer: &mut PartWriter<'_>) -> String {
    let mut out = String::new();
    out.push_str(XML_DECL);
    let _ = write!(out, "<w:comments xmlns:w=\"{W_NS}\" xmlns:r=\"{R_NS}\">");
    for c in comments {
        let mut start = format!("<w:comment w:id=\"{}\" w:author=\"{}\" w:initials=\"{}\"", c.id, esc_attr(&c.author), esc_attr(&c.initials));
        if !c.date.is_empty() {
            let _ = write!(start, " w:date=\"{}\"", esc_attr(&c.date));
        }
        start.push('>');
        out.push_str(&start);
        let mut inner = String::new();
        writer.write_blocks(&c.blocks, &mut inner, false);
        out.push_str(&inner);
        out.push_str("</w:comment>");
    }
    out.push_str("</w:comments>");
    out
}

fn document_rich_flags(doc: &Document) -> (bool, bool, bool) {
    let mut f = false;
    let mut e = false;
    let mut c = false;
    fn scan(blocks: &[Block], f: &mut bool, e: &mut bool, c: &mut bool) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for i in &p.inlines {
                        match i {
                            Inline::FootnoteReference { .. } => *f = true,
                            Inline::EndnoteReference { .. } => *e = true,
                            Inline::CommentReference { .. } => *c = true,
                            _ => {}
                        }
                    }
                }
                Block::Table(t) => {
                    for r in &t.rows {
                        for cell in &r.cells {
                            scan(&cell.blocks, f, e, c);
                        }
                    }
                }
            }
        }
    }
    scan(&doc.blocks, &mut f, &mut e, &mut c);
    scan(&doc.header, &mut f, &mut e, &mut c);
    scan(&doc.footer, &mut f, &mut e, &mut c);
    for n in &doc.footnotes { scan(&n.blocks, &mut f, &mut e, &mut c); }
    for n in &doc.endnotes { scan(&n.blocks, &mut f, &mut e, &mut c); }
    for cm in &doc.comments { scan(&cm.blocks, &mut f, &mut e, &mut c); }
    (f, e, c)
}
