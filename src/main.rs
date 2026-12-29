use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::process::ExitCode;

use wps_word::edit::document_stats;
use wps_word::error::{Error, Result};
use wps_word::import::{from_markdown, from_plain_text};
use wps_word::model::*;
use wps_word::*;

const USAGE: &str = r#"wps-word 0.3.0 — Rust 重写的核心 Word / WPS Writer 文档引擎 + Writer 风格 GUI（含高级富对象模型）

用法:
  wps-word gui [--port 8765] [--no-open]    启动 Writer 风格桌面 GUI（本机 HTTP + Edge 应用窗口）
  wps-word help
  wps-word new <out.docx> [--title T] [--author A] [--subject S] [--keywords K]
                           [--header H] [--footer F] [--text P]...
  wps-word info <in.docx> [--json]
  wps-word json <in.docx> [out.json]
  wps-word build <model.json> <out.docx>
  wps-word convert <in> <out> [--from docx|txt|md|json] [--to docx|txt|md|html|json]
  wps-word append <in.docx> <out.docx> <text> [--style STYLE]
  wps-word heading <in.docx> <out.docx> <level 1-6> <text>
  wps-word list <in.docx> <out.docx> <bullet|decimal|lowerLetter|upperLetter|lowerRoman|upperRoman|chineseCounting> <level 0-8> <text>
  wps-word replace <in.docx> <out.docx> --find OLD --replace NEW
  wps-word set-text <in.docx> <out.docx> <block_index> <new text>
  wps-word style <in.docx> <out.docx> <block_index> <style_id>
  wps-word align <in.docx> <out.docx> <block_index> <left|center|right|justify>
  wps-word table <in.docx> <out.docx> "a|b;c|d" [--header]
  wps-word set-header <in.docx> <out.docx> <text...>
  wps-word set-footer <in.docx> <out.docx> <text...>
  wps-word version

输入格式按扩展名识别（docx / txt / md / json）；输出格式按扩展名或 --to 识别。
txt、md 为工程内附带的轻量导入器；Markdown 行内强调语法按字面保留。
"#;

struct Opts {
    pos: Vec<String>,
    values: HashMap<String, String>,
    multi: HashMap<String, Vec<String>>,
    flags: HashSet<String>,
}

fn parse_opts(args: &[String], value_names: &[&str], multi_names: &[&str], flag_names: &[&str]) -> Result<Opts> {
    let mut o = Opts { pos: Vec::new(), values: HashMap::new(), multi: HashMap::new(), flags: HashSet::new() };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(rest) = a.strip_prefix("--") {
            let (name, inline) = match rest.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (rest, None),
            };
            if flag_names.contains(&name) {
                o.flags.insert(name.to_string());
            } else if value_names.contains(&name) || multi_names.contains(&name) {
                let val = if let Some(v) = inline {
                    v
                } else {
                    i += 1;
                    args.get(i).cloned().ok_or_else(|| Error::Invalid(format!("option --{name} needs a value")))?
                };
                if multi_names.contains(&name) {
                    o.multi.entry(name.to_string()).or_default().push(val);
                } else {
                    o.values.insert(name.to_string(), val);
                }
            } else {
                return Err(Error::Invalid(format!("unknown option --{name}")));
            }
        } else {
            o.pos.push(a.clone());
        }
        i += 1;
    }
    Ok(o)
}

fn need_pos<'a>(o: &'a Opts, n: usize, usage: &str) -> Result<&'a str> {
    o.pos.get(n).map(String::as_str).ok_or_else(|| Error::Invalid(format!("missing argument; usage: {usage}")))
}

fn read_text_file(path: &str) -> Result<String> {
    let bytes = std::fs::read(path)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

fn load_model(path: &str) -> Result<Document> {
    let text = read_text_file(path)?;
    serde_json::from_str::<Document>(&text).map_err(Error::Json)
}

fn infer_format(path: &str) -> String {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "htm" | "html" => "html".into(),
        "markdown" => "md".into(),
        "docx" => "docx".into(),
        other => other.into(),
    }
}

fn load_any(path: &str, from: Option<&str>) -> Result<Document> {
    let fmt = from.map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| infer_format(path));
    match fmt.as_str() {
        "docx" => read_file(path),
        "txt" | "text" => Ok(from_plain_text(&read_text_file(path)?)),
        "md" | "markdown" => Ok(from_markdown(&read_text_file(path)?)),
        "json" => load_model(path),
        other => Err(Error::Invalid(format!("unsupported input format: {other}"))),
    }
}

