//! Integration tests: model round-trip, WPS-authored fixture, editing, exporters.

use wps_word::edit::document_stats;
use wps_word::export::*;
use wps_word::model::*;
use wps_word::zip::ZipArchive;
use wps_word::{read_docx, write_docx};

fn rich_doc() -> Document {
    let mut doc = Document::new();
    doc.metadata.title = "Round Trip 测试".into();
    doc.metadata.creator = "小码酱".into();
    doc.metadata.revision = "3".into();
    doc.push_paragraph("Round Trip 测试", Some("Title")).unwrap();
    let base = doc.default_run.clone();
    let mut p = Paragraph::plain("普通 ", base.clone());
    p.inlines.push(Inline::Run(Run {
        text: "加粗\n换行\t制表".into(),
        format: RunFormat { bold: true, italic: true, underline: true, strike: true, color: "C00000".into(), size_half_points: 30, highlight: Some("FFFF00".into()), ..base.clone() },
        style_id: None,
    }));
    p.inlines.push(Inline::Run(Run {
        text: "上标".into(),
        format: RunFormat { vert_align: VertAlign::Superscript, font_ascii: "Arial".into(), font_hansi: "Arial".into(), ..base.clone() },
        style_id: None,
    }));
    p.inlines.push(Inline::Hyperlink(Hyperlink {
        runs: vec![Run {
            text: "链接 & <标签>".into(),
            format: RunFormat { color: "0563C1".into(), underline: true, ..base.clone() },
            style_id: None,
        }],
        url: Some("https://example.com/?a=1&b=2".into()),
        anchor: None,
        tooltip: Some("提示 \"quoted\"".into()),
    }));
    p.format.alignment = Alignment::Justify;
    p.format.spacing_before = 100;
    p.format.spacing_after = 140;
    p.format.line = Some(336);
    p.format.line_rule = Some(LineRule::Auto);
    p.format.indent_left = 300;
    p.format.indent_right = 120;
    p.format.first_line = -60;
    doc.blocks.push(Block::Paragraph(p));
    doc.push_heading("第一章 标题", 1).unwrap();
    doc.push_paragraph("引用内容", Some("Quote")).unwrap();
    doc.push_list_item("项目一", ListKind::Bullet, 0).unwrap();
    doc.push_list_item("项目二", ListKind::Bullet, 1).unwrap();
    doc.push_list_item("步骤一", ListKind::ChineseCounting, 0).unwrap();
    doc.push_list_item("步骤二", ListKind::ChineseCounting, 0).unwrap();
    doc.push_list_item("First", ListKind::Decimal, 0).unwrap();

    let mut table = Table { width_twips: Some(8000), ..Table::default() };
    let header_fmt = RunFormat { bold: true, color: "FFFFFF".into(), ..base.clone() };
    let mut h1 = Row::default();
    for t in ["A", "B", "C"] {
        let mut c = Cell::with_text(t, header_fmt.clone());
        c.shading = Some("4472C4".into());
        h1.cells.push(c);
    }
    table.rows.push(h1);
    let mut r2 = Row::default();
    r2.cells.push(Cell { blocks: vec![Block::Paragraph(Paragraph::plain("合并 AB", base.clone()))], grid_span: 2, v_merge: VMerge::None, width_twips: Some(5000), shading: Some("D9E2F3".into()), vertical_align: CellVAlign::Center });
    r2.cells.push(Cell::with_text("C2", base.clone()));
    table.rows.push(r2);
    let mut r3 = Row::default();
    let mut vm = Cell::with_text("纵向", base.clone());
    vm.v_merge = VMerge::Restart;
    r3.cells.push(vm);
    r3.cells.push(Cell::with_text("B3", base.clone()));
    let mut shaded = Cell::with_text("C3", base.clone());
    shaded.shading = Some("FFF2CC".into());
    shaded.vertical_align = CellVAlign::Bottom;
    r3.cells.push(shaded);
    table.rows.push(r3);
    let mut r4 = Row::default();
    let mut cont = Cell::with_text("", base.clone());
    cont.v_merge = VMerge::Continue;
    r4.cells.push(cont);
    r4.cells.push(Cell::with_text("B4", base.clone()));
    r4.cells.push(Cell::with_text("C4", base.clone()));
    table.rows.push(r4);
    doc.blocks.push(Block::Table(table));
    doc.push_paragraph("表格后的末尾段落。", None).unwrap();

    doc.set_header_text("页眉 <测试> & 信息");
    doc.set_footer_text("页脚\t第二列");
    doc
}

