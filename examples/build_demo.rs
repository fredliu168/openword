//! Builds samples/rust_features.docx with the public Rust API.
//! Run: cargo run --offline --example build_demo

use wps_word::model::*;
use wps_word::{to_html, to_markdown, to_text, write_docx};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut doc = Document::new();
    doc.metadata.title = "Rust Writer 功能演示".into();
    doc.metadata.subject = "WPS Writer 核心功能重写".into();
    doc.metadata.creator = "小码酱".into();
    doc.metadata.last_modified_by = "小码酱".into();
    doc.metadata.keywords = "Rust, DOCX, WPS, Writer".into();
    doc.metadata.description = "由 wps-word-rs 生成的功能覆盖样本".into();
    doc.metadata.revision = "1".into();
    doc.page.margin_left = 1440;
    doc.page.margin_right = 1440;

    doc.push_paragraph("Rust Writer 功能演示", Some("Title"))?;
    doc.push_paragraph("基于 WPS Office 12.1.0.30321 逆向证据重写的核心 DOCX 引擎", Some("Subtitle"))?;

    doc.push_heading("1. 字符与段落格式", 1)?;
    let base = doc.default_run.clone();
    let bold = RunFormat { bold: true, ..base.clone() };
    let italic = RunFormat { italic: true, ..base.clone() };
    let underline_red = RunFormat { underline: true, color: "C00000".into(), bold: true, ..base.clone() };
    let highlight = RunFormat { highlight: Some("FFF2CC".into()), bold: true, ..base.clone() };
    let sup = RunFormat { vert_align: VertAlign::Superscript, ..base.clone() };
    let link = RunFormat { color: "0563C1".into(), underline: true, ..base.clone() };
    let mono = RunFormat { font_ascii: "Consolas".into(), font_hansi: "Consolas".into(), color: "1F3864".into(), ..base.clone() };
    let inlines = vec![
        Inline::Run(Run::new("普通文本，", base.clone())),
        Inline::Run(Run::new("加粗", bold)),
        Inline::Run(Run::new("、", base.clone())),
        Inline::Run(Run::new("斜体", italic)),
        Inline::Run(Run::new("、", base.clone())),
        Inline::Run(Run::new("红色下划线加粗", underline_red)),
        Inline::Run(Run::new("、", base.clone())),
        Inline::Run(Run::new("黄色底纹", highlight)),
        Inline::Run(Run::new("、x", base.clone())),
        Inline::Run(Run::new("2", sup)),
        Inline::Run(Run::new(" 上标、", base.clone())),
        Inline::Run(Run::new("fn main()", mono)),
        Inline::Run(Run::new(" 等宽字体。", base.clone())),
    ];
    doc.push_inlines(inlines, None)?;

    let mut mixed = Paragraph::plain("超链接：", base.clone());
    mixed.inlines.push(Inline::Hyperlink(Hyperlink {
        runs: vec![Run { text: "WPS 官网".into(), format: link.clone(), style_id: Some("Hyperlink".into()) }],
        url: Some("https://www.wps.cn/".into()),
        anchor: None,
        tooltip: Some("打开 WPS 官网".into()),
    }));
    mixed.inlines.push(Inline::Run(Run::new("，内部锚点：", base.clone())));
    mixed.inlines.push(Inline::Hyperlink(Hyperlink {
        runs: vec![Run { text: "跳到第二节".into(), format: link, style_id: Some("Hyperlink".into()) }],
        url: None,
        anchor: Some("section2".into()),
        tooltip: None,
    }));
    mixed.inlines.push(Inline::Run(Run::new("。", base.clone())));
    doc.push_inlines(mixed.inlines, None)?;

    let mut centered = Paragraph::plain("居中对齐、段前段后 6pt、1.5 倍行距的段落。", base.clone());
    centered.format.alignment = Alignment::Center;
    centered.format.spacing_before = 120;
    centered.format.spacing_after = 120;
    centered.format.line = Some(360);
    centered.format.line_rule = Some(LineRule::Auto);
    doc.blocks.push(Block::Paragraph(centered));
    let mut right = Paragraph::plain("右对齐的签名行：小码酱", base.clone());
    right.format.alignment = Alignment::Right;
    right.format.indent_right = 720;
    doc.blocks.push(Block::Paragraph(right));
    doc.push_paragraph("引用样式段：把逆向证据变成可测试的 Rust 代码。", Some("Quote"))?;

    doc.push_heading("2. 列表", 1)?;
    doc.push_paragraph("无序列表：", None)?;
    doc.push_list_item("第一项（项目符号）", ListKind::Bullet, 0)?;
    doc.push_list_item("第二项（项目符号）", ListKind::Bullet, 0)?;
    doc.push_list_item("嵌套子项", ListKind::Bullet, 1)?;
    doc.push_paragraph("WPS 中文默认编号（chineseCounting）：", None)?;
    doc.push_list_item("步骤一", ListKind::ChineseCounting, 0)?;
    doc.push_list_item("步骤二", ListKind::ChineseCounting, 0)?;
    doc.push_list_item("步骤三", ListKind::ChineseCounting, 0)?;
    doc.push_paragraph("阿拉伯数字编号：", None)?;
    doc.push_list_item("First", ListKind::Decimal, 0)?;
    doc.push_list_item("Second", ListKind::Decimal, 0)?;

    doc.push_heading("3. 表格", 1)?;
    let mut table = Table { width_twips: Some(9026), ..Table::default() };
    let header_fmt = RunFormat { bold: true, color: "FFFFFF".into(), ..base.clone() };
    let mut hdr = Row::default();
    for (i, t) in ["模块", "职责", "逆向证据"].iter().enumerate() {
        let mut c = Cell::with_text(*t, header_fmt.clone());
        c.shading = Some("4472C4".into());
        c.vertical_align = CellVAlign::Center;
        if i == 0 {
            c.width_twips = Some(1800);
        }
        hdr.cells.push(c);
    }
    table.rows.push(hdr);
    // Row with a horizontal merge (gridSpan=2).
    let mut r2 = Row::default();
    r2.cells.push(Cell {
        blocks: vec![Block::Paragraph(Paragraph::plain("跨两列单元格", base.clone()))],
        grid_span: 2,
        v_merge: VMerge::None,
        width_twips: Some(5412),
        shading: Some("D9E2F3".into()),
        vertical_align: CellVAlign::Center,
    });
    r2.cells.push(Cell::with_text("第三列", base.clone()));
    table.rows.push(r2);

    // Two rows with a vertical merge in the first column.
    let mut r3 = Row::default();
    let mut merged_top = Cell::with_text("纵向合并", base.clone());
    merged_top.v_merge = VMerge::Restart;
    r3.cells.push(merged_top);
    r3.cells.push(Cell::with_text("普通 B3", base.clone()));
    r3.cells.push(Cell::with_text("普通 C3", base.clone()));
    table.rows.push(r3);

    let mut r4 = Row::default();
    let mut merged_bottom = Cell::with_text("", base.clone());
    merged_bottom.v_merge = VMerge::Continue;
    r4.cells.push(merged_bottom);
    r4.cells.push(Cell::with_text("普通 B4", base.clone()));
    let mut shaded = Cell::with_text("带底纹 C4", base.clone());
    shaded.shading = Some("FFF2CC".into());
    r4.cells.push(shaded);
    table.rows.push(r4);
    doc.blocks.push(Block::Table(table));

    doc.push_heading("4. 页眉页脚与元数据", 1)?;
    doc.push_paragraph("本文件由纯 Rust 引擎生成，页眉与页脚位于独立 OPC 部件，使用关系文件关联。", None)?;
    let mut anchor_p = Paragraph::plain("（这里对应内部锚点 section2 的落点。）", base);
    anchor_p.format.alignment = Alignment::Justify;
    doc.blocks.push(Block::Paragraph(anchor_p));

    doc.set_header_text("Rust Writer · 功能演示页眉");
    doc.set_footer_text("由 wps-word-rs 生成 · 页脚");

    std::fs::create_dir_all("samples")?;
    let bytes = write_docx(&doc)?;
    std::fs::write("samples/rust_features.docx", &bytes)?;
    std::fs::write("samples/rust_features.txt", to_text(&doc))?;
    std::fs::write("samples/rust_features.md", to_markdown(&doc))?;
    std::fs::write("samples/rust_features.html", to_html(&doc))?;
    println!("wrote samples/rust_features.docx ({} bytes)", bytes.len());
    Ok(())
}
