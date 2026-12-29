//! Document object model for the Rust Writer engine.
//!
//! The shape deliberately mirrors the event vocabulary recovered from
//! `wpsio.dll` (`KTxDocumentImporter::EnterTable/EnterRow/EnterCell`,
//! `KTxParagraph::AddRun`, `KTxRun::AddCommonText/AddTab/AddCr/...`,
//! `KTxStyles::AddParaStyle/AddRunStyle/AddTableStyle`, `KTxNumbering::AddLevel`)
//! while using idiomatic Rust types.

use serde::{Deserialize, Serialize};

pub const TWIPS_PER_PT: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VertAlign {
    #[default]
    Baseline,
    Superscript,
    Subscript,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum LineRule {
    #[default]
    Auto,
    Exact,
    AtLeast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ListKind {
    #[default]
    Bullet,
    Decimal,
    LowerLetter,
    UpperLetter,
    LowerRoman,
    UpperRoman,
    /// WPS/Word East Asian counting sequence (一、二、三……). WPS's
    /// `ListFormat.ApplyNumberDefault()` on a zh-CN install emits
    /// `w:numFmt w:val="chineseCounting"` with `w:lvlText w:val="%1、"`.
    ChineseCounting,
}

impl ListKind {
    pub fn from_ooxml(s: &str) -> Self {
        match s {
            "bullet" => ListKind::Bullet,
            "decimal" | "decimalZero" | "decimalHalfWidth" | "ordinal" | "cardinalText" | "ordinalText" => ListKind::Decimal,
            "lowerLetter" => ListKind::LowerLetter,
            "upperLetter" => ListKind::UpperLetter,
            "lowerRoman" => ListKind::LowerRoman,
            "upperRoman" => ListKind::UpperRoman,
            "chineseCounting" | "chineseCountingThousand" | "chineseLegalSimplified" | "ideographDigital" | "ideographTraditional" | "japaneseCounting" | "taiwaneseCounting" | "taiwaneseCountingThousand" => ListKind::ChineseCounting,
            _ => ListKind::Decimal,
        }
    }
    pub fn ooxml(&self) -> &'static str {
        match self {
            ListKind::Bullet => "bullet",
            ListKind::Decimal => "decimal",
            ListKind::LowerLetter => "lowerLetter",
            ListKind::UpperLetter => "upperLetter",
            ListKind::LowerRoman => "lowerRoman",
            ListKind::UpperRoman => "upperRoman",
            ListKind::ChineseCounting => "chineseCounting",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRef {
    pub level: u8,
    pub kind: ListKind,
}

/// Direct or inherited character properties (all fields optional).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RunProps {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub underline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub strike: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub font_ascii: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub font_hansi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub font_east_asia: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub size_half_points: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub highlight: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub vert_align: Option<VertAlign>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub all_caps: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub small_caps: Option<bool>,
}

impl RunProps {
    pub fn is_empty(&self) -> bool {
        *self == RunProps::default()
    }
    /// Apply every explicitly set property on top of `base`.
    pub fn apply_to(&self, base: &mut RunFormat) {
        if let Some(v) = self.bold {
            base.bold = v;
        }
        if let Some(v) = self.italic {
            base.italic = v;
        }
        if let Some(v) = self.underline {
            base.underline = v;
        }
        if let Some(v) = self.strike {
            base.strike = v;
        }
        if let Some(v) = &self.font_ascii {
            base.font_ascii = v.clone();
        }
        if let Some(v) = &self.font_hansi {
            base.font_hansi = v.clone();
        }
        if let Some(v) = &self.font_east_asia {
            base.font_east_asia = v.clone();
        }
        if let Some(v) = self.size_half_points {
            base.size_half_points = v;
        }
        if let Some(v) = &self.color {
            base.color = v.clone();
        }
        if let Some(v) = &self.highlight {
            base.highlight = if v == "none" || v.is_empty() { None } else { Some(v.clone()) };
        }
        if let Some(v) = self.vert_align {
            base.vert_align = v;
        }
        if let Some(v) = self.all_caps {
            base.all_caps = v;
        }
        if let Some(v) = self.small_caps {
            base.small_caps = v;
        }
    }
    /// Overlay explicitly set properties of `other` over `self`.
    pub fn merge_from(&mut self, other: &RunProps) {
        macro_rules! ov {
            ($($f:ident),*) => { $( if other.$f.is_some() { self.$f = other.$f.clone(); } )* };
        }
        ov!(
            bold,
            italic,
            underline,
            strike,
            font_ascii,
            font_hansi,
            font_east_asia,
            size_half_points,
            color,
            highlight,
            vert_align,
            all_caps,
            small_caps
        );
    }
}

/// Resolved character formatting stored on every run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunFormat {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub font_ascii: String,
    pub font_hansi: String,
    pub font_east_asia: String,
    pub size_half_points: u32,
    /// Six uppercase/lowercase hex digits without `#`.
    pub color: String,
    pub highlight: Option<String>,
    pub vert_align: VertAlign,
    pub all_caps: bool,
    pub small_caps: bool,
}

impl Default for RunFormat {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            font_ascii: "Calibri".into(),
            font_hansi: "Calibri".into(),
            font_east_asia: "宋体".into(),
            size_half_points: 21,
            color: "000000".into(),
            highlight: None,
            vert_align: VertAlign::Baseline,
            all_caps: false,
            small_caps: false,
        }
    }
}

