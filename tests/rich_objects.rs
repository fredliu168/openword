//! Rich-object round-trip tests: images, charts, OLE, comments, tracked changes,
//! footnotes/endnotes bodies, watermark and multi-column section settings.

use wps_word::edit::document_stats;
use wps_word::model::*;
use wps_word::zip::ZipArchive;
use wps_word::{read_docx, to_html, to_markdown, to_text, write_docx};

const LANDSCAPE: &[u8] = include_bytes!("../samples/assets/landscape.png");
const BADGE: &[u8] = include_bytes!("../samples/assets/w-badge.png");

fn rich_document() -> Document {
    let mut doc = Document::new();
    doc.metadata.title = "高级富对象回环测试".into();
    doc.metadata.creator = "小码酱".into();
    let run = doc.default_run.clone();
    doc.push_heading("高级富对象回环测试", 1).unwrap();

    // ---------- picture ----------
    let pic_id = doc.add_media("landscape.png", "image/png", LANDSCAPE.to_vec());
    let badge_id = doc.add_media("w-badge.png", "image/png", BADGE.to_vec());
    let mut p = Paragraph::plain("图片：", run.clone());
    p.inlines.push(Inline::Image(Image { media_id: pic_id, name: "Rust 风景图".into(), alt: "蓝紫渐变的示例插图".into(), width_emu: 4_267_200, height_emu: 2_400_300 }));
    doc.blocks.push(Block::Paragraph(p));

    // ---------- chart ----------
    let mut p = Paragraph::plain("图表：", run.clone());
    p.inlines.push(Inline::Chart(Chart {
        id: "sales".into(),
        title: "季度销售额（万元）".into(),
        kind: ChartKind::Column,
        categories: vec!["Q1".into(), "Q2".into(), "Q3".into(), "Q4".into()],
        series: vec![
            ChartSeries { name: "2026".into(), values: vec![12.5, 18.0, 15.5, 22.0] },
            ChartSeries { name: "2025".into(), values: vec![9.0, 13.5, 16.0, 19.5] },
        ],
        ..Chart::default()
    }));
    doc.blocks.push(Block::Paragraph(p));

    // ---------- OLE ----------
    let ole_bytes = b"WPS-WORD-RS-OLE-EMBEDDED-PACKAGE\0\x01\x02\x03\x04payload".to_vec();
    let mut p = Paragraph::plain("嵌入对象：", run.clone());
    p.inlines.push(Inline::Ole(OleObject {
        id: "_ole_editor_1".into(),
        name: "嵌入式示例.bin".into(),
        prog_id: "Package".into(),
        shape_id: "_x0000_i1025".into(),
        data: ole_bytes.clone(),
        preview_media_id: Some(badge_id),
    }));
    doc.blocks.push(Block::Paragraph(p));

    // ---------- footnote + endnote bodies ----------
    let mut p = Paragraph::plain("脚注引用示例", run.clone());
    p.inlines.push(Inline::Run(Run::new("：真正的脚注正文保存在独立部件中", run.clone())));
    p.inlines.push(Inline::FootnoteReference { id: 2 });
    p.inlines.push(Inline::Run(Run::new("；尾注引用同样保留正文", run.clone())));
    p.inlines.push(Inline::EndnoteReference { id: 2 });
    p.inlines.push(Inline::Run(Run::new("。", run.clone())));
    doc.blocks.push(Block::Paragraph(p));
    doc.footnotes.push(Note { id: 2, blocks: vec![Block::Paragraph(Paragraph::plain("这是脚注正文：`KTxDocumentImporter::ImportFootnoteBody` 对应的语义对象。", run.clone()))] });
    doc.endnotes.push(Note { id: 2, blocks: vec![Block::Paragraph(Paragraph::plain("这是尾注正文：随文档保存并在读回时恢复。", run.clone()))] });

    // ---------- comment ----------
    let mut p = Paragraph::plain("批注锚点示例", run.clone());
    p.inlines.push(Inline::CommentReference { id: 1 });
    p.inlines.push(Inline::Run(Run::new("：请核对上方图表的数据来源。", run.clone())));
    doc.blocks.push(Block::Paragraph(p));
    doc.comments.push(Comment {
        id: 1,
        author: "小码酱".into(),
        initials: "XMJ".into(),
        date: "2026-12-23T00:00:00Z".into(),
        blocks: vec![Block::Paragraph(Paragraph::plain("请核对图表数值与脚注口径。", run.clone()))],
    });

    // ---------- tracked changes ----------
    doc.track_changes = true;
    let mut p = Paragraph::plain("修订示例：", run.clone());
    p.inlines.push(Inline::Change(TrackedChange {
        info: RevisionInfo { id: "101".into(), author: "小码酱".into(), date: "2026-12-23T00:00:00Z".into() },
        kind: ChangeKind::Insertion,
        runs: vec![Run::new("这是新增的文字", run.clone())],
    }));
    p.inlines.push(Inline::Run(Run::new("；", run.clone())));
    let mut deleted = run.clone();
    deleted.strike = true;
    deleted.color = "C00000".into();
    p.inlines.push(Inline::Change(TrackedChange {
        info: RevisionInfo { id: "102".into(), author: "审阅人".into(), date: "2026-12-23T01:00:00Z".into() },
        kind: ChangeKind::Deletion,
        runs: vec![Run::new("这是被删除的文字", deleted)],
    }));
    doc.blocks.push(Block::Paragraph(p));

    // ---------- watermark + columns ----------
    doc.page.columns = 2;
    doc.page.column_space_twips = 480;
    doc.page.column_separator = true;
    doc.page.watermark = Some(Watermark { text: "机密 · 内部资料".into(), color: "C0C0C0".into(), opacity: 0.35, font_size_pt: 48, diagonal: true });
    doc.set_header_text("富对象测试页眉");
    doc.set_footer_text("富对象测试页脚");
    doc
}

