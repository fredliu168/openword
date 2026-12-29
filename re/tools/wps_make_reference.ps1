param([Parameter(Mandatory=$true)][string]$OutPath)
$ErrorActionPreference = 'Stop'
$log = "$OutPath.log"
Remove-Item -LiteralPath $log -ErrorAction SilentlyContinue
function Log([string]$m) { Add-Content -LiteralPath $log -Value ((Get-Date -Format 'HH:mm:ss.fff') + ' ' + $m) -Encoding UTF8 }
$app = $null
try {
    Log 'start'
    $app = New-Object -ComObject KWPS.Application
    Log 'app created'
    try { $app.Visible = $false } catch { Log ('visible: ' + $_.Exception.Message) }
    $doc = $app.Documents.Add()
    Log 'doc added'
    $sel = $app.Selection

    $sel.Style = -63
    $sel.TypeText('WPS Writer 参考样本')
    $sel.TypeParagraph()
    Log 'title typed'
    $sel.Style = -1
    $sel.Font.Bold = $false; $sel.Font.Italic = $false; $sel.Font.Underline = 0; $sel.Font.Color = 0
    $sel.TypeText('普通文本 ')
    $sel.Font.Bold = $true; $sel.TypeText('加粗'); $sel.Font.Bold = $false
    $sel.TypeText(' 与 ')
    $sel.Font.Italic = $true; $sel.TypeText('斜体'); $sel.Font.Italic = $false
    $sel.TypeText(' 以及 ')
    $sel.Font.Underline = 1; $sel.Font.Color = 255; $sel.TypeText('红色下划线')
    $sel.Font.Underline = 0; $sel.Font.Color = 0
    $sel.TypeText('；结束。')
    $sel.TypeParagraph()
    Log 'rich paragraph typed'

    $sel.Style = -2
    $sel.TypeText('一、逆向概览')
    $sel.TypeParagraph()
    Log 'heading1 typed'

    $sel.Style = -1
    $sel.ParagraphFormat.Alignment = 1
    $sel.TypeText('居中对齐的正文：WPS 使用 OOXML 处理 DOCX。')
    $sel.TypeParagraph()
    $sel.ParagraphFormat.Alignment = 0
    Log 'centered typed'

    $sel.Style = -1
    $sel.TypeText('第一项'); $sel.TypeParagraph()
    $doc.Paragraphs.Item($doc.Paragraphs.Count - 1).Range.ListFormat.ApplyBulletDefault()
    $sel.TypeText('第二项'); $sel.TypeParagraph()
    $doc.Paragraphs.Item($doc.Paragraphs.Count - 1).Range.ListFormat.ApplyBulletDefault()
    $sel.Style = -1; $sel.TypeParagraph()
    Log 'bullet list typed'

    $sel.Style = -3
    $sel.TypeText('二、功能清单'); $sel.TypeParagraph()
    $sel.Style = -1
    $sel.TypeText('步骤一'); $sel.TypeParagraph()
    $doc.Paragraphs.Item($doc.Paragraphs.Count - 1).Range.ListFormat.ApplyNumberDefault()
    $sel.TypeText('步骤二'); $sel.TypeParagraph()
    $doc.Paragraphs.Item($doc.Paragraphs.Count - 1).Range.ListFormat.ApplyNumberDefault()
    $sel.Style = -1; $sel.TypeParagraph()
    Log 'numbered list typed'

    $sel.TypeText('书签段落：此处有书签。')
    $doc.Bookmarks.Add('WpsBookmark', $sel.Range) | Out-Null
    $sel.TypeParagraph()
    Log 'bookmark typed'

    $table = $doc.Tables.Add($sel.Range, 2, 3)
    Log 'table added'
    $table.Borders.Enable = $true
    $data = @(
        @('项目', 'WPS 模块', '作用'),
        @('DOCX 导入', 'wpsio.dll', 'KTxDocumentImporter')
    )
    for ($r = 1; $r -le 2; $r++) {
        for ($c = 1; $c -le 3; $c++) {
            $table.Cell($r, $c).Range.Text = $data[$r - 1][$c - 1]
        }
    }
    Log 'table filled'
    $table.Rows.Item(1).Range.Font.Bold = $true
    Log 'table header bold'

    $doc.Sections.Item(1).Headers.Item(1).Range.Text = 'WPS 参考样本页眉'
    Log 'header set'
    $doc.Sections.Item(1).Footers.Item(1).Range.Text = '页脚：仅用于互操作测试'
    Log 'footer set'
    $doc.SaveAs2($OutPath, 16)
    Log 'saved'
    $doc.Close($false)
    Log 'closed doc'
}
catch {
    Log ('ERROR: ' + $_.Exception.Message)
    if ($doc) { try { $doc.Close($false) } catch {} }
    throw
}
finally {
    if ($app) { try { $app.Quit() } catch {} }
    Log 'quit'
}