impl RunFormat {
    pub fn with_font(mut self, name: &str) -> Self {
        self.font_ascii = name.into();
        self.font_hansi = name.into();
        self.font_east_asia = name.into();
        self
    }
    pub fn size_pt(&self) -> f32 {
        self.size_half_points as f32 / 2.0
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParaProps {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub alignment: Option<Alignment>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub indent_left: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub indent_right: Option<i32>,
    /// Positive = first line indent, negative = hanging indent (twips).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub first_line: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub spacing_before: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub spacing_after: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub line_rule: Option<LineRule>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub outline_level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub keep_next: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub page_break_before: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub widow_control: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub shading: Option<String>,
    /// Outer Option = is the numbering property specified; inner = None clears it.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub numbering: Option<Option<ListRef>>,
}

impl ParaProps {
    pub fn is_empty(&self) -> bool {
        *self == ParaProps::default()
    }
    pub fn apply_to(&self, base: &mut ParaFormat) {
        if let Some(v) = self.alignment {
            base.alignment = v;
        }
        if let Some(v) = self.indent_left {
            base.indent_left = v;
        }
        if let Some(v) = self.indent_right {
            base.indent_right = v;
        }
        if let Some(v) = self.first_line {
            base.first_line = v;
        }
        if let Some(v) = self.spacing_before {
            base.spacing_before = v;
        }
        if let Some(v) = self.spacing_after {
            base.spacing_after = v;
        }
        if let Some(v) = self.line {
            base.line = Some(v);
        }
        if let Some(v) = self.line_rule {
            base.line_rule = Some(v);
        }
        if let Some(v) = self.outline_level {
            base.outline_level = if v <= 8 { Some(v) } else { None };
        }
        if let Some(v) = self.keep_next {
            base.keep_next = v;
        }
        if let Some(v) = self.page_break_before {
            base.page_break_before = v;
        }
        if let Some(v) = self.widow_control {
            base.widow_control = v;
        }
        if let Some(v) = &self.shading {
            base.shading = if v == "auto" || v.is_empty() { None } else { Some(v.clone()) };
        }
        if let Some(v) = &self.numbering {
            base.numbering = v.clone();
        }
    }
    pub fn merge_from(&mut self, other: &ParaProps) {
        macro_rules! ov {
            ($($f:ident),*) => { $( if other.$f.is_some() { self.$f = other.$f.clone(); } )* };
        }
        ov!(
            alignment,
            indent_left,
            indent_right,
            first_line,
            spacing_before,
            spacing_after,
            line,
            line_rule,
            outline_level,
            keep_next,
            page_break_before,
            widow_control,
            shading,
            numbering
        );
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParaFormat {
    pub alignment: Alignment,
    pub indent_left: i32,
    pub indent_right: i32,
    pub first_line: i32,
    pub spacing_before: u32,
    pub spacing_after: u32,
    pub line: Option<u32>,
    pub line_rule: Option<LineRule>,
    pub outline_level: Option<u8>,
    pub keep_next: bool,
    pub page_break_before: bool,
    pub widow_control: bool,
    pub shading: Option<String>,
    pub numbering: Option<ListRef>,
}

impl Default for ParaFormat {
    fn default() -> Self {
        Self {
            alignment: Alignment::Left,
            indent_left: 0,
            indent_right: 0,
            first_line: 0,
            spacing_before: 0,
            spacing_after: 0,
            line: None,
            line_rule: None,
            outline_level: None,
            keep_next: false,
            page_break_before: false,
            widow_control: true,
            shading: None,
            numbering: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    pub format: RunFormat,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub style_id: Option<String>,
}

impl Run {
    pub fn new(text: impl Into<String>, format: RunFormat) -> Self {
        Self { text: text.into(), format, style_id: None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hyperlink {
    pub runs: Vec<Run>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub anchor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub tooltip: Option<String>,
}

impl Hyperlink {
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RevisionInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub date: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Insertion,
    Deletion,
}

/// A tracked revision (`w:ins` / `w:del`) with its original run formatting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackedChange {
    #[serde(default)]
    pub info: RevisionInfo,
    pub kind: ChangeKind,
    #[serde(default)]
    pub runs: Vec<Run>,
}

impl TrackedChange {
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

fn default_image_name() -> String {
    "Picture".into()
}
fn default_chart_w() -> u64 {
    5_029_200
}
fn default_chart_h() -> u64 {
    3_048_000
}

/// An inline DrawingML picture. Pixels live in `Document.media` under `media_id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Image {
    pub media_id: String,
    #[serde(default = "default_image_name")]
    pub name: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub width_emu: u64,
    #[serde(default)]
    pub height_emu: u64,
}

/// Binary media stored inside the package (today: raster/vector images referenced by pictures and OLE previews).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MediaAsset {
    pub id: String,
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    Bar,
    #[default]
    Column,
    Line,
    Pie,
    Scatter,
    Area,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChartSeries {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub values: Vec<f64>,
}

/// Structured DrawingML chart (written as `word/charts/chartN.xml`, rendered live by the GUI).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chart {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: ChartKind,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub series: Vec<ChartSeries>,
    #[serde(default = "default_chart_w")]
    pub width_emu: u64,
    #[serde(default = "default_chart_h")]
    pub height_emu: u64,
}

impl Default for Chart {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            kind: ChartKind::Column,
            categories: Vec::new(),
            series: Vec::new(),
            width_emu: default_chart_w(),
            height_emu: default_chart_h(),
        }
    }
}

/// Embedded OLE object (written as `word/embeddings/oleObjectN.bin` with a VML preview).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct OleObject {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub prog_id: String,
    #[serde(default)]
    pub shape_id: String,
    #[serde(default)]
    pub data: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_media_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Note {
    pub id: i32,
    #[serde(default)]
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Comment {
    pub id: i32,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub initials: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Inline {
    Run(Run),
    Hyperlink(Hyperlink),
    Image(Image),
    Chart(Chart),
    Ole(OleObject),
    FootnoteReference { id: i32 },
    EndnoteReference { id: i32 },
    CommentReference { id: i32 },
    Change(TrackedChange),
}

impl Inline {
    pub fn text(&self) -> String {
        match self {
            Inline::Run(r) => r.text.clone(),
            Inline::Hyperlink(h) => h.text(),
            Inline::Image(_) => String::new(),
            Inline::Chart(_) => String::new(),
            Inline::Ole(_) => String::new(),
            Inline::FootnoteReference { id } | Inline::EndnoteReference { id } => format!("[{id}]"),
            Inline::CommentReference { .. } => String::new(),
            Inline::Change(c) => c.text(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paragraph {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub style_id: Option<String>,
    pub format: ParaFormat,
    #[serde(default)]
    pub inlines: Vec<Inline>,
}

impl Paragraph {
    pub fn plain(text: impl Into<String>, format: RunFormat) -> Self {
        Self {
            style_id: None,
            format: ParaFormat::default(),
            inlines: vec![Inline::Run(Run::new(text, format))],
        }
    }
    pub fn text(&self) -> String {
        self.inlines.iter().map(Inline::text).collect()
    }
    pub fn is_empty(&self) -> bool {
        self.inlines.iter().all(|i| i.text().is_empty())
    }
    pub fn runs(&self) -> Vec<&Run> {
        let mut out = Vec::new();
        for i in &self.inlines {
            match i {
                Inline::Run(r) => out.push(r),
                Inline::Hyperlink(h) => out.extend(h.runs.iter()),
                Inline::Change(c) => out.extend(c.runs.iter()),
                _ => {}
            }
        }
        out
    }
    pub fn runs_mut(&mut self) -> Vec<&mut Run> {
        let mut out = Vec::new();
        for i in &mut self.inlines {
            match i {
                Inline::Run(r) => out.push(r),
                Inline::Hyperlink(h) => out.extend(h.runs.iter_mut()),
                Inline::Change(c) => out.extend(c.runs.iter_mut()),
                _ => {}
            }
        }
        out
    }
}

/// Default MIME type by filename extension for media parts.
pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "bin" => "application/vnd.openxmlformats-officedocument.oleObject",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => "application/octet-stream",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VMerge {
    #[default]
    None,
    Restart,
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CellVAlign {
    #[default]
    Top,
    Center,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default = "one")]
    pub grid_span: u32,
    #[serde(default)]
    pub v_merge: VMerge,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub width_twips: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub shading: Option<String>,
    #[serde(default)]
    pub vertical_align: CellVAlign,
}

fn one() -> u32 {
    1
}

impl Cell {
    pub fn with_text(text: impl Into<String>, format: RunFormat) -> Self {
        Self {
            blocks: vec![Block::Paragraph(Paragraph::plain(text, format))],
            grid_span: 1,
            v_merge: VMerge::None,
            width_twips: None,
            shading: None,
            vertical_align: CellVAlign::Top,
        }
    }
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(p) => p.text(),
                Block::Table(t) => t.text(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Row {
    #[serde(default)]
    pub cells: Vec<Cell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Table {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub style_id: Option<String>,
    #[serde(default)]
    pub borders: bool,
    #[serde(default)]
    pub alignment: Alignment,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub width_twips: Option<u32>,
    #[serde(default)]
    pub rows: Vec<Row>,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            style_id: Some("TableGrid".into()),
            borders: true,
            alignment: Alignment::Left,
            width_twips: None,
            rows: Vec::new(),
        }
    }
}

impl Table {
    pub fn text(&self) -> String {
        self.rows
            .iter()
            .map(|r| {
                r.cells
                    .iter()
                    .map(|c| c.text().replace('\n', " "))
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn column_count(&self) -> usize {
        self.rows
            .iter()
            .map(|r| r.cells.iter().map(|c| c.grid_span.max(1) as usize).sum::<usize>())
            .max()
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
}

impl Block {
    pub fn text(&self) -> String {
        match self {
            Block::Paragraph(p) => p.text(),
            Block::Table(t) => t.text(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum StyleKind {
    #[default]
    Paragraph,
    Character,
    Table,
    Numbering,
}

impl StyleKind {
    pub fn ooxml(&self) -> &'static str {
        match self {
            StyleKind::Paragraph => "paragraph",
            StyleKind::Character => "character",
            StyleKind::Table => "table",
            StyleKind::Numbering => "numbering",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "paragraph" => Some(StyleKind::Paragraph),
            "character" => Some(StyleKind::Character),
            "table" => Some(StyleKind::Table),
            "numbering" => Some(StyleKind::Numbering),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StyleDef {
    pub id: String,
    pub name: String,
    pub kind: StyleKind,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub based_on: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub next_style: Option<String>,
    #[serde(default)]
    pub q_format: bool,
    #[serde(default)]
    pub default: bool,
    #[serde(default)]
    pub run: RunProps,
    #[serde(default)]
    pub para: ParaProps,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StyleSheet {
    #[serde(default)]
    pub doc_default_run: RunProps,
    #[serde(default)]
    pub doc_default_para: ParaProps,
    #[serde(default)]
    pub styles: Vec<StyleDef>,
}

impl Default for StyleSheet {
    fn default() -> Self {
        let mut para = vec![StyleDef {
            id: "Normal".into(),
            name: "Normal".into(),
            kind: StyleKind::Paragraph,
            based_on: None,
            next_style: None,
            q_format: false,
            default: true,
            run: RunProps::default(),
            para: ParaProps::default(),
        }];
        let headings = [
            ("Heading1", "heading 1", 32u32, "2F5496", 0u8, 240u32, 60u32),
            ("Heading2", "heading 2", 26, "2F5496", 1, 200, 40),
            ("Heading3", "heading 3", 24, "1F3763", 2, 160, 40),
            ("Heading4", "heading 4", 22, "2F5496", 3, 120, 20),
            ("Heading5", "heading 5", 22, "1F3763", 4, 120, 20),
            ("Heading6", "heading 6", 22, "1F3763", 5, 100, 20),
        ];
        for (id, name, sz, color, lvl, before, after) in headings {
            para.push(StyleDef {
                id: id.into(),
                name: name.into(),
                kind: StyleKind::Paragraph,
                based_on: Some("Normal".into()),
                next_style: Some("Normal".into()),
                q_format: true,
                default: false,
                run: RunProps {
                    bold: Some(true),
                    italic: if lvl == 3 || lvl == 5 { Some(true) } else { None },
                    color: Some(color.into()),
                    size_half_points: Some(sz),
                    ..Default::default()
                },
                para: ParaProps {
                    outline_level: Some(lvl),
                    keep_next: Some(true),
                    spacing_before: Some(before),
                    spacing_after: Some(after),
                    ..Default::default()
                },
            });
        }
        para.push(StyleDef {
            id: "Title".into(),
            name: "Title".into(),
            kind: StyleKind::Paragraph,
            based_on: Some("Normal".into()),
            next_style: Some("Normal".into()),
            q_format: true,
            default: false,
            run: RunProps {
                size_half_points: Some(52),
                bold: Some(true),
                color: Some("17365D".into()),
                ..Default::default()
            },
            para: ParaProps { spacing_after: Some(160), ..Default::default() },
        });
        para.push(StyleDef {
            id: "Subtitle".into(),
            name: "Subtitle".into(),
            kind: StyleKind::Paragraph,
            based_on: Some("Normal".into()),
            next_style: Some("Normal".into()),
            q_format: true,
            default: false,
            run: RunProps {
                size_half_points: Some(26),
                color: Some("595959".into()),
                italic: Some(true),
                ..Default::default()
            },
            para: ParaProps { spacing_after: Some(120), ..Default::default() },
        });
        para.push(StyleDef {
            id: "Quote".into(),
            name: "Quote".into(),
            kind: StyleKind::Paragraph,
            based_on: Some("Normal".into()),
            next_style: Some("Normal".into()),
            q_format: true,
            default: false,
            run: RunProps { italic: Some(true), color: Some("404040".into()), ..Default::default() },
            para: ParaProps {
                indent_left: Some(720),
                indent_right: Some(720),
                spacing_after: Some(120),
                ..Default::default()
            },
        });
        para.push(StyleDef {
            id: "Hyperlink".into(),
            name: "Hyperlink".into(),
            kind: StyleKind::Character,
            based_on: None,
            next_style: None,
            q_format: true,
            default: false,
            run: RunProps {
                color: Some("0563C1".into()),
                underline: Some(true),
                ..Default::default()
            },
            para: ParaProps::default(),
        });
        para.push(StyleDef {
            id: "TableGrid".into(),
            name: "Table Grid".into(),
            kind: StyleKind::Table,
            based_on: None,
            next_style: None,
            q_format: true,
            default: false,
            run: RunProps::default(),
            para: ParaProps::default(),
        });
        Self { doc_default_run: RunProps::default(), doc_default_para: ParaProps::default(), styles: para }
    }
}

impl StyleSheet {
    pub fn get(&self, id: &str) -> Option<&StyleDef> {
        self.styles.iter().find(|s| s.id == id)
    }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut StyleDef> {
        self.styles.iter_mut().find(|s| s.id == id)
    }
    pub fn default_para_style(&self) -> Option<&StyleDef> {
        self.styles
            .iter()
            .find(|s| s.kind == StyleKind::Paragraph && s.default)
            .or_else(|| self.get("Normal"))
    }
    /// Resolved chain for a style: ancestors first, then the style itself.
    pub fn chain(&self, id: &str) -> Vec<&StyleDef> {
        let mut chain = Vec::new();
        let mut cur = Some(id);
        for _ in 0..32 {
            let Some(s) = cur.and_then(|c| self.get(c)) else { break };
            if chain.iter().any(|x: &&StyleDef| x.id == s.id) {
                break;
            }
            chain.push(s);
            cur = s.based_on.as_deref();
        }
        chain.reverse();
        chain
    }
    pub fn style_run_props(&self, id: &str) -> RunProps {
        let mut p = RunProps::default();
        for s in self.chain(id) {
            p.merge_from(&s.run);
        }
        p
    }
    pub fn style_para_props(&self, id: &str) -> ParaProps {
        let mut p = ParaProps::default();
        for s in self.chain(id) {
            p.merge_from(&s.para);
        }
        p
    }
    /// Effective paragraph style id: explicit id or the default paragraph style.
    pub fn effective_para_style<'a>(&'a self, explicit: Option<&'a str>) -> Option<&'a str> {
        if let Some(id) = explicit {
            if self.get(id).is_some() {
                return Some(id);
            }
        }
        self.default_para_style().map(|s| s.id.as_str())
    }
}

fn default_wm_color() -> String {
    "BFBFBF".into()
}
fn default_wm_opacity() -> f32 {
    0.45
}
fn default_wm_size() -> u32 {
    54
}
fn default_columns() -> u16 {
    1
}
fn default_column_space() -> u32 {
    425
}

/// Text watermark written as a VML `v:shape/v:textpath` in the default header part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Watermark {
    pub text: String,
    #[serde(default = "default_wm_color")]
    pub color: String,
    #[serde(default = "default_wm_opacity")]
    pub opacity: f32,
    #[serde(default = "default_wm_size")]
    pub font_size_pt: u32,
    #[serde(default)]
    pub diagonal: bool,
}

impl Default for Watermark {
    fn default() -> Self {
        Self { text: String::new(), color: default_wm_color(), opacity: default_wm_opacity(), font_size_pt: default_wm_size(), diagonal: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageSetup {
    pub width_twips: u32,
    pub height_twips: u32,
    pub margin_top: u32,
    pub margin_right: u32,
    pub margin_bottom: u32,
    pub margin_left: u32,
    pub header_distance: u32,
    pub footer_distance: u32,
    pub gutter: u32,
    pub landscape: bool,
    /// Number of text columns in `w:cols` (1 = single column).
    #[serde(default = "default_columns")]
    pub columns: u16,
    #[serde(default = "default_column_space")]
    pub column_space_twips: u32,
    #[serde(default)]
    pub column_separator: bool,
    /// Section watermark; serialized through the default header part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<Watermark>,
}

impl Default for PageSetup {
    fn default() -> Self {
        // A4 portrait with 1 inch top/bottom and 1.25 inch left/right margins.
        Self {
            width_twips: 11906,
            height_twips: 16838,
            margin_top: 1440,
            margin_right: 1800,
            margin_bottom: 1440,
            margin_left: 1800,
            header_distance: 851,
            footer_distance: 992,
            gutter: 0,
            landscape: false,
            columns: 1,
            column_space_twips: 425,
            column_separator: false,
            watermark: None,
        }
    }
}

impl PageSetup {
    pub fn usable_width_twips(&self) -> u32 {
        self.width_twips.saturating_sub(self.margin_left + self.margin_right + self.gutter)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Metadata {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub creator: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub last_modified_by: String,
    #[serde(default)]
    pub revision: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub modified: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub metadata: Metadata,
    pub page: PageSetup,
    #[serde(default)]
    pub header: Vec<Block>,
    #[serde(default)]
    pub footer: Vec<Block>,
    pub blocks: Vec<Block>,
    pub default_run: RunFormat,
    pub default_para: ParaFormat,
    pub styles: StyleSheet,
    /// Structured footnotes referenced by `Inline::FootnoteReference`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub footnotes: Vec<Note>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endnotes: Vec<Note>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    /// Binary media referenced by pictures / OLE previews.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<MediaAsset>,
    /// Settings flag `<w:trackChanges/>`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub track_changes: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        let styles = StyleSheet::default();
        let mut default_run = RunFormat::default();
        styles.doc_default_run.apply_to(&mut default_run);
        styles.style_run_props("Normal").apply_to(&mut default_run);
        let mut default_para = ParaFormat::default();
        styles.doc_default_para.apply_to(&mut default_para);
        styles.style_para_props("Normal").apply_to(&mut default_para);
        Self {
            metadata: Metadata::default(),
            page: PageSetup::default(),
            header: Vec::new(),
            footer: Vec::new(),
            blocks: Vec::new(),
            default_run,
            default_para,
            styles,
            footnotes: Vec::new(),
            endnotes: Vec::new(),
            comments: Vec::new(),
            media: Vec::new(),
            track_changes: false,
        }
    }

    pub fn media(&self, id: &str) -> Option<&MediaAsset> {
        self.media.iter().find(|m| m.id == id)
    }

    pub fn media_mut(&mut self, id: &str) -> Option<&mut MediaAsset> {
        self.media.iter_mut().find(|m| m.id == id)
    }

    /// Ensure an asset has a unique id, filename and non-empty content type; return its id.
    pub fn add_media(&mut self, filename: &str, content_type: &str, data: Vec<u8>) -> String {
        let ext = filename.rsplit('.').next().unwrap_or("bin").to_ascii_lowercase();
        let ct = if content_type.trim().is_empty() { mime_for_ext(&ext).to_string() } else { content_type.to_string() };
        let stem = filename.rsplit('/').next().unwrap_or(filename);
        let base = self.media.len() + 1;
        let mut id = format!("media{base}");
        let mut n = base;
        while self.media.iter().any(|m| m.id == id || m.filename == stem) {
            n += 1;
            id = format!("media{n}");
        }
        let final_name = if stem.is_empty() { format!("image{n}.{ext}") } else { stem.to_string() };
        self.media.push(MediaAsset { id: id.clone(), filename: final_name, content_type: ct, data });
        id
    }

    /// Compute final formatting for a paragraph style (defaults -> style chain -> direct).
    pub fn resolve_para(&self, style_id: Option<&str>, direct: &ParaProps) -> ParaFormat {
        let mut f = self.default_para.clone();
        if let Some(sid) = self.styles.effective_para_style(style_id) {
            self.styles.style_para_props(sid).apply_to(&mut f);
        }
        direct.apply_to(&mut f);
        f
    }

    /// Compute final formatting for a run inside a paragraph style.
    pub fn resolve_run(
        &self,
        para_style: Option<&str>,
        run_style: Option<&str>,
        direct: &RunProps,
    ) -> RunFormat {
        let mut f = self.default_run.clone();
        if let Some(sid) = &self.default_para_style_id() {
            if let Some(sid) = sid.as_deref() {
                self.styles.style_run_props(sid).apply_to(&mut f);
            }
        }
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

    fn default_para_style_id(&self) -> Option<Option<String>> {
        self.styles.default_para_style().map(|s| Some(s.id.clone()))
    }

    /// Apply a named paragraph style to paragraph `index` (0-based over all blocks).
    pub fn apply_paragraph_style(&mut self, index: usize, style_id: &str) -> Result<(), String> {
        if self.styles.get(style_id).is_none() {
            return Err(format!("unknown style: {style_id}"));
        }
        let doc_defaults = self.default_run.clone();
        let styles = self.styles.clone();
        let Some(Block::Paragraph(p)) = self.blocks.get_mut(index) else {
            return Err(format!("block {index} is not a paragraph"));
        };
        // Recompute from the style chain; explicit direct differences are flattened.
        let mut pf = ParaFormat::default();
        styles.doc_default_para.apply_to(&mut pf);
        styles.style_para_props(style_id).apply_to(&mut pf);
        p.style_id = Some(style_id.to_string());
        p.format = pf;
        for r in p.runs_mut() {
            let mut rf = doc_defaults.clone();
            styles.style_run_props(style_id).apply_to(&mut rf);
            r.format = rf;
        }
        Ok(())
    }
}