#[test]
fn rich_objects_roundtrip_through_real_opc_parts() {
    let doc = rich_document();
    let bytes = write_docx(&doc).unwrap();
    let zip = ZipArchive::read(&bytes).unwrap();
    for part in [
        "word/media/landscape.png", "word/media/w-badge.png", "word/charts/chart1.xml",
        "word/embeddings/oleObject1.bin", "word/footnotes.xml", "word/endnotes.xml",
        "word/comments.xml", "word/header1.xml", "word/_rels/document.xml.rels",
    ] {
        assert!(zip.get(part).is_some(), "missing rich part {part}");
    }
    assert_eq!(zip.get("word/media/landscape.png").unwrap(), LANDSCAPE);
    assert_eq!(zip.get("word/embeddings/oleObject1.bin").unwrap(), b"WPS-WORD-RS-OLE-EMBEDDED-PACKAGE\0\x01\x02\x03\x04payload");
    let ct = String::from_utf8(zip.get("[Content_Types].xml").unwrap().to_vec()).unwrap();
    assert!(ct.contains("drawingml.chart+xml"));
    assert!(ct.contains("footnotes+xml"));
    assert!(ct.contains("comments+xml"));
    assert!(ct.contains("image/png"));
    let chart_xml = String::from_utf8(zip.get("word/charts/chart1.xml").unwrap().to_vec()).unwrap();
    assert!(chart_xml.contains("季度销售额（万元）") && chart_xml.contains("barChart") && chart_xml.contains("Q4"));
    let rels = String::from_utf8(zip.get("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
    assert!(rels.contains("relationships/chart") && rels.contains("relationships/oleObject") && rels.contains("relationships/image") && rels.contains("relationships/footnotes") && rels.contains("relationships/comments"));
    let header = String::from_utf8(zip.get("word/header1.xml").unwrap().to_vec()).unwrap();
    assert!(header.contains("v:textpath") && header.contains("机密 · 内部资料") && header.contains("富对象测试页眉"));

    let back = read_docx(&bytes).unwrap();
    assert_eq!(back.metadata.title, "高级富对象回环测试");
    assert_eq!(back.page.columns, 2);
    assert_eq!(back.page.column_space_twips, 480);
    assert!(back.page.column_separator);
    let wm = back.page.watermark.as_ref().expect("watermark");
    assert_eq!(wm.text, "机密 · 内部资料");
    assert_eq!(wm.color, "C0C0C0");
    assert!((wm.opacity - 0.35).abs() < 0.001, "opacity={}", wm.opacity);
    assert_eq!(wm.font_size_pt, 48);
    assert!(wm.diagonal);
    assert_eq!(back.header.iter().map(|b| b.text()).collect::<Vec<_>>(), vec!["富对象测试页眉"]);
    assert_eq!(back.footer.iter().map(|b| b.text()).collect::<Vec<_>>(), vec!["富对象测试页脚"]);
    assert!(back.track_changes);

    let paras: Vec<&Paragraph> = back.blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect();
    // picture
    let img = paras.iter().flat_map(|p| p.inlines.iter()).find_map(|i| if let Inline::Image(im) = i { Some(im) } else { None }).expect("image");
    assert_eq!(img.name, "Rust 风景图");
    assert_eq!(img.alt, "蓝紫渐变的示例插图");
    assert_eq!((img.width_emu, img.height_emu), (4_267_200, 2_400_300));
    let asset = back.media(&img.media_id).expect("image media present");
    assert_eq!(asset.data, LANDSCAPE);
    assert_eq!(asset.content_type, "image/png");
    assert_eq!(back.media.len(), 2);

    // chart
    let chart = paras.iter().flat_map(|p| p.inlines.iter()).find_map(|i| if let Inline::Chart(c) = i { Some(c) } else { None }).expect("chart");
    assert_eq!(chart.title, "季度销售额（万元）");
    assert_eq!(chart.kind, ChartKind::Column);
    assert_eq!(chart.categories, vec!["Q1", "Q2", "Q3", "Q4"]);
    assert_eq!(chart.series.len(), 2);
    assert_eq!(chart.series[0].name, "2026");
    assert_eq!(chart.series[0].values, vec![12.5, 18.0, 15.5, 22.0]);
    assert_eq!(chart.series[1].values, vec![9.0, 13.5, 16.0, 19.5]);
    assert!(chart.id.ends_with("word/charts/chart1.xml"));

    // OLE
    let ole = paras.iter().flat_map(|p| p.inlines.iter()).find_map(|i| if let Inline::Ole(o) = i { Some(o) } else { None }).expect("ole");
    assert_eq!(ole.name, "嵌入式示例.bin");
    assert_eq!(ole.prog_id, "Package");
    assert_eq!(ole.id, "_ole_editor_1");
    assert_eq!(ole.data, b"WPS-WORD-RS-OLE-EMBEDDED-PACKAGE\0\x01\x02\x03\x04payload");
    assert_eq!(back.media(ole.preview_media_id.as_ref().unwrap()).unwrap().data, BADGE);

    // footnote / endnote reference + bodies
    assert!(paras.iter().flat_map(|p| p.inlines.iter()).any(|i| matches!(i, Inline::FootnoteReference { id: 2 })));
    assert!(paras.iter().flat_map(|p| p.inlines.iter()).any(|i| matches!(i, Inline::EndnoteReference { id: 2 })));
    assert_eq!(back.footnotes.len(), 1);
    assert_eq!(back.footnotes[0].id, 2);
    assert!(back.footnotes[0].blocks[0].text().contains("这是脚注正文"));
    assert_eq!(back.endnotes.len(), 1);
    assert_eq!(back.endnotes[0].id, 2);
    assert!(back.endnotes[0].blocks[0].text().contains("这是尾注正文"));

    // comment reference + body metadata
    assert!(paras.iter().flat_map(|p| p.inlines.iter()).any(|i| matches!(i, Inline::CommentReference { id: 1 })));
    assert_eq!(back.comments.len(), 1);
    let c = &back.comments[0];
    assert_eq!((c.id, c.author.as_str(), c.initials.as_str(), c.date.as_str()), (1, "小码酱", "XMJ", "2026-12-23T00:00:00Z"));
    assert_eq!(c.blocks[0].text(), "请核对图表数值与脚注口径。");

    // tracked changes
    let changes: Vec<&TrackedChange> = paras.iter().flat_map(|p| p.inlines.iter()).filter_map(|i| if let Inline::Change(c) = i { Some(c) } else { None }).collect();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].kind, ChangeKind::Insertion);
    assert_eq!((changes[0].info.id.as_str(), changes[0].info.author.as_str(), changes[0].info.date.as_str()), ("101", "小码酱", "2026-12-23T00:00:00Z"));
    assert_eq!(changes[0].runs[0].text, "这是新增的文字");
    assert_eq!(changes[1].kind, ChangeKind::Deletion);
    assert_eq!(changes[1].info.author, "审阅人");
    assert_eq!(changes[1].runs[0].text, "这是被删除的文字");
    assert!(changes[1].runs[0].format.strike && changes[1].runs[0].format.color == "C00000");

    let st = document_stats(&back);
    assert_eq!((st.images, st.charts, st.ole_objects), (1, 1, 1));
    assert_eq!((st.footnotes, st.endnotes, st.comments, st.revisions), (1, 1, 1, 2));
    assert_eq!(st.columns, 2);
    assert!(st.has_watermark);

    // Second write/read is stable for rich semantics.
    let again = read_docx(&write_docx(&back).unwrap()).unwrap();
    let im2 = again.blocks.iter().flat_map(|b| if let Block::Paragraph(p) = b { p.inlines.iter() } else { [].iter() }).find_map(|i| if let Inline::Image(im) = i { Some(im) } else { None }).unwrap();
    assert_eq!(im2.media_id, img.media_id);
    assert_eq!(again.page.watermark.as_ref().unwrap().text, "机密 · 内部资料");
    assert_eq!(again.footnotes[0].blocks[0].text(), back.footnotes[0].blocks[0].text());
    assert_eq!(again.comments[0].blocks[0].text(), back.comments[0].blocks[0].text());
}