fn save_any(path: &str, to: Option<&str>, doc: &Document) -> Result<()> {
    let fmt = to.map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| infer_format(path));
    match fmt.as_str() {
        "docx" => write_file(path, doc),
        "txt" | "text" => Ok(std::fs::write(path, to_text(doc))?),
        "md" | "markdown" => Ok(std::fs::write(path, to_markdown(doc))?),
        "html" | "htm" => Ok(std::fs::write(path, to_html(doc))?),
        "json" => Ok(std::fs::write(path, serde_json::to_string_pretty(doc)? + "\n")?),
        other => Err(Error::Invalid(format!("unsupported output format: {other}"))),
    }
}

fn fields_join(o: &Opts, from: usize) -> String {
    o.pos[from.min(o.pos.len())..].join(" ")
}

fn cmd_new(args: &[String]) -> Result<()> {
    let o = parse_opts(args, &["title", "author", "subject", "keywords", "header", "footer"], &["text"], &[])?;
    let out = need_pos(&o, 0, "wps-word new <out.docx> ...")?;
    let mut doc = Document::new();
    if let Some(v) = o.values.get("title") {
        doc.metadata.title = v.clone();
    }
    if let Some(v) = o.values.get("author") {
        doc.metadata.creator = v.clone();
        doc.metadata.last_modified_by = v.clone();
    }
    if let Some(v) = o.values.get("subject") {
        doc.metadata.subject = v.clone();
    }
    if let Some(v) = o.values.get("keywords") {
        doc.metadata.keywords = v.clone();
    }
    if let Some(v) = o.values.get("header") {
        doc.set_header_text(v);
    }
    if let Some(v) = o.values.get("footer") {
        doc.set_footer_text(v);
    }
    if let Some(title) = o.values.get("title") {
        if !title.is_empty() {
            doc.push_paragraph(title, Some("Title")).map_err(Error::Invalid)?;
        }
    }
    if let Some(texts) = o.multi.get("text") {
        for t in texts {
            doc.push_paragraph(t, None).map_err(Error::Invalid)?;
        }
    }
    if doc.blocks.is_empty() {
        doc.push_paragraph("", None).map_err(Error::Invalid)?;
    }
    write_file(out, &doc)?;
    println!("已生成 {out}：{} 个段落，{} 字", doc.blocks.len(), document_stats(&doc).words);
    Ok(())
}

fn cmd_info(args: &[String]) -> Result<()> {
    let o = parse_opts(args, &[], &[], &["json"])?;
    let path = need_pos(&o, 0, "wps-word info <in.docx> [--json]")?;
    let doc = read_file(path)?;
    let stats = document_stats(&doc);
    if o.flags.contains("json") {
        let v = serde_json::json!({
            "file": path,
            "metadata": doc.metadata,
            "page": doc.page,
            "stats": stats,
            "blocks": doc.blocks.len(),
            "has_header": !doc.header.is_empty(),
            "has_footer": !doc.footer.is_empty(),
            "styles": doc.styles.styles.iter().map(|s| serde_json::json!({"id": s.id, "name": s.name, "type": s.kind})).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!("文件: {path}");
        println!("标题: {}", if doc.metadata.title.is_empty() { "(未命名)" } else { &doc.metadata.title });
        println!("作者: {}", if doc.metadata.creator.is_empty() { "(未知)" } else { &doc.metadata.creator });
        println!("页面: {} x {} twips{}", doc.page.width_twips, doc.page.height_twips, if doc.page.landscape { " (横向)" } else { "" });
        println!("统计: {} 段落, {} 表格, {} 标题, {} 列表项, {} 超链接", stats.paragraphs, stats.tables, stats.headings, stats.list_items, stats.hyperlinks);
        println!("字数: {} 词, {} 字符(不含空白), {} 字符(含空白)", stats.words, stats.characters, stats.characters_with_spaces);
        println!("页眉: {}, 页脚: {}", if doc.header.is_empty() { "无" } else { "有" }, if doc.footer.is_empty() { "无" } else { "有" });
        println!("样式表: {} 条", doc.styles.styles.len());
        println!("富对象: 图片 {} · 图表 {} · OLE {} · 脚注 {} · 尾注 {} · 批注 {} · 修订 {} · 分栏 {} · 水印 {}",
            stats.images, stats.charts, stats.ole_objects, stats.footnotes, stats.endnotes, stats.comments, stats.revisions,
            stats.columns, if stats.has_watermark { "有" } else { "无" });
    }
    Ok(())
}

fn cmd_convert(args: &[String]) -> Result<()> {
    let o = parse_opts(args, &["from", "to"], &[], &[])?;
    let input = need_pos(&o, 0, "wps-word convert <in> <out>")?;
    let output = need_pos(&o, 1, "wps-word convert <in> <out>")?;
    let doc = load_any(input, o.values.get("from").map(String::as_str))?;
    save_any(output, o.values.get("to").map(String::as_str), &doc)?;
    println!("{input} -> {output}");
    Ok(())
}

fn cmd_build(args: &[String]) -> Result<()> {
    let o = parse_opts(args, &[], &[], &[])?;
    let input = need_pos(&o, 0, "wps-word build <model.json> <out.docx>")?;
    let output = need_pos(&o, 1, "wps-word build <model.json> <out.docx>")?;
    let doc = load_model(input)?;
    write_file(output, &doc)?;
    println!("已从 {input} 构建 {output}");
    Ok(())
}

fn cmd_edit_inout(args: &[String], value_names: &[&str], flag_names: &[&str], usage: &str) -> Result<(Opts, String, String, Document)> {
    let o = parse_opts(args, value_names, &[], flag_names)?;
    let input = need_pos(&o, 0, usage)?.to_string();
    let output = need_pos(&o, 1, usage)?.to_string();
    let doc = read_file(&input)?;
    Ok((o, input, output, doc))
}

fn cmd_replace(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &["find", "replace"], &[], "wps-word replace <in> <out> --find OLD --replace NEW")?;
    let find = o.values.get("find").ok_or_else(|| Error::Invalid("missing --find".into()))?;
    let repl = o.values.get("replace").map(String::as_str).unwrap_or("");
    let n = doc.replace_text(find, repl);
    write_file(&output, &doc)?;
    println!("替换 {n} 处 -> {output}");
    Ok(())
}

fn cmd_append(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &["style"], &[], "wps-word append <in> <out> <text> [--style STYLE]")?;
    let text = fields_join(&o, 2);
    let style = o.values.get("style").map(String::as_str);
    doc.push_paragraph(&text, style).map_err(Error::Invalid)?;
    write_file(&output, &doc)?;
    println!("已追加段落到 {output}");
    Ok(())
}