#[test]
fn model_roundtrip_preserves_formatting_structure_and_metadata() {
    let doc = rich_doc();
    let bytes = write_docx(&doc).unwrap();
    let zip = ZipArchive::read(&bytes).unwrap();
    for part in [
        "[Content_Types].xml", "_rels/.rels", "word/document.xml", "word/_rels/document.xml.rels",
        "word/styles.xml", "word/settings.xml", "word/numbering.xml", "word/header1.xml",
        "word/footer1.xml", "docProps/core.xml", "docProps/app.xml",
    ] {
        assert!(zip.get(part).is_some(), "missing part {part}");
    }
    let back = read_docx(&bytes).unwrap();
    assert_eq!(back.metadata.title, "Round Trip 测试");
    assert_eq!(back.metadata.creator, "小码酱");
    assert_eq!(back.metadata.revision, "3");
    assert_eq!(back.page.width_twips, 11906);
    assert_eq!(back.page.height_twips, 16838);
    assert_eq!(back.header[0].text(), "页眉 <测试> & 信息");
    assert_eq!(back.footer[0].text(), "页脚\t第二列");

    // Title + rich paragraph
    match &back.blocks[0] {
        Block::Paragraph(p) => {
            assert_eq!(p.style_id.as_deref(), Some("Title"));
            let r = p.runs()[0];
            assert!(r.format.bold && !r.format.italic);
            assert!(r.format.size_half_points >= 40);
        }
        _ => panic!("expected paragraph"),
    }
    let Block::Paragraph(p) = &back.blocks[1] else { panic!() };
    assert_eq!(p.text(), "普通 加粗\n换行\t制表上标链接 & <标签>");
    assert_eq!(p.format.alignment, Alignment::Justify);
    assert_eq!(p.format.spacing_before, 100);
    assert_eq!(p.format.spacing_after, 140);
    assert_eq!(p.format.line, Some(336));
    assert_eq!(p.format.indent_left, 300);
    assert_eq!(p.format.indent_right, 120);
    assert_eq!(p.format.first_line, -60);
    let fmt = &p.inlines[1].clone();
    let Inline::Run(br) = fmt else { panic!() };
    assert!(br.format.bold && br.format.italic && br.format.underline && br.format.strike);
    assert_eq!(br.format.color, "C00000");
    assert_eq!(br.format.size_half_points, 30);
    assert_eq!(br.format.highlight.as_deref(), Some("FFFF00"));
    let Inline::Run(sup) = &p.inlines[2] else { panic!() };
    assert_eq!(sup.format.vert_align, VertAlign::Superscript);
    assert_eq!(sup.format.font_ascii, "Arial");
    let Inline::Hyperlink(h) = &p.inlines[3] else { panic!() };
    assert_eq!(h.text(), "链接 & <标签>");
    assert_eq!(h.url.as_deref(), Some("https://example.com/?a=1&b=2"));
    assert_eq!(h.tooltip.as_deref(), Some("提示 \"quoted\""));

    // Headings, quote and lists
    let Block::Paragraph(h1) = &back.blocks[2] else { panic!() };
    assert_eq!(h1.style_id.as_deref(), Some("Heading1"));
    assert_eq!(h1.format.outline_level, Some(0));
    assert!(h1.runs()[0].format.bold);
    let Block::Paragraph(quote) = &back.blocks[3] else { panic!() };
    assert_eq!(quote.style_id.as_deref(), Some("Quote"));
    assert!(quote.runs()[0].format.italic);
    let lists: Vec<(ListKind, u8, String)> = back.blocks[4..9]
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => {
                let n = p.format.numbering.clone().expect("numbering");
                (n.kind, n.level, p.text())
            }
            _ => panic!(),
        })
        .collect();
    assert_eq!(lists[0], (ListKind::Bullet, 0, "项目一".into()));
    assert_eq!(lists[1], (ListKind::Bullet, 1, "项目二".into()));
    assert_eq!(lists[2], (ListKind::ChineseCounting, 0, "步骤一".into()));
    assert_eq!(lists[3], (ListKind::ChineseCounting, 0, "步骤二".into()));
    assert_eq!(lists[4], (ListKind::Decimal, 0, "First".into()));

    // Table
    let Block::Table(t) = &back.blocks[9] else { panic!() };
    assert!(t.borders);
    assert_eq!(t.width_twips, Some(8000));
    assert_eq!(t.rows.len(), 4);
    assert_eq!(t.column_count(), 3);
    assert!(t.rows[0].cells[0].blocks[0].text().contains("A"));
    let r0 = &t.rows[0].cells[0];
    let Block::Paragraph(hp) = &r0.blocks[0] else { panic!() };
    assert!(hp.runs()[0].format.bold);
    assert_eq!(hp.runs()[0].format.color, "FFFFFF");
    assert_eq!(r0.shading.as_deref(), Some("4472C4"));
    assert_eq!(t.rows[1].cells[0].grid_span, 2);
    assert_eq!(t.rows[1].cells[0].vertical_align, CellVAlign::Center);
    assert_eq!(t.rows[1].cells[0].text(), "合并 AB");
    assert_eq!(t.rows[2].cells[0].v_merge, VMerge::Restart);
    assert_eq!(t.rows[3].cells[0].v_merge, VMerge::Continue);
    assert_eq!(t.rows[2].cells[2].shading.as_deref(), Some("FFF2CC"));
    assert_eq!(t.rows[2].cells[2].vertical_align, CellVAlign::Bottom);
    assert_eq!(stats(&back).tables, 1);
}

