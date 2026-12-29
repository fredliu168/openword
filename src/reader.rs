//! DOCX (WordprocessingML / OPC) importer.
//!
//! Reconstructed pipeline (all OPC parts located through package member names):
//!   word/document.xml  -> w:body -> w:p / w:tbl -> w:r -> w:t
//!   word/styles.xml    -> docDefaults + w:style (basedOn chains, toggles)
//!   word/numbering.xml -> w:abstractNum/w:lvl/w:numFmt + w:num mapping
//!   word/theme/theme1.xml -> major/minor fonts for rFonts theme references
//!   word/_rels/document.xml.rels -> hyperlinks + header/footer targets
//!   docProps/core.xml  -> Dublin Core metadata

use std::cell::RefCell;
use std::collections::HashMap;

use roxmltree::{Document as XmlDoc, Node};

use crate::error::{Error, Result};
use crate::model::*;
use crate::zip::ZipArchive;

#[derive(Debug, Clone, Default)]
struct Rel {
    target: String,
    external: bool,
    rel_type: String,
}

type Rels = HashMap<String, Rel>;

#[derive(Debug, Clone)]
struct ThemeFonts {
    major_latin: String,
    minor_latin: String,
    major_ea: String,
    minor_ea: String,
}

impl Default for ThemeFonts {
    fn default() -> Self {
        Self {
            major_latin: "Calibri Light".into(),
            minor_latin: "Calibri".into(),
            major_ea: "宋体".into(),
            minor_ea: "宋体".into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Numbering {
    abstracts: HashMap<u32, HashMap<u8, ListKind>>,
    nums: HashMap<u32, u32>,
}

impl Numbering {
    fn lookup(&self, num_id: u32, level: u8) -> Option<ListRef> {
        let abs = *self.nums.get(&num_id)?;
        let levels = self.abstracts.get(&abs)?;
        let kind = levels.get(&level).or_else(|| levels.get(&0)).copied()?;
        Some(ListRef { level: level.min(8), kind })
    }
}

fn local<'a, 'input>(n: Node<'a, 'input>) -> &'input str {
    n.tag_name().name()
}

fn attr_local<'a, 'input>(n: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    n.attributes()
        .find(|a| a.name() == name)
        .map(|a| a.value())
}

fn child<'a, 'input>(n: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    n.children().find(|c| c.is_element() && local(*c) == name)
}

fn text_content<'a, 'input>(n: Node<'a, 'input>) -> String {
    let mut s = String::new();
    for d in n.descendants().filter(|d| d.is_text()) {
        if let Some(t) = d.text() {
            s.push_str(t);
        }
    }
    s
}

fn parse_bool_attr(v: Option<&str>) -> bool {
    match v {
        None => true,
        Some(s) => !matches!(s.trim(), "false" | "0" | "off" | "none"),
    }
}

fn parse_u32(v: Option<&str>) -> Option<u32> {
    v.and_then(|s| s.trim().parse::<f64>().ok()).and_then(|f| {
        if f.is_finite() && f >= 0.0 && f <= u32::MAX as f64 {
            Some(f.round() as u32)
        } else {
            None
        }
    })
}

fn parse_i32(v: Option<&str>) -> Option<i32> {
    v.and_then(|s| s.trim().parse::<f64>().ok()).and_then(|f| {
        if f.is_finite() && f >= i32::MIN as f64 && f <= i32::MAX as f64 {
            Some(f.round() as i32)
        } else {
            None
        }
    })
}

fn clean_color(s: &str) -> Option<String> {
    let t = s.trim().trim_start_matches('#');
    if t.eq_ignore_ascii_case("auto") {
        return Some("000000".into());
    }
    if t.len() == 6 && t.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(t.to_ascii_uppercase())
    } else {
        None
    }
}

fn decode_xml_bytes(b: &[u8]) -> Result<String> {
    if b.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&units).map_err(|e| Error::Xml(e.to_string()));
    }
    if b.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16(&units).map_err(|e| Error::Xml(e.to_string()));
    }
    let body = if b.starts_with(&[0xEF, 0xBB, 0xBF]) { &b[3..] } else { b };
    String::from_utf8(body.to_vec()).map_err(|e| Error::Xml(format!("invalid UTF-8: {e}")))
}

fn parse_theme(data: Option<&[u8]>) -> ThemeFonts {
    let mut fonts = ThemeFonts::default();
    let Some(data) = data else { return fonts };
    let Ok(text) = decode_xml_bytes(data) else { return fonts };
    let Ok(doc) = XmlDoc::parse(&text) else { return fonts };
    for n in doc.descendants().filter(|n| n.is_element()) {
        let lname = local(n);
        if lname == "majorFont" || lname == "minorFont" {
            let latin = n
                .children()
                .find(|c| c.is_element() && local(*c) == "latin")
                .and_then(|c| attr_local(c, "typeface"))
                .unwrap_or("");
            let ea = n
                .children()
                .find(|c| c.is_element() && local(*c) == "ea")
                .and_then(|c| attr_local(c, "typeface"))
                .unwrap_or("");
            // Some producers put the East Asian face in a script="Hans" font entry.
            let hans = n
                .children()
                .find(|c| c.is_element() && local(*c) == "font" && attr_local(*c, "script") == Some("Hans"))
                .and_then(|c| attr_local(c, "typeface"))
                .unwrap_or("");
            let ea_choice = if !ea.trim().is_empty() { ea } else { hans };
            if lname == "majorFont" {
                if !latin.is_empty() {
                    fonts.major_latin = latin.to_string();
                }
                if !ea_choice.is_empty() {
                    fonts.major_ea = ea_choice.to_string();
                }
            } else {
                if !latin.is_empty() {
                    fonts.minor_latin = latin.to_string();
                }
                if !ea_choice.is_empty() {
                    fonts.minor_ea = ea_choice.to_string();
                }
            }
        }
    }
    fonts
}

fn parse_numbering(data: Option<&[u8]>) -> Numbering {
    let mut num = Numbering::default();
    let Some(data) = data else { return num };
    let Ok(text) = decode_xml_bytes(data) else { return num };
    let Ok(doc) = XmlDoc::parse(&text) else { return num };
    let root = doc.root_element();
    for n in root.children().filter(|n| n.is_element()) {
        match local(n) {
            "abstractNum" => {
                let Some(id) = parse_u32(attr_local(n, "abstractNumId")) else { continue };
                let mut levels = HashMap::new();
                for lvl in n.children().filter(|c| c.is_element() && local(*c) == "lvl") {
                    let ilvl = parse_u32(attr_local(lvl, "ilvl")).unwrap_or(0) as u8;
                    let fmt = child(lvl, "numFmt").and_then(|c| attr_local(c, "val")).unwrap_or("bullet");
                    levels.insert(ilvl, ListKind::from_ooxml(fmt));
                }
                num.abstracts.insert(id, levels);
            }
            "num" => {
                let Some(id) = parse_u32(attr_local(n, "numId")) else { continue };
                if let Some(abs) = child(n, "abstractNumId").and_then(|c| parse_u32(attr_local(c, "val"))) {
                    num.nums.insert(id, abs);
                }
            }
            _ => {}
        }
    }
    num
}