#[test]
fn all_chart_kinds_and_markdown_html_export() {
    for kind in [ChartKind::Bar, ChartKind::Column, ChartKind::Line, ChartKind::Pie, ChartKind::Scatter, ChartKind::Area] {
        let mut doc = Document::new();
        let run = doc.default_run.clone();
        let mut p = Paragraph::plain("", run);
        p.inlines.push(Inline::Chart(Chart {
            id: format!("chart-{kind:?}"),
            title: format!("{kind:?} 图"),
            kind,
            categories: vec!["1".into(), "2".into(), "3".into()],
            series: vec![ChartSeries { name: "S1".into(), values: vec![3.0, 7.5, 5.0] }],
            ..Chart::default()
        }));
        doc.blocks.push(Block::Paragraph(p));
        let back = read_docx(&write_docx(&doc).unwrap()).unwrap();
        let chart = back.blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b { p.inlines.iter().find_map(|i| if let Inline::Chart(c) = i { Some(c) } else { None }) } else { None }).next().unwrap();
        assert_eq!(chart.kind, kind, "chart kind roundtrip");
        assert_eq!(chart.series[0].values, vec![3.0, 7.5, 5.0]);
        assert_eq!(chart.categories, vec!["1", "2", "3"]);
        let html = to_html(&back);
        assert!(html.contains("doc-chart") && html.contains("<svg"));
        let md = to_markdown(&back);
        assert!(md.contains("图表"));
    }
}

#[test]
fn rich_exporters_cover_new_inlines() {
    let doc = rich_document();
    let html = to_html(&doc);
    assert!(html.contains("doc-inline-image") && html.contains("data:image/png;base64,"));
    assert!(html.contains("doc-chart") && html.contains("季度销售额"));
    assert!(html.contains("doc-ole-object") || html.contains("doc-ole-preview"));
    assert!(html.contains("track-insert") && html.contains("track-delete"));
    assert!(html.contains("footnote-ref") && html.contains("comment-ref"));
    let md = to_markdown(&doc);
    assert!(md.contains("![蓝紫渐变的示例插图]"));
    assert!(md.contains("[图表：季度销售额（万元）]"));
    assert!(md.contains("<ins>") && md.contains("<del>"));
    let txt = to_text(&doc);
    assert!(txt.contains("脚注引用示例") && txt.contains("[2]") && txt.contains("修订示例"));
}