fn stats(d: &Document) -> wps_word::edit::DocumentStats {
    document_stats(d)
}

#[test]
fn json_model_serialization_roundtrips() {
    let doc = rich_doc();
    let json = serde_json::to_string(&doc).unwrap();
    let back: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(doc, back);
    let rebuilt = read_docx(&write_docx(&back).unwrap()).unwrap();
    assert_eq!(to_text(&rebuilt), to_text(&doc));
    assert_eq!(to_markdown(&rebuilt), to_markdown(&doc));
    assert_eq!(to_html(&rebuilt), to_html(&doc));
}

#[test]
fn wps_authored_reference_is_parsed_faithfully() {
    let bytes = include_bytes!("../samples/wps_reference.docx");
    let zip = ZipArchive::read(bytes).unwrap();
    assert!(zip.entries.values().any(|e| e.method == 8), "fixture should exercise DEFLATE");
    let doc = read_docx(bytes).unwrap();
    let st = document_stats(&doc);
    assert_eq!(st.tables, 1);
    assert_eq!(st.list_items, 4);
    assert_eq!(st.headings, 3);
    assert_eq!(st.paragraphs, 19);
    assert_eq!(doc.page.width_twips, 11906);
    assert_eq!(doc.page.height_twips, 16838);
    assert_eq!(doc.header[0].text(), "WPS 参考样本页眉");
    assert_eq!(doc.footer[0].text(), "页脚：仅用于互操作测试");

    let paras: Vec<&Paragraph> = doc
        .blocks
        .iter()
        .filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
        .collect();
    // The title is WPS's built-in Title style (numeric styleId 6) with outlineLvl 0.
    assert_eq!(paras[0].text(), "WPS Writer 参考样本");
    assert_eq!(paras[0].format.outline_level, Some(0));
    assert_eq!(paras[0].style_id.as_deref(), Some("6"));

    let rich = paras.iter().find(|p| p.text().starts_with("普通文本")).unwrap();
    assert_eq!(rich.text(), "普通文本 加粗 与 斜体 以及 红色下划线；结束。");
    let runs = rich.runs();
    assert!(runs.iter().any(|r| r.text == "加粗" && r.format.bold));
    assert!(runs.iter().any(|r| r.text == "斜体" && r.format.italic));
    assert!(runs.iter().any(|r| r.text == "红色下划线" && r.format.underline && r.format.color == "FF0000"));
    // Toggle isolation: neighbouring runs stay regular.
    assert!(runs.iter().any(|r| r.text == "普通文本 " && !r.format.bold && !r.format.italic && !r.format.underline));

    let h1 = paras.iter().find(|p| p.text() == "一、逆向概览").unwrap();
    assert_eq!(h1.style_id.as_deref(), Some("2"));
    assert_eq!(h1.format.outline_level, Some(0));
    let h2 = paras.iter().find(|p| p.text() == "二、功能清单").unwrap();
    assert_eq!(h2.format.outline_level, Some(1));
    let centered = paras.iter().find(|p| p.text().starts_with("居中对齐")).unwrap();
    assert_eq!(centered.format.alignment, Alignment::Center);

    let kind_of = |text: &str| paras.iter().find(|p| p.text() == text).unwrap().format.numbering.clone().unwrap().kind;
    assert_eq!(kind_of("第一项"), ListKind::Bullet);
    assert_eq!(kind_of("第二项"), ListKind::Bullet);
    assert_eq!(kind_of("步骤一"), ListKind::ChineseCounting);
    assert_eq!(kind_of("步骤二"), ListKind::ChineseCounting);

    let Block::Table(t) = doc.blocks.iter().find(|b| matches!(b, Block::Table(_))).unwrap() else { unreachable!() };
    assert_eq!(t.rows.len(), 2);
    assert!(t.borders);
    let cells: Vec<String> = t.rows[0].cells.iter().map(|c| c.text()).collect();
    assert_eq!(cells, ["项目", "WPS 模块", "作用"]);
    assert_eq!(t.rows[1].cells[1].text(), "wpsio.dll");
    assert!(t.rows[0].cells[0].blocks.iter().any(|b| matches!(b, Block::Paragraph(p) if p.runs()[0].format.bold)));

    // Exporters on the real WPS document.
    let html = to_html(&doc);
    assert!(html.contains("<span class=\"list-marker\">一、</span>"));
    assert!(html.contains("<span class=\"list-marker\">二、</span>"));
    assert!(html.contains("WPS 参考样本页眉"));
    let md = to_markdown(&doc);
    assert!(md.contains("**加粗**"));
    assert!(md.contains("*斜体*"));
    assert!(md.contains("| --- | --- | --- |"));

    // Our writer must be able to rewrite the WPS document without losing semantics.
    let rewritten = write_docx(&doc).unwrap();
    let again = read_docx(&rewritten).unwrap();
    assert_eq!(to_text(&again), to_text(&doc));
    assert_eq!(to_markdown(&again), to_markdown(&doc));
    let st2 = document_stats(&again);
    assert_eq!((st2.tables, st2.list_items, st2.headings), (1, 4, 3));
}