fn parse_run_props(rpr: Node<'_, '_>, theme: &ThemeFonts) -> RunProps {
    let mut p = RunProps::default();
    for c in rpr.children().filter(|c| c.is_element()) {
        match local(c) {
            "b" => p.bold = Some(parse_bool_attr(attr_local(c, "val"))),
            "i" => p.italic = Some(parse_bool_attr(attr_local(c, "val"))),
            "strike" | "dstrike" => p.strike = Some(parse_bool_attr(attr_local(c, "val"))),
            "u" => {
                let v = attr_local(c, "val").unwrap_or("single");
                p.underline = Some(!matches!(v, "none" | "0" | "false"));
            }
            "caps" => p.all_caps = Some(parse_bool_attr(attr_local(c, "val"))),
            "smallCaps" => p.small_caps = Some(parse_bool_attr(attr_local(c, "val"))),
            "rFonts" => {
                let ascii = attr_local(c, "ascii").filter(|s| !s.is_empty());
                let hansi = attr_local(c, "hAnsi").filter(|s| !s.is_empty());
                let ea = attr_local(c, "eastAsia").filter(|s| !s.is_empty());
                if let Some(v) = ascii {
                    p.font_ascii = Some(v.to_string());
                }
                if let Some(v) = hansi {
                    p.font_hansi = Some(v.to_string());
                }
                if let Some(v) = ea {
                    p.font_east_asia = Some(v.to_string());
                }
                let theme_font = |name: &str| -> Option<String> {
                    let s = match name {
                        "majorHAnsi" | "majorAscii" => &theme.major_latin,
                        "minorHAnsi" | "minorAscii" => &theme.minor_latin,
                        "majorEastAsia" => &theme.major_ea,
                        "minorEastAsia" => &theme.minor_ea,
                        _ => return None,
                    };
                    Some(s.clone())
                };
                if p.font_ascii.is_none() {
                    if let Some(v) = attr_local(c, "asciiTheme").and_then(theme_font) {
                        p.font_ascii = Some(v);
                    }
                }
                if p.font_hansi.is_none() {
                    if let Some(v) = attr_local(c, "hAnsiTheme").and_then(theme_font) {
                        p.font_hansi = Some(v);
                    }
                }
                if p.font_east_asia.is_none() {
                    if let Some(v) = attr_local(c, "eastAsiaTheme").and_then(theme_font) {
                        p.font_east_asia = Some(v);
                    }
                }
            }
            "sz" => {
                if let Some(v) = parse_u32(attr_local(c, "val")) {
                    if v > 0 && v <= 65535 {
                        p.size_half_points = Some(v);
                    }
                }
            }
            "color" => {
                if let Some(rgb) = attr_local(c, "val").and_then(clean_color) {
                    p.color = Some(rgb);
                }
            }
            "highlight" => {
                if let Some(v) = attr_local(c, "val") {
                    p.highlight = Some(v.to_ascii_uppercase());
                }
            }
            "shd" => {
                if p.highlight.is_none() {
                    let fill = attr_local(c, "fill").unwrap_or("");
                    if !fill.eq_ignore_ascii_case("auto") && !fill.is_empty() {
                        if let Some(hex) = clean_color(fill) {
                            p.highlight = Some(hex);
                        }
                    }
                }
            }
            "vertAlign" => {
                p.vert_align = Some(match attr_local(c, "val") {
                    Some("superscript") => VertAlign::Superscript,
                    Some("subscript") => VertAlign::Subscript,
                    _ => VertAlign::Baseline,
                });
            }
            "rStyle" => {}
            _ => {}
        }
    }
    p
}

fn parse_num_ref(numpr: Node<'_, '_>, numbering: &Numbering) -> Option<Option<ListRef>> {
    let num_id = child(numpr, "numId").and_then(|c| parse_u32(attr_local(c, "val")))?;
    if num_id == 0 {
        return Some(None);
    }
    let ilvl = child(numpr, "ilvl").and_then(|c| parse_u32(attr_local(c, "val"))).unwrap_or(0) as u8;
    Some(numbering.lookup(num_id, ilvl))
}

fn parse_para_props(ppr: Node<'_, '_>, numbering: &Numbering) -> ParaProps {
    let mut p = ParaProps::default();
    for c in ppr.children().filter(|c| c.is_element()) {
        match local(c) {
            "jc" => {
                p.alignment = match attr_local(c, "val").unwrap_or("left") {
                    "center" => Some(Alignment::Center),
                    "right" | "end" => Some(Alignment::Right),
                    "both" | "distribute" => Some(Alignment::Justify),
                    "left" | "start" => Some(Alignment::Left),
                    _ => None,
                };
            }
            "ind" => {
                if let Some(v) = parse_i32(attr_local(c, "left").or_else(|| attr_local(c, "start"))) {
                    p.indent_left = Some(v);
                }
                if let Some(v) = parse_i32(attr_local(c, "right").or_else(|| attr_local(c, "end"))) {
                    p.indent_right = Some(v);
                }
                if let Some(v) = parse_i32(attr_local(c, "hanging")) {
                    p.first_line = Some(-v);
                } else if let Some(v) = parse_i32(attr_local(c, "firstLine")) {
                    p.first_line = Some(v);
                }
            }
            "spacing" => {
                if let Some(v) = parse_u32(attr_local(c, "before")) {
                    p.spacing_before = Some(v);
                }
                if let Some(v) = parse_u32(attr_local(c, "after")) {
                    p.spacing_after = Some(v);
                }
                if let Some(v) = parse_u32(attr_local(c, "line")) {
                    p.line = Some(v);
                }
                if let Some(rule) = attr_local(c, "lineRule") {
                    p.line_rule = Some(match rule {
                        "exact" => LineRule::Exact,
                        "atLeast" => LineRule::AtLeast,
                        _ => LineRule::Auto,
                    });
                }
            }
            "outlineLvl" => {
                if let Some(v) = parse_u32(attr_local(c, "val")) {
                    p.outline_level = Some(v.min(255) as u8);
                }
            }
            "keepNext" => p.keep_next = Some(parse_bool_attr(attr_local(c, "val"))),
            "pageBreakBefore" => p.page_break_before = Some(parse_bool_attr(attr_local(c, "val"))),
            "widowControl" => p.widow_control = Some(parse_bool_attr(attr_local(c, "val"))),
            "shd" => {
                let fill = attr_local(c, "fill").unwrap_or("");
                if !fill.eq_ignore_ascii_case("auto") && !fill.is_empty() {
                    if let Some(hex) = clean_color(fill) {
                        p.shading = Some(hex);
                    }
                }
            }
            "numPr" => {
                if let Some(v) = parse_num_ref(c, numbering) {
                    p.numbering = Some(v);
                }
            }
            _ => {}
        }
    }
    p
}