fn cmd_heading(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &[], &[], "wps-word heading <in> <out> <level> <text>")?;
    let level: u8 = need_pos(&o, 2, "wps-word heading <in> <out> <level> <text>")?.parse().map_err(|_| Error::Invalid("heading level must be 1..6".into()))?;
    let text = fields_join(&o, 3);
    doc.push_heading(&text, level).map_err(Error::Invalid)?;
    write_file(&output, &doc)?;
    println!("已追加 {level} 级标题到 {output}");
    Ok(())
}

fn cmd_list(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &[], &[], "wps-word list <in> <out> <kind> <level> <text>")?;
    let kind_s = need_pos(&o, 2, "wps-word list <in> <out> <kind> <level> <text>")?;
    let kind = match kind_s.to_ascii_lowercase().as_str() {
        "bullet" => ListKind::Bullet,
        "decimal" => ListKind::Decimal,
        "lowerletter" => ListKind::LowerLetter,
        "upperletter" => ListKind::UpperLetter,
        "lowerroman" => ListKind::LowerRoman,
        "upperroman" => ListKind::UpperRoman,
        "chinesecounting" | "chinese" => ListKind::ChineseCounting,
        _ => return Err(Error::Invalid(format!("unknown list kind: {kind_s}"))),
    };
    let level: u8 = need_pos(&o, 3, "wps-word list <in> <out> <kind> <level> <text>")?.parse().map_err(|_| Error::Invalid("level must be 0..8".into()))?;
    let text = fields_join(&o, 4);
    doc.push_list_item(&text, kind, level).map_err(Error::Invalid)?;
    write_file(&output, &doc)?;
    println!("已追加列表项到 {output}");
    Ok(())
}

fn cmd_set_text(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &[], &[], "wps-word set-text <in> <out> <block_index> <new text>")?;
    let idx: usize = need_pos(&o, 2, "wps-word set-text <in> <out> <block_index> <new text>")?.parse().map_err(|_| Error::Invalid("bad block index".into()))?;
    let text = fields_join(&o, 3);
    doc.set_block_text(idx, &text).map_err(Error::Invalid)?;
    write_file(&output, &doc)?;
    println!("已更新块 {idx} -> {output}");
    Ok(())
}