#[test]
fn editing_api_handles_runs_styles_and_search_replace() {
    let mut doc = Document::new();
    let base = doc.default_run.clone();
    let mut p = Paragraph::plain("Hello ", base.clone());
    p.inlines.push(Inline::Run(Run::new("World", RunFormat { bold: true, ..base.clone() })));
    p.inlines.push(Inline::Run(Run::new("!", RunFormat { italic: true, ..base.clone() })));
    doc.blocks.push(Block::Paragraph(p));
    let bold_idx = doc.push_paragraph("可加粗的段落", None).unwrap();
    assert_eq!(bold_idx, 1);

    // Cross-run replacement: replacement inherits the start run's format.
    assert_eq!(doc.replace_text("lo Wo", "LO-WO"), 1);
    {
        let Block::Paragraph(p1) = &doc.blocks[0] else { panic!() };
        assert_eq!(p1.text(), "HelLO-WOrld!");
        let runs = p1.runs();
        assert_eq!(runs[0].text, "HelLO-WO");
        assert!(!runs[0].format.bold);
        assert_eq!(runs[1].text, "rld");
        assert!(runs[1].format.bold);
        assert_eq!(runs[2].text, "!");
        assert!(runs[2].format.italic);
    }
    assert_eq!(doc.replace_text("zzz", "x"), 0);
    assert_eq!(doc.replace_text("", "x"), 0);
    assert_eq!(doc.replace_text("Hello", "Hi"), 0);
    assert_eq!(doc.replace_text("HelLO", "Hello"), 1);
    {
        let Block::Paragraph(p1) = &doc.blocks[0] else { panic!() };
        assert_eq!(p1.text(), "Hello-WOrld!");
        assert!(p1.runs()[1].format.bold);
        assert!(p1.runs()[2].format.italic);
    }

    // Style application resolves style chain formatting.
    doc.apply_paragraph_style(1, "Heading1").unwrap();
    let Block::Paragraph(p2) = &doc.blocks[1] else { panic!() };
    assert_eq!(p2.style_id.as_deref(), Some("Heading1"));
    assert_eq!(p2.format.outline_level, Some(0));
    assert!(p2.format.keep_next);
    assert!(p2.runs()[0].format.bold);
    assert_eq!(p2.runs()[0].format.size_half_points, 32);
    assert!(doc.apply_paragraph_style(1, "NoSuchStyle").is_err());

    // Insert / set / align / remove
    doc.insert_paragraph(1, "插入的段落", None).unwrap();
    assert_eq!(doc.blocks[1].text(), "插入的段落");
    doc.set_alignment(1, Alignment::Right).unwrap();
    let Block::Paragraph(ins) = &doc.blocks[1] else { panic!() };
    assert_eq!(ins.format.alignment, Alignment::Right);
    doc.set_block_text(1, "更新后的文本").unwrap();
    assert_eq!(doc.blocks[1].text(), "更新后的文本");
    doc.set_block_text(0, "原段落已更新").unwrap();
    assert_eq!(doc.blocks[0].text(), "原段落已更新");
    doc.remove_block(1).unwrap();
    assert_eq!(doc.blocks.len(), 2);
    assert!(doc.insert_paragraph(99, "末尾", Some("Quote")).is_ok());
    assert_eq!(doc.blocks.last().unwrap().text(), "末尾");
}