fn parse_style(node: Node<'_, '_>, theme: &ThemeFonts, numbering: &Numbering) -> Option<StyleDef> {
    let id = attr_local(node, "styleId")?.to_string();
    let kind = StyleKind::parse(attr_local(node, "type").unwrap_or("paragraph"))?;
    let default = matches!(attr_local(node, "default"), Some("1") | Some("true"));
    let name = child(node, "name").and_then(|c| attr_local(c, "val")).unwrap_or(&id).to_string();
    let based_on = child(node, "basedOn").and_then(|c| attr_local(c, "val")).map(str::to_string);
    let next_style = child(node, "next").and_then(|c| attr_local(c, "val")).map(str::to_string);
    let q_format = child(node, "qFormat").is_some();
    let run = child(node, "rPr").map(|n| parse_run_props(n, theme)).unwrap_or_default();
    let para = child(node, "pPr").map(|n| parse_para_props(n, numbering)).unwrap_or_default();
    Some(StyleDef { id, name, kind, based_on, next_style, q_format, default, run, para })
}

fn parse_styles(data: Option<&[u8]>, theme: &ThemeFonts, numbering: &Numbering) -> Result<StyleSheet> {
    let mut sheet = StyleSheet::default();
    let Some(data) = data else { return Ok(sheet) };
    let text = decode_xml_bytes(data)?;
    let doc = XmlDoc::parse(&text)?;
    let root = doc.root_element();
    for c in root.children().filter(|c| c.is_element()) {
        match local(c) {
            "docDefaults" => {
                for d in c.children().filter(|d| d.is_element()) {
                    match local(d) {
                        "rPrDefault" => {
                            if let Some(rpr) = child(d, "rPr") {
                                sheet.doc_default_run = parse_run_props(rpr, theme);
                            }
                        }
                        "pPrDefault" => {
                            if let Some(ppr) = child(d, "pPr") {
                                sheet.doc_default_para = parse_para_props(ppr, numbering);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "style" => {
                if let Some(def) = parse_style(c, theme, numbering) {
                    if def.default && def.kind == StyleKind::Paragraph {
                        for s in sheet.styles.iter_mut() {
                            if s.kind == StyleKind::Paragraph {
                                s.default = false;
                            }
                        }
                    }
                    if let Some(pos) = sheet.styles.iter().position(|s| s.id == def.id) {
                        sheet.styles[pos] = def;
                    } else {
                        sheet.styles.push(def);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(sheet)
}

fn parse_rels(data: Option<&[u8]>) -> Rels {
    let mut rels = Rels::new();
    let Some(data) = data else { return rels };
    let Ok(text) = decode_xml_bytes(data) else { return rels };
    let Ok(doc) = XmlDoc::parse(&text) else { return rels };
    for n in doc.descendants().filter(|n| n.is_element() && local(*n) == "Relationship") {
        let Some(id) = attr_local(n, "Id") else { continue };
        let target = attr_local(n, "Target").unwrap_or("").to_string();
        let external = attr_local(n, "TargetMode") == Some("External");
        let rel_type = attr_local(n, "Type").unwrap_or("").to_string();
        rels.insert(id.to_string(), Rel { target, external, rel_type });
    }
    rels
}

fn normalize_zip_path(base_dir: &str, target: &str) -> String {
    let raw = if let Some(stripped) = target.strip_prefix('/') {
        stripped.to_string()
    } else {
        format!("{base_dir}/{target}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in raw.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

struct Ctx<'a> {
    styles: &'a StyleSheet,
    default_run: &'a RunFormat,
    default_para: &'a ParaFormat,
    rels: &'a Rels,
    theme: &'a ThemeFonts,
    numbering: &'a Numbering,
    zip: &'a ZipArchive,
    media: &'a RefCell<Vec<MediaAsset>>,
}

impl<'a> Ctx<'a> {
    fn rel_target(&self, id: &str) -> Option<String> {
        let rel = self.rels.get(id)?;
        if rel.external {
            return None;
        }
        Some(normalize_zip_path("word", &rel.target))
    }
    fn rel_part(&self, id: &str) -> Option<&'a [u8]> {
        let rel = self.rels.get(id)?;
        if rel.external {
            return None;
        }
        let path = normalize_zip_path("word", &rel.target);
        self.zip.get(&path)
    }
    /// Register a media part once and return its stable model id (normalized package path).
    fn ensure_media(&self, path: &str) -> Option<String> {
        if let Some(existing) = self.media.borrow().iter().find(|m| m.id == path) {
            return Some(existing.id.clone());
        }
        let data = self.zip.get(path)?;
        let filename = path.rsplit('/').next().unwrap_or("media.bin").to_string();
        let ext = filename.rsplit('.').next().unwrap_or("bin").to_ascii_lowercase();
        self.media.borrow_mut().push(MediaAsset {
            id: path.to_string(),
            filename,
            content_type: mime_for_ext(&ext).to_string(),
            data: data.to_vec(),
        });
        Some(path.to_string())
    }
    fn para_format(&self, style_id: Option<&str>, direct: &ParaProps) -> ParaFormat {
        let mut f = self.default_para.clone();
        if let Some(sid) = self.styles.effective_para_style(style_id) {
            self.styles.style_para_props(sid).apply_to(&mut f);
        }
        direct.apply_to(&mut f);
        f
    }
    fn run_format(&self, para_style: Option<&str>, run_style: Option<&str>, direct: &RunProps) -> RunFormat {
        let mut f = self.default_run.clone();
        if let Some(pid) = self.styles.effective_para_style(para_style) {
            self.styles.style_run_props(pid).apply_to(&mut f);
        }
        if let Some(rid) = run_style {
            if self.styles.get(rid).is_some() {
                self.styles.style_run_props(rid).apply_to(&mut f);
            }
        }
        direct.apply_to(&mut f);
        f
    }
}

fn parse_paragraph(node: Node<'_, '_>, ctx: &Ctx<'_>) -> Paragraph {
    let ppr = child(node, "pPr");
    let style_id = ppr
        .and_then(|p| child(p, "pStyle"))
        .and_then(|s| attr_local(s, "val"))
        .map(str::to_string);
    let direct = ppr.map(|p| parse_para_props(p, ctx.numbering)).unwrap_or_default();
    let format = ctx.para_format(style_id.as_deref(), &direct);
    let eff_style = ctx.styles.effective_para_style(style_id.as_deref()).map(str::to_string);
    let mut inlines = Vec::new();
    parse_inline_container(node, ctx, eff_style.as_deref(), &mut inlines);
    Paragraph { style_id, format, inlines }
}

fn parse_inline_container(
    node: Node<'_, '_>,
    ctx: &Ctx<'_>,
    para_style: Option<&str>,
    out: &mut Vec<Inline>,
) {
    for c in node.children().filter(|c| c.is_element()) {
        match local(c) {
            "r" => parse_run_inlines(c, ctx, para_style, out),
            "hyperlink" => {
                if let Some(h) = parse_hyperlink(c, ctx, para_style) {
                    out.push(Inline::Hyperlink(h));
                }
            }
            "ins" | "moveTo" => parse_revision(c, ctx, para_style, ChangeKind::Insertion, out),
            "del" | "moveFrom" => parse_revision(c, ctx, para_style, ChangeKind::Deletion, out),
            "smartTag" | "customXml" | "fldSimple" | "dir" | "bdo" => {
                parse_inline_container(c, ctx, para_style, out);
            }
            "AlternateContent" => parse_alternate_content(c, ctx, para_style, out),
            "sdt" => {
                if let Some(content) = child(c, "sdtContent") {
                    parse_inline_container(content, ctx, para_style, out);
                }
            }
            "oMath" | "oMathPara" => {
                let mut text = String::new();
                for d in c.descendants().filter(|d| d.is_element() && local(*d) == "t") {
                    for t in d.children().filter_map(|t| t.text()) {
                        text.push_str(t);
                    }
                }
                if !text.is_empty() {
                    let format = ctx.run_format(para_style, None, &RunProps::default());
                    out.push(Inline::Run(Run::new(text, format)));
                }
            }
            // pPr, bookmarks, commentRange markers, proofing marks carry no visible glyph.
            _ => {}
        }
    }
}

fn parse_alternate_content(node: Node<'_, '_>, ctx: &Ctx<'_>, para_style: Option<&str>, out: &mut Vec<Inline>) {
    // Prefer the modern Choice branch; fall back to VML only when no drawing/chart is present.
    let choice = node.children().find(|c| c.is_element() && local(*c) == "Choice");
    let fallback = node.children().find(|c| c.is_element() && local(*c) == "Fallback");
    let before = out.len();
    if let Some(ch) = choice {
        parse_inline_container(ch, ctx, para_style, out);
        if out.len() > before || ch.descendants().any(|d| d.is_element() && matches!(local(d), "drawing" | "object" | "pict")) {
            return;
        }
    }
    if let Some(fb) = fallback {
        parse_inline_container(fb, ctx, para_style, out);
    }
}

fn parse_revision(node: Node<'_, '_>, ctx: &Ctx<'_>, para_style: Option<&str>, kind: ChangeKind, out: &mut Vec<Inline>) {
    let info = RevisionInfo {
        id: attr_local(node, "id").unwrap_or("").to_string(),
        author: attr_local(node, "author").unwrap_or("").to_string(),
        date: attr_local(node, "date").unwrap_or("").to_string(),
    };
    let mut tmp = Vec::new();
    parse_inline_container(node, ctx, para_style, &mut tmp);
    let mut runs = Vec::new();
    let mut rest = Vec::new();
    for i in tmp {
        match i {
            Inline::Run(r) => runs.push(r),
            Inline::Hyperlink(h) => {
                runs.push(Run::new(h.text(), ctx.default_run.clone()));
            }
            Inline::Change(c) => runs.extend(c.runs),
            Inline::CommentReference { .. } => {}
            other => rest.push(other),
        }
    }
    if !runs.is_empty() {
        out.push(Inline::Change(TrackedChange { info, kind, runs }));
    }
    out.extend(rest);
}

fn flush_run_text(text: &mut String, format: &RunFormat, run_style: &Option<String>, out: &mut Vec<Inline>) {
    if !text.is_empty() {
        out.push(Inline::Run(Run { text: std::mem::take(text), format: format.clone(), style_id: run_style.clone() }));
    }
}

fn parse_run_inlines(node: Node<'_, '_>, ctx: &Ctx<'_>, para_style: Option<&str>, out: &mut Vec<Inline>) {
    let rpr = child(node, "rPr");
    let run_style = rpr
        .and_then(|p| child(p, "rStyle"))
        .and_then(|s| attr_local(s, "val"))
        .map(str::to_string);
    let direct = rpr.map(|p| parse_run_props(p, ctx.theme)).unwrap_or_default();
    let format = ctx.run_format(para_style, run_style.as_deref(), &direct);
    let mut text = String::new();
    for c in node.children().filter(|c| c.is_element()) {
        match local(c) {
            "t" | "delText" => {
                if let Some(t) = c.text() {
                    text.push_str(t);
                }
            }
            "tab" => text.push('\t'),
            "br" | "cr" => text.push('\n'),
            "noBreakHyphen" => text.push('\u{2011}'),
            "softHyphen" => text.push('\u{00AD}'),
            "sym" => {
                if let Some(ch) = attr_local(c, "char").and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
                    text.push(ch);
                }
            }
            "footnoteReference" => {
                flush_run_text(&mut text, &format, &run_style, out);
                if let Some(id) = attr_local(c, "id").and_then(|s| s.parse::<i32>().ok()) {
                    out.push(Inline::FootnoteReference { id });
                }
            }
            "endnoteReference" => {
                flush_run_text(&mut text, &format, &run_style, out);
                if let Some(id) = attr_local(c, "id").and_then(|s| s.parse::<i32>().ok()) {
                    out.push(Inline::EndnoteReference { id });
                }
            }
            "commentReference" => {
                flush_run_text(&mut text, &format, &run_style, out);
                let id = attr_local(c, "id").and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                out.push(Inline::CommentReference { id });
            }
            "drawing" => {
                flush_run_text(&mut text, &format, &run_style, out);
                if let Some(inl) = parse_drawing(c, ctx) {
                    out.push(inl);
                }
            }
            "pict" => {
                flush_run_text(&mut text, &format, &run_style, out);
                if let Some(inl) = parse_vml_pict(c, ctx) {
                    out.push(inl);
                }
            }
            "object" => {
                flush_run_text(&mut text, &format, &run_style, out);
                if let Some(ole) = parse_ole_object(c, ctx) {
                    out.push(Inline::Ole(ole));
                }
            }
            "AlternateContent" => {
                flush_run_text(&mut text, &format, &run_style, out);
                parse_alternate_content(c, ctx, para_style, out);
            }
            _ => {}
        }
    }
    flush_run_text(&mut text, &format, &run_style, out);
}

fn parse_drawing(node: Node<'_, '_>, ctx: &Ctx<'_>) -> Option<Inline> {
    // DrawingML chart reference.
    if let Some(cn) = node.descendants().find(|d| d.is_element() && local(*d) == "chart" && attr_local(*d, "id").is_some()) {
        if let Some(rid) = attr_local(cn, "id") {
            if let Some(path) = ctx.rel_target(rid) {
                if let Some(data) = ctx.zip.get(&path) {
                    if let Some(chart) = parse_chart_part(data, &path) {
                        return Some(Inline::Chart(chart));
                    }
                }
            }
        }
    }
    // DrawingML picture.
    let blip = node.descendants().find(|d| d.is_element() && local(*d) == "blip" && (attr_local(*d, "embed").is_some() || attr_local(*d, "link").is_some()))?;
    let rid = attr_local(blip, "embed").or_else(|| attr_local(blip, "link"))?;
    let path = ctx.rel_target(rid)?;
    let media_id = ctx.ensure_media(&path)?;
    let extent = node.descendants().find(|d| d.is_element() && local(*d) == "extent" && attr_local(*d, "cx").is_some());
    let width_emu = extent.and_then(|e| attr_local(e, "cx")).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let height_emu = extent.and_then(|e| attr_local(e, "cy")).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let docpr = node.descendants().find(|d| d.is_element() && (local(*d) == "docPr" || local(*d) == "cNvPr"));
    let name = docpr.and_then(|d| attr_local(d, "name").or_else(|| attr_local(d, "title"))).unwrap_or("Picture").to_string();
    let alt = docpr.and_then(|d| attr_local(d, "descr").or_else(|| attr_local(d, "title"))).unwrap_or("").to_string();
    Some(Inline::Image(Image { media_id, name, alt, width_emu, height_emu }))
}

fn parse_vml_len(v: &str) -> u64 {
    let s = v.trim();
    if let Some(n) = s.strip_suffix("pt") { n.parse::<f64>().ok().map(|x| (x * 12700.0) as u64).unwrap_or(0) }
    else if let Some(n) = s.strip_suffix("in") { n.parse::<f64>().ok().map(|x| (x * 914400.0) as u64).unwrap_or(0) }
    else if let Some(n) = s.strip_suffix("px") { n.parse::<f64>().ok().map(|x| (x * 9525.0) as u64).unwrap_or(0) }
    else if let Some(n) = s.strip_suffix("cm") { n.parse::<f64>().ok().map(|x| (x * 360000.0) as u64).unwrap_or(0) }
    else { s.parse::<f64>().ok().map(|x| (x * 12700.0) as u64).unwrap_or(0) }
}

fn parse_style_attr(style: &str, key: &str) -> Option<String> {
    for part in style.split(';') {
        if let Some((k, v)) = part.split_once(':') {
            if k.trim().eq_ignore_ascii_case(key) {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn parse_vml_pict(node: Node<'_, '_>, ctx: &Ctx<'_>) -> Option<Inline> {
    // Watermark VML (v:textpath) is consumed separately by the header parser.
    if node.descendants().any(|d| d.is_element() && local(d) == "textpath") {
        return None;
    }
    let img = node.descendants().find(|d| d.is_element() && local(*d) == "imagedata")?;
    let rid = attr_local(img, "id").or_else(|| attr_local(img, "embed"))?;
    let path = ctx.rel_target(rid)?;
    let media_id = ctx.ensure_media(&path)?;
    let shape = node.descendants().find(|d| d.is_element() && local(*d) == "shape");
    let style = shape.and_then(|s| attr_local(s, "style")).unwrap_or("");
    let width_emu = parse_style_attr(style, "width").map(|v| parse_vml_len(&v)).unwrap_or(0);
    let height_emu = parse_style_attr(style, "height").map(|v| parse_vml_len(&v)).unwrap_or(0);
    let name = shape.and_then(|s| attr_local(s, "id")).unwrap_or("Picture").to_string();
    let alt = attr_local(img, "title").or_else(|| attr_local(img, "alt")).unwrap_or("").to_string();
    Some(Inline::Image(Image { media_id, name, alt, width_emu, height_emu }))
}

fn cache_points(node: Option<Node<'_, '_>>) -> Vec<String> {
    let Some(node) = node else { return Vec::new() };
    let Some(cache) = node.descendants().find(|d| d.is_element() && matches!(local(*d), "strCache" | "numCache" | "strLit" | "numLit")) else {
        return Vec::new();
    };
    cache
        .descendants()
        .filter(|d| d.is_element() && local(*d) == "pt")
        .filter_map(|pt| pt.children().find(|v| v.is_element() && local(*v) == "v").and_then(|v| v.text()).map(str::to_string))
        .collect()
}

fn parse_chart_part(data: &[u8], id: &str) -> Option<Chart> {
    let text = decode_xml_bytes(data).ok()?;
    let doc = XmlDoc::parse(&text).ok()?;
    let root = doc.root_element();
    let chart_node = root.descendants().find(|d| d.is_element() && local(*d) == "chart")?;
    let title = child(chart_node, "title")
        .map(|t| t.descendants().filter(|d| d.is_element() && local(*d) == "t").filter_map(|d| d.text()).collect::<String>())
        .unwrap_or_default();
    let plot = child(chart_node, "plotArea")?;
    let kind_node = plot.children().find(|c| {
        c.is_element()
            && matches!(
                local(*c),
                "barChart" | "bar3DChart" | "lineChart" | "line3DChart" | "pieChart" | "pie3DChart" | "doughnutChart" | "scatterChart" | "areaChart" | "area3DChart"
            )
    })?;
    let kind = match local(kind_node) {
        "barChart" | "bar3DChart" => {
            if child(kind_node, "barDir").and_then(|c| attr_local(c, "val")) == Some("bar") { ChartKind::Bar } else { ChartKind::Column }
        }
        "lineChart" | "line3DChart" => ChartKind::Line,
        "pieChart" | "pie3DChart" | "doughnutChart" => ChartKind::Pie,
        "scatterChart" => ChartKind::Scatter,
        "areaChart" | "area3DChart" => ChartKind::Area,
        _ => ChartKind::Column,
    };
    let mut categories = Vec::new();
    let mut series = Vec::new();
    for ser in kind_node.children().filter(|c| c.is_element() && local(*c) == "ser") {
        let name = child(ser, "tx")
            .and_then(|tx| tx.descendants().find(|d| d.is_element() && local(*d) == "v"))
            .and_then(|v| v.text())
            .unwrap_or("")
            .to_string();
        if categories.is_empty() {
            let cat = if kind == ChartKind::Scatter { child(ser, "xVal") } else { child(ser, "cat") };
            categories = cache_points(cat);
        }
        let vals_node = child(ser, "val").or_else(|| child(ser, "yVal"));
        let values = cache_points(vals_node).into_iter().filter_map(|v| v.trim().parse::<f64>().ok()).collect();
        series.push(ChartSeries { name, values });
    }
    Some(Chart {
        id: id.to_string(),
        title,
        kind,
        categories,
        series,
        width_emu: 5_029_200,
        height_emu: 3_048_000,
    })
}

fn parse_ole_object(node: Node<'_, '_>, ctx: &Ctx<'_>) -> Option<OleObject> {
    let ole = node.descendants().find(|d| d.is_element() && (local(*d) == "OLEObject" || local(*d) == "OLEObjectEx"))?;
    let rid = attr_local(ole, "id")?;
    let data = ctx.rel_part(rid)?.to_vec();
    let prog_id = attr_local(ole, "ProgID").unwrap_or("").to_string();
    let shape_id = attr_local(ole, "ShapeID").unwrap_or("").to_string();
    let object_id = attr_local(ole, "ObjectID").or_else(|| attr_local(ole, "ShapeID")).unwrap_or("ole").to_string();
    let name = attr_local(ole, "name").or_else(|| attr_local(ole, "ProgID")).unwrap_or("OLE Object").to_string();
    let preview_media_id = node
        .descendants()
        .find(|d| d.is_element() && local(*d) == "imagedata")
        .and_then(|img| attr_local(img, "id"))
        .and_then(|rid| ctx.rel_target(rid))
        .and_then(|path| ctx.ensure_media(&path));
    Some(OleObject { id: object_id, name, prog_id, shape_id, data, preview_media_id })
}

fn parse_hyperlink(node: Node<'_, '_>, ctx: &Ctx<'_>, para_style: Option<&str>) -> Option<Hyperlink> {
    let rid = attr_local(node, "id");
    let mut url = None;
    let mut anchor = attr_local(node, "anchor").map(str::to_string);
    if let Some(rel) = rid.and_then(|id| ctx.rels.get(id)) {
        if rel.external {
            url = Some(rel.target.clone());
        } else if let Some(a) = rel.target.strip_prefix('#') {
            anchor = Some(a.to_string());
        }
    }
    let tooltip = attr_local(node, "tooltip").map(str::to_string);
    let mut runs = Vec::new();
    for c in node.children().filter(|c| c.is_element()) {
        match local(c) {
            "r" => {
                let mut tmp = Vec::new();
                parse_run_inlines(c, ctx, para_style, &mut tmp);
                for i in tmp {
                    if let Inline::Run(r) = i { runs.push(r); }
                }
            }
            "ins" | "smartTag" => {
                let mut tmp = Vec::new();
                parse_inline_container(c, ctx, para_style, &mut tmp);
                for i in tmp {
                    match i {
                        Inline::Run(r) => runs.push(r),
                        Inline::Hyperlink(h) => runs.extend(h.runs),
                        Inline::Change(ch) => runs.extend(ch.runs),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    if runs.is_empty() {
        None
    } else {
        Some(Hyperlink { runs, url, anchor, tooltip })
    }
}

fn parse_table(node: Node<'_, '_>, ctx: &Ctx<'_>) -> Result<Table> {
    let tblpr = child(node, "tblPr");
    let style_id = tblpr
        .and_then(|p| child(p, "tblStyle"))
        .and_then(|s| attr_local(s, "val"))
        .map(str::to_string);
    let mut table = Table {
        style_id: style_id.clone(),
        borders: style_id.as_deref().map(|s| s.to_ascii_lowercase().contains("grid")).unwrap_or(false),
        alignment: Alignment::Left,
        width_twips: None,
        rows: Vec::new(),
    };
    if let Some(pr) = tblpr {
        if let Some(jc) = child(pr, "jc").and_then(|c| attr_local(c, "val")) {
            table.alignment = match jc {
                "center" => Alignment::Center,
                "right" | "end" => Alignment::Right,
                _ => Alignment::Left,
            };
        }
        if let Some(w) = child(pr, "tblW").and_then(|c| parse_u32(attr_local(c, "w"))) {
            if w > 0 {
                table.width_twips = Some(w);
            }
        }
        if let Some(b) = child(pr, "tblBorders") {
            let mut any = false;
            for side in ["top", "left", "bottom", "right", "insideH", "insideV", "start", "end"] {
                if let Some(s) = child(b, side) {
                    let val = attr_local(s, "val").unwrap_or("none");
                    if !matches!(val, "none" | "nil") {
                        any = true;
                    }
                }
            }
            if any {
                table.borders = true;
            }
        }
    }
    for tr in node.children().filter(|c| c.is_element() && local(*c) == "tr") {
        let mut row = Row::default();
        for tc in tr.children().filter(|c| c.is_element() && local(*c) == "tc") {
            let mut cell = Cell {
                blocks: Vec::new(),
                grid_span: 1,
                v_merge: VMerge::None,
                width_twips: None,
                shading: None,
                vertical_align: CellVAlign::Top,
            };
            if let Some(pr) = child(tc, "tcPr") {
                if let Some(v) = child(pr, "gridSpan").and_then(|c| parse_u32(attr_local(c, "val"))) {
                    cell.grid_span = v.max(1);
                }
                if let Some(vm) = child(pr, "vMerge") {
                    cell.v_merge = match attr_local(vm, "val") {
                        Some("restart") => VMerge::Restart,
                        _ => VMerge::Continue,
                    };
                }
                if let Some(v) = child(pr, "tcW").and_then(|c| parse_u32(attr_local(c, "w"))) {
                    if v > 0 {
                        cell.width_twips = Some(v);
                    }
                }
                if let Some(fill) = child(pr, "shd").and_then(|c| attr_local(c, "fill")).and_then(clean_color) {
                    cell.shading = Some(fill);
                }
                if let Some(va) = child(pr, "vAlign").and_then(|c| attr_local(c, "val")) {
                    cell.vertical_align = match va {
                        "center" => CellVAlign::Center,
                        "bottom" => CellVAlign::Bottom,
                        _ => CellVAlign::Top,
                    };
                }
            }
            parse_block_container(tc, ctx, &mut cell.blocks)?;
            if cell.blocks.is_empty() {
                cell.blocks.push(Block::Paragraph(Paragraph {
                    style_id: None,
                    format: ctx.default_para.clone(),
                    inlines: vec![Inline::Run(Run::new("", ctx.default_run.clone()))],
                }));
            }
            row.cells.push(cell);
        }
        table.rows.push(row);
    }
    Ok(table)
}

fn parse_block_container(node: Node<'_, '_>, ctx: &Ctx<'_>, out: &mut Vec<Block>) -> Result<()> {
    for c in node.children().filter(|c| c.is_element()) {
        match local(c) {
            "p" => out.push(Block::Paragraph(parse_paragraph(c, ctx))),
            "tbl" => out.push(Block::Table(parse_table(c, ctx)?)),
            "sdt" => {
                if let Some(content) = child(c, "sdtContent") {
                    parse_block_container(content, ctx, out)?;
                }
            }
            "customXml" => parse_block_container(c, ctx, out)?,
            _ => {}
        }
    }
    Ok(())
}

fn parse_page_setup(sect: Option<Node<'_, '_>>) -> PageSetup {
    let mut page = PageSetup::default();
    let Some(sect) = sect else { return page };
    if let Some(sz) = child(sect, "pgSz") {
        if let Some(w) = parse_u32(attr_local(sz, "w")) {
            if w > 0 {
                page.width_twips = w;
            }
        }
        if let Some(h) = parse_u32(attr_local(sz, "h")) {
            if h > 0 {
                page.height_twips = h;
            }
        }
        page.landscape = matches!(attr_local(sz, "orient"), Some("landscape"));
    }
    if let Some(m) = child(sect, "pgMar") {
        let set = |v: Option<&str>, dst: &mut u32| {
            if let Some(x) = parse_u32(v) {
                *dst = x;
            }
        };
        set(attr_local(m, "top"), &mut page.margin_top);
        set(attr_local(m, "right"), &mut page.margin_right);
        set(attr_local(m, "bottom"), &mut page.margin_bottom);
        set(attr_local(m, "left"), &mut page.margin_left);
        set(attr_local(m, "header"), &mut page.header_distance);
        set(attr_local(m, "footer"), &mut page.footer_distance);
        set(attr_local(m, "gutter"), &mut page.gutter);
    }
    if let Some(cols) = child(sect, "cols") {
        if let Some(n) = parse_u32(attr_local(cols, "num")) {
            page.columns = n.clamp(1, 16) as u16;
        }
        if let Some(space) = parse_u32(attr_local(cols, "space")) {
            page.column_space_twips = space;
        }
        page.column_separator = parse_bool_attr(attr_local(cols, "sep"));
    }
    page
}

fn parse_watermark_doc(doc: &XmlDoc<'_>) -> Option<Watermark> {
    let textpath = doc.descendants().find(|d| d.is_element() && local(*d) == "textpath")?;
    let text = attr_local(textpath, "string").or_else(|| textpath.text()).unwrap_or("").trim().to_string();
    if text.is_empty() {
        return None;
    }
    let shape = textpath.ancestors().find(|a| a.is_element() && local(*a) == "shape");
    let shape_style = shape.and_then(|s| attr_local(s, "style")).unwrap_or("");
    let tp_style = attr_local(textpath, "style").unwrap_or("");
    let fill = shape.and_then(|s| attr_local(s, "fillcolor")).map(str::to_string).or_else(|| parse_style_attr(shape_style, "fillcolor"));
    let color = fill.unwrap_or_else(|| "BFBFBF".into()).trim_start_matches('#').to_ascii_uppercase();
    let color = if color.len() == 6 && color.chars().all(|c| c.is_ascii_hexdigit()) { color } else { "BFBFBF".into() };
    let opacity_raw = shape.and_then(|s| {
        if let Some(v) = attr_local(s, "opacity") { Some(v.to_string()) } else { parse_style_attr(shape_style, "opacity") }
    });
    let opacity = opacity_raw
        .and_then(|v| {
            let v = v.trim();
            if let Some(p) = v.strip_suffix('%') { p.parse::<f32>().ok().map(|x| x / 100.0) }
            else { v.parse::<f32>().ok().map(|x| if x > 1.0 { x / 100.0 } else { x }) }
        })
        .unwrap_or(0.45)
        .clamp(0.02, 1.0);
    let font_size_pt = parse_style_attr(tp_style, "font-size")
        .or_else(|| parse_style_attr(shape_style, "font-size"))
        .map(|v| v.trim_end_matches("pt").parse::<f32>().unwrap_or(54.0))
        .map(|v| if v < 4.0 { 54 } else { v.round() as u32 })
        .unwrap_or(54);
    let rotation = parse_style_attr(shape_style, "rotation").unwrap_or_default();
    let diagonal = !(rotation.is_empty() || rotation == "0");
    Some(Watermark { text, color, opacity, font_size_pt, diagonal })
}

fn part_by_rel<'a>(zip: &'a ZipArchive, rels: &Rels, id: Option<&str>) -> Option<&'a [u8]> {
    let rel = rels.get(id?)?;
    if rel.external {
        return None;
    }
    let path = normalize_zip_path("word", &rel.target);
    zip.get(&path)
}

fn parse_hdrftr(data: &[u8], ctx: &Ctx<'_>) -> Result<(Vec<Block>, Option<Watermark>)> {
    let text = decode_xml_bytes(data)?;
    let doc = XmlDoc::parse(&text)?;
    let watermark = parse_watermark_doc(&doc);
    let mut blocks = Vec::new();
    let root = doc.root_element();
    for c in root.children().filter(|c| c.is_element()) {
        match local(c) {
            "p" => {
                let is_wm_only = c.descendants().any(|d| d.is_element() && local(d) == "textpath") && text_content(c).trim().is_empty();
                if !is_wm_only {
                    blocks.push(Block::Paragraph(parse_paragraph(c, ctx)));
                }
            }
            "tbl" => blocks.push(Block::Table(parse_table(c, ctx)?)),
            "sdt" => {
                if let Some(content) = child(c, "sdtContent") {
                    parse_block_container(content, ctx, &mut blocks)?;
                }
            }
            _ => {}
        }
    }
    Ok((blocks, watermark))
}

fn part_for_rel_type<'a>(zip: &'a ZipArchive, rels: &Rels, type_suffix: &str) -> Option<&'a [u8]> {
    for rel in rels.values() {
        if !rel.external && rel.rel_type.ends_with(type_suffix) {
            let path = normalize_zip_path("word", &rel.target);
            if let Some(data) = zip.get(&path) {
                return Some(data);
            }
        }
    }
    None
}

fn parse_notes_part(data: &[u8], ctx: &Ctx<'_>, tag: &str) -> Result<Vec<Note>> {
    let text = decode_xml_bytes(data)?;
    let doc = XmlDoc::parse(&text)?;
    let mut notes = Vec::new();
    for n in doc.root_element().children().filter(|n| n.is_element() && local(*n) == tag) {
        if let Some(ty) = attr_local(n, "type") {
            if matches!(ty, "separator" | "continuationSeparator" | "continuationNotice") {
                continue;
            }
        }
        let Some(id) = attr_local(n, "id").and_then(|s| s.parse::<i32>().ok()) else { continue };
        let mut blocks = Vec::new();
        parse_block_container(n, ctx, &mut blocks)?;
        notes.push(Note { id, blocks });
    }
    Ok(notes)
}

fn parse_comments_part(data: &[u8], ctx: &Ctx<'_>) -> Result<Vec<Comment>> {
    let text = decode_xml_bytes(data)?;
    let doc = XmlDoc::parse(&text)?;
    let mut comments = Vec::new();
    for n in doc.root_element().children().filter(|n| n.is_element() && local(*n) == "comment") {
        let Some(id) = attr_local(n, "id").and_then(|s| s.parse::<i32>().ok()) else { continue };
        let author = attr_local(n, "author").unwrap_or("").to_string();
        let initials = attr_local(n, "initials").unwrap_or("").to_string();
        let date = attr_local(n, "date").unwrap_or("").to_string();
        let mut blocks = Vec::new();
        parse_block_container(n, ctx, &mut blocks)?;
        comments.push(Comment { id, author, initials, date, blocks });
    }
    Ok(comments)
}

fn parse_track_changes_flag(data: Option<&[u8]>) -> bool {
    let Some(data) = data else { return false };
    let Ok(text) = decode_xml_bytes(data) else { return false };
    let Ok(doc) = XmlDoc::parse(&text) else { return false };
    doc.descendants().any(|n| n.is_element() && local(n) == "trackChanges" && parse_bool_attr(attr_local(n, "val")))
}

fn parse_core_props(data: Option<&[u8]>) -> Metadata {
    let mut m = Metadata::default();
    let Some(data) = data else { return m };
    let Ok(text) = decode_xml_bytes(data) else { return m };
    let Ok(doc) = XmlDoc::parse(&text) else { return m };
    for n in doc.root_element().children().filter(|n| n.is_element()) {
        let val = text_content(n).trim().to_string();
        match local(n) {
            "title" => m.title = val,
            "subject" => m.subject = val,
            "creator" => m.creator = val,
            "keywords" => m.keywords = val,
            "description" => m.description = val,
            "lastModifiedBy" => m.last_modified_by = val,
            "revision" => m.revision = val,
            "created" => m.created = val,
            "modified" => m.modified = val,
            _ => {}
        }
    }
    m
}

pub fn read_docx(bytes: &[u8]) -> Result<Document> {
    let zip = ZipArchive::read(bytes)?;
    let doc_bytes = zip
        .get("word/document.xml")
        .ok_or_else(|| Error::Docx("missing word/document.xml".into()))?;
    let theme = parse_theme(zip.get("word/theme/theme1.xml"));
    let numbering = parse_numbering(zip.get("word/numbering.xml"));
    let styles = parse_styles(zip.get("word/styles.xml"), &theme, &numbering)?;
    let rels = parse_rels(zip.get("word/_rels/document.xml.rels"));

    let mut default_run = RunFormat::default();
    styles.doc_default_run.apply_to(&mut default_run);
    if let Some(sid) = styles.default_para_style() {
        styles.style_run_props(&sid.id).apply_to(&mut default_run);
    }
    let mut default_para = ParaFormat::default();
    styles.doc_default_para.apply_to(&mut default_para);
    if let Some(sid) = styles.default_para_style() {
        styles.style_para_props(&sid.id).apply_to(&mut default_para);
    }

    let media_cell = RefCell::new(Vec::<MediaAsset>::new());
    let ctx = Ctx {
        styles: &styles,
        default_run: &default_run,
        default_para: &default_para,
        rels: &rels,
        theme: &theme,
        numbering: &numbering,
        zip: &zip,
        media: &media_cell,
    };

    let text = decode_xml_bytes(doc_bytes)?;
    let xml = XmlDoc::parse(&text)?;
    let body = xml
        .descendants()
        .find(|n| n.is_element() && local(*n) == "body")
        .ok_or_else(|| Error::Docx("missing w:body".into()))?;
    let mut blocks = Vec::new();
    let mut sect = None;
    for c in body.children().filter(|c| c.is_element()) {
        match local(c) {
            "p" => blocks.push(Block::Paragraph(parse_paragraph(c, &ctx))),
            "tbl" => blocks.push(Block::Table(parse_table(c, &ctx)?)),
            "sdt" => {
                if let Some(content) = child(c, "sdtContent") {
                    parse_block_container(content, &ctx, &mut blocks)?;
                }
            }
            "sectPr" => sect = Some(c),
            _ => {}
        }
    }
    let mut page = parse_page_setup(sect);
    let mut header = Vec::new();
    let mut footer = Vec::new();
    if let Some(s) = sect {
        let hdr_id = s
            .children()
            .find(|c| c.is_element() && local(*c) == "headerReference" && attr_local(*c, "type") == Some("default"))
            .or_else(|| s.children().find(|c| c.is_element() && local(*c) == "headerReference"))
            .and_then(|c| attr_local(c, "id"));
        if let Some(data) = part_by_rel(&zip, &rels, hdr_id) {
            let (blocks, wm) = parse_hdrftr(data, &ctx)?;
            header = blocks;
            if wm.is_some() {
                page.watermark = wm;
            }
        }
        // Some producers put the watermark in a non-default header part; scan all header parts.
        if page.watermark.is_none() {
            for rel in rels.values() {
                if !rel.external && rel.rel_type.ends_with("/header") {
                    let path = normalize_zip_path("word", &rel.target);
                    if let Some(data) = zip.get(&path) {
                        if let Ok(text) = decode_xml_bytes(data) {
                            if let Ok(doc) = XmlDoc::parse(&text) {
                                if let Some(wm) = parse_watermark_doc(&doc) {
                                    page.watermark = Some(wm);
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        let ftr_id = s
            .children()
            .find(|c| c.is_element() && local(*c) == "footerReference" && attr_local(*c, "type") == Some("default"))
            .or_else(|| s.children().find(|c| c.is_element() && local(*c) == "footerReference"))
            .and_then(|c| attr_local(c, "id"));
        if let Some(data) = part_by_rel(&zip, &rels, ftr_id) {
            let (blocks, _) = parse_hdrftr(data, &ctx)?;
            footer = blocks;
        }
    }
    if blocks.is_empty() {
        blocks.push(Block::Paragraph(Paragraph {
            style_id: None,
            format: default_para.clone(),
            inlines: vec![Inline::Run(Run::new("", default_run.clone()))],
        }));
    }
    let footnotes = match part_for_rel_type(&zip, &rels, "/footnotes").or_else(|| zip.get("word/footnotes.xml")) {
        Some(data) => parse_notes_part(data, &ctx, "footnote").unwrap_or_default(),
        None => Vec::new(),
    };
    let endnotes = match part_for_rel_type(&zip, &rels, "/endnotes").or_else(|| zip.get("word/endnotes.xml")) {
        Some(data) => parse_notes_part(data, &ctx, "endnote").unwrap_or_default(),
        None => Vec::new(),
    };
    let comments = match part_for_rel_type(&zip, &rels, "/comments").or_else(|| zip.get("word/comments.xml")) {
        Some(data) => parse_comments_part(data, &ctx).unwrap_or_default(),
        None => Vec::new(),
    };
    let track_changes = parse_track_changes_flag(zip.get("word/settings.xml"));
    let metadata = parse_core_props(zip.get("docProps/core.xml"));
    let media = media_cell.borrow().clone();
    Ok(Document {
        metadata,
        page,
        header,
        footer,
        blocks,
        default_run,
        default_para,
        styles,
        footnotes,
        endnotes,
        comments,
        media,
        track_changes,
    })
}