fn cmd_style(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &[], &[], "wps-word style <in> <out> <block_index> <style_id>")?;
    let idx: usize = need_pos(&o, 2, "wps-word style <in> <out> <block_index> <style_id>")?.parse().map_err(|_| Error::Invalid("bad block index".into()))?;
    let style = need_pos(&o, 3, "wps-word style <in> <out> <block_index> <style_id>")?;
    doc.apply_paragraph_style(idx, style).map_err(Error::Invalid)?;
    write_file(&output, &doc)?;
    println!("已将块 {idx} 应用样式 {style} -> {output}");
    Ok(())
}

fn cmd_align(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &[], &[], "wps-word align <in> <out> <block_index> <left|center|right|justify>")?;
    let idx: usize = need_pos(&o, 2, "wps-word align <in> <out> <block_index> <alignment>")?.parse().map_err(|_| Error::Invalid("bad block index".into()))?;
    let a = need_pos(&o, 3, "wps-word align <in> <out> <block_index> <alignment>")?;
    let alignment = match a.to_ascii_lowercase().as_str() {
        "left" => Alignment::Left,
        "center" => Alignment::Center,
        "right" => Alignment::Right,
        "justify" => Alignment::Justify,
        _ => return Err(Error::Invalid(format!("unknown alignment: {a}"))),
    };
    doc.set_alignment(idx, alignment).map_err(Error::Invalid)?;
    write_file(&output, &doc)?;
    println!("已设置块 {idx} 对齐方式 {a} -> {output}");
    Ok(())
}

fn cmd_table(args: &[String]) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &[], &["header"], "wps-word table <in> <out> \"a|b;c|d\" [--header]")?;
    let data = need_pos(&o, 2, "wps-word table <in> <out> \"a|b;c|d\" [--header]")?;
    let rows: Vec<Vec<String>> = data
        .split(';')
        .filter(|r| !r.is_empty())
        .map(|r| r.split('|').map(|c| c.trim().to_string()).collect())
        .collect();
    if rows.is_empty() {
        return Err(Error::Invalid("table data is empty".into()));
    }
    doc.push_table(&rows, o.flags.contains("header"));
    write_file(&output, &doc)?;
    println!("已追加 {} 行表格到 {output}", rows.len());
    Ok(())
}

fn cmd_set_hf(args: &[String], header: bool) -> Result<()> {
    let (o, _i, output, mut doc) = cmd_edit_inout(args, &[], &[], "wps-word set-header|set-footer <in> <out> <text...>")?;
    let text = fields_join(&o, 2);
    if header {
        doc.set_header_text(&text);
    } else {
        doc.set_footer_text(&text);
    }
    write_file(&output, &doc)?;
    println!("已更新{} -> {output}", if header { "页眉" } else { "页脚" });
    Ok(())
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        print!("{USAGE}");
        return Ok(());
    };
    let rest = &args[1..];
    match cmd.as_str() {
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("wps-word-rs {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "gui" => {
            let o = parse_opts(rest, &["port"], &[], &["no-open", "help"])?;
            if o.flags.contains("help") {
                println!("用法: wps-word gui [--port 8765] [--no-open]\n  --port N    首选监听端口（被占用时自动尝试后续 19 个端口；0 表示随机端口）\n  --no-open   只启动本地服务，不打开 Edge 应用窗口");
                return Ok(());
            }
            let port: u16 = match o.values.get("port") {
                Some(s) => s.parse().map_err(|_| Error::Invalid("invalid --port".into()))?,
                None => 8765,
            };
            wps_word::server::run_gui(port, !o.flags.contains("no-open"))
        }
        "new" => cmd_new(rest),
        "info" => cmd_info(rest),
        "json" => {
            let o = parse_opts(rest, &[], &[], &[])?;
            let input = need_pos(&o, 0, "wps-word json <in.docx> [out.json]")?;
            let doc = read_file(input)?;
            let s = serde_json::to_string_pretty(&doc)? + "\n";
            if let Some(out) = o.pos.get(1) {
                std::fs::write(out, s)?;
                println!("模型 JSON -> {out}");
            } else {
                std::io::stdout().write_all(s.as_bytes())?;
            }
            Ok(())
        }
        "build" => cmd_build(rest),
        "convert" => cmd_convert(rest),
        "append" => cmd_append(rest),
        "heading" => cmd_heading(rest),
        "list" => cmd_list(rest),
        "replace" => cmd_replace(rest),
        "set-text" => cmd_set_text(rest),
        "style" => cmd_style(rest),
        "align" => cmd_align(rest),
        "table" => cmd_table(rest),
        "set-header" => cmd_set_hf(rest, true),
        "set-footer" => cmd_set_hf(rest, false),
        other => Err(Error::Invalid(format!("unknown command {other}; run `wps-word help`"))),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