#[test]
fn exporters_escape_html_and_markdown_and_render_lists() {
    let mut doc = Document::new();
    doc.metadata.title = "<Rust & WPS>".into();
    let base = doc.default_run.clone();
    doc.push_paragraph("文本 <script>alert(\"x\")</script> & 结束", None).unwrap();
    let mut p = Paragraph::plain("", base.clone());
    p.inlines.clear();
    p.inlines.push(Inline::Hyperlink(Hyperlink {
        runs: vec![Run::new("点击", base.clone())],
        url: Some("https://example.com/a?x=1&y=2".into()),
        anchor: None,
        tooltip: Some("\"tip\"".into()),
    }));
    p.inlines.push(Inline::Run(Run::new(" ", base.clone())));
    p.inlines.push(Inline::Hyperlink(Hyperlink {
        runs: vec![Run::new("坏链接", base.clone())],
        url: Some("javascript:alert(1)".into()),
        anchor: None,
        tooltip: None,
    }));
    doc.blocks.push(Block::Paragraph(p));
    for i in 1..=12 {
        doc.push_list_item(&format!("条目{i}"), ListKind::ChineseCounting, 0).unwrap();
    }
    doc.push_list_item("bullet", ListKind::Bullet, 0).unwrap();
    let mut table = Table::default();
    let mut row = Row::default();
    row.cells.push(Cell::with_text("a|b", base.clone()));
    row.cells.push(Cell::with_text("c*d", base.clone()));
    table.rows.push(row);
    doc.blocks.push(Block::Table(table));

    let html = to_html(&doc);
    assert!(html.contains("&lt;Rust &amp; WPS&gt;"));
    assert!(!html.contains("<script>alert"));
    assert!(html.contains("&lt;script&gt;alert(\"x\")&lt;/script&gt;"));
    assert!(html.contains("href=\"https://example.com/a?x=1&amp;y=2\""));
    assert!(html.contains("rel=\"noopener noreferrer\""));
    assert!(!html.contains("href=\"javascript:"));
    assert!(html.contains("坏链接"));
    assert!(html.contains(">一、</span>"));
    assert!(html.contains(">十一、</span>"));
    assert!(html.contains(">十二、</span>"));
    assert!(html.contains("•"));
    assert!(html.contains("table class=\"doc-table bordered\""));

    let md = to_markdown(&doc);
    assert!(md.contains("1. 条目1"));
    assert!(md.contains("1. 条目12"));
    assert!(md.contains("- bullet"));
    assert!(md.contains("\\|") || md.contains("a\\|b"));
    let txt = to_text(&doc);
    assert!(txt.contains("a|b\tc*d"));
}

#[test]
fn stats_count_cjk_characters_and_latin_numbers() {
    let mut doc = Document::new();
    doc.push_paragraph("你好 world 123", None).unwrap();
    let st = document_stats(&doc);
    assert_eq!(st.words, 4); // 你, 好, world, 123
    assert_eq!(st.characters, 10); // 2 + 5 + 3 non-whitespace chars
    assert_eq!(st.characters_with_spaces, 12);
    assert_eq!(st.paragraphs, 1);
}
