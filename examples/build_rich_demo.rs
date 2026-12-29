//! Builds samples/rich_features.docx demonstrating the extended rich-object model.
use wps_word::model::*;
use wps_word::{to_html, to_markdown, to_text, write_docx};

const LANDSCAPE: &[u8] = include_bytes!("../samples/assets/landscape.png");
const BADGE: &[u8] = include_bytes!("../samples/assets/w-badge.png");

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut doc = Document::new();
    doc.metadata.title = "高级富对象演示".into();
    doc.metadata.subject = "图片 / 图表 / OLE / 批注 / 修订 / 脚注 / 水印 / 分栏".into();
    doc.metadata.creator = "小码酱".into();
    doc.metadata.last_modified_by = "小码酱".into();
    let run = doc.default_run.clone();
    doc.push_paragraph("高级富对象演示", Some("Title"))?;
    doc.push_paragraph("图片、图表、OLE、批注、修订、脚注正文、水印与分栏现已全部进入 Rust 文档模型与 OPC 读写链路。", Some("Subtitle"))?;

    doc.push_heading("1. 图片与 OLE 嵌入对象", 1)?;
    let pic_id = doc.add_media("landscape.png", "image/png", LANDSCAPE.to_vec());
    let badge_id = doc.add_media("w-badge.png", "image/png", BADGE.to_vec());
    let mut p = Paragraph::plain("由 Rust 引擎写入 word/media 的示例图片：", run.clone());
    p.inlines.push(Inline::Image(Image { media_id: pic_id, name: "Rust 风景图".into(), alt: "蓝紫渐变插图".into(), width_emu: 4_267_200, height_emu: 2_400_300 }));
    doc.blocks.push(Block::Paragraph(p));
    let mut p = Paragraph::plain("OLE 预览与嵌入二进制：", run.clone());
    p.inlines.push(Inline::Ole(OleObject {
        id: "_ole_demo_1".into(),
        name: "演示嵌入包.bin".into(),
        prog_id: "Package".into(),
        shape_id: "_x0000_i1025".into(),
        data: b"WPS-WORD-RS-OLE-DEMO-PACKAGE\0payload-2026".to_vec(),
        preview_media_id: Some(badge_id),
    }));
    doc.blocks.push(Block::Paragraph(p));

    doc.push_heading("2. 结构化图表", 1)?;
    let mut p = Paragraph::plain("柱形图：", run.clone());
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
    let mut p = Paragraph::plain("折线图与饼图：", run.clone());
    p.inlines.push(Inline::Chart(Chart { id: "trend".into(), title: "访问趋势".into(), kind: ChartKind::Line, categories: vec!["周一".into(), "周二".into(), "周三".into(), "周四".into(), "周五".into()], series: vec![ChartSeries { name: "访问量".into(), values: vec![120.0, 180.0, 150.0, 260.0, 310.0] }], ..Chart::default() }));
    doc.blocks.push(Block::Paragraph(p));
    let mut p = Paragraph::plain("", run.clone());
    p.inlines.push(Inline::Chart(Chart { id: "share".into(), title: "市场份额".into(), kind: ChartKind::Pie, categories: vec!["Writer".into(), "Spreadsheets".into(), "Presentation".into(), "其他".into()], series: vec![ChartSeries { name: "份额".into(), values: vec![46.0, 28.0, 18.0, 8.0] }], ..Chart::default() }));
    doc.blocks.push(Block::Paragraph(p));

    doc.push_heading("3. 批注、修订、脚注与尾注正文", 1)?;
    let mut p = Paragraph::plain("这段文字带有批注锚点", run.clone());
    p.inlines.push(Inline::CommentReference { id: 1 });
    p.inlines.push(Inline::Run(Run::new("：批注正文与作者信息保存在 word/comments.xml。", run.clone())));
    doc.blocks.push(Block::Paragraph(p));
    doc.comments.push(Comment { id: 1, author: "小码酱".into(), initials: "XMJ".into(), date: "2026-12-23T00:00:00Z".into(), blocks: vec![Block::Paragraph(Paragraph::plain("请核对图表数据来源与脚注口径。", run.clone()))] });
    let mut p = Paragraph::plain("修订示例：", run.clone());
    p.inlines.push(Inline::Change(TrackedChange { info: RevisionInfo { id: "101".into(), author: "小码酱".into(), date: "2026-12-23T00:00:00Z".into() }, kind: ChangeKind::Insertion, runs: vec![Run::new("新增：模型已包含图片与图表", run.clone())] }));
    p.inlines.push(Inline::Run(Run::new("；", run.clone())));
    let mut deleted = run.clone();
    deleted.strike = true;
    deleted.color = "C00000".into();
    p.inlines.push(Inline::Change(TrackedChange { info: RevisionInfo { id: "102".into(), author: "审阅人".into(), date: "2026-12-23T01:00:00Z".into() }, kind: ChangeKind::Deletion, runs: vec![Run::new("删除：旧版模型仅保存纯文本", deleted)] }));
    doc.blocks.push(Block::Paragraph(p));
    doc.track_changes = true;
    let mut p = Paragraph::plain("脚注引用", run.clone());
    p.inlines.push(Inline::FootnoteReference { id: 2 });
    p.inlines.push(Inline::Run(Run::new("、尾注引用", run.clone())));
    p.inlines.push(Inline::EndnoteReference { id: 2 });
    p.inlines.push(Inline::Run(Run::new("：正文保存在独立 OPC 部件，而非仅保留上标数字。", run.clone())));
    doc.blocks.push(Block::Paragraph(p));
    doc.footnotes.push(Note { id: 2, blocks: vec![Block::Paragraph(Paragraph::plain("脚注正文：对应 word/footnotes.xml，含真正的段落与字符格式。", run.clone()))] });
    doc.endnotes.push(Note { id: 2, blocks: vec![Block::Paragraph(Paragraph::plain("尾注正文：对应 word/endnotes.xml，可随文档继续编辑。", run.clone()))] });

    doc.push_heading("4. 水印与分栏", 1)?;
    doc.push_paragraph("本节设置为两栏、栏间距 24pt、带分隔线；文本水印写入默认页眉的 VML textpath，并在界面中实时叠加显示。", None)?;
    doc.push_paragraph("第二段用于观察双栏排版：在纸张画布上文字应自动分成两列，右侧栏顶部与本段对应。", None)?;
    doc.page.columns = 2;
    doc.page.column_space_twips = 480;
    doc.page.column_separator = true;
    doc.page.watermark = Some(Watermark { text: "机密 · 内部资料".into(), color: "C0C0C0".into(), opacity: 0.35, font_size_pt: 48, diagonal: true });
    doc.set_header_text("高级富对象演示 · 页眉");
    doc.set_footer_text("wps-word-rs · 富对象模型演示");

    std::fs::create_dir_all("samples")?;
    let bytes = write_docx(&doc)?;
    std::fs::write("samples/rich_features.docx", &bytes)?;
    std::fs::write("samples/rich_features.html", to_html(&doc))?;
    std::fs::write("samples/rich_features.md", to_markdown(&doc))?;
    std::fs::write("samples/rich_features.txt", to_text(&doc))?;
    println!("wrote samples/rich_features.docx ({} bytes)", bytes.len());
    Ok(())
}
