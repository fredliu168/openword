# Read-only probe of rich object counts recognized by the installed WPS Writer COM API.
param([Parameter(Mandatory=$true)][string]$Path)
$ErrorActionPreference = 'Stop'
$app = $null
$doc = $null
try {
    $app = New-Object -ComObject KWPS.Application
    try { $app.Visible = $false } catch {}
    $doc = $app.Documents.Open($Path, $false, $true)
    Write-Output "document=$Path"
    $exprs = @(
        '$doc.Paragraphs.Count',
        '$doc.InlineShapes.Count',
        '$doc.Comments.Count',
        '$doc.Revisions.Count',
        '$doc.Footnotes.Count',
        '$doc.Endnotes.Count',
        '$doc.Sections.Item(1).PageSetup.TextColumns.Count',
        '$doc.Sections.Item(1).Headers.Item(1).Shapes.Count'
    )
    $names = @('paragraphs','inline_shapes','comments','revisions','footnotes','endnotes','text_columns','header_shapes')
    for ($i = 0; $i -lt $exprs.Count; $i++) {
        try { $v = Invoke-Expression $exprs[$i]; Write-Output ("{0}={1}" -f $names[$i], $v) }
        catch { Write-Output ("{0}=unavailable" -f $names[$i]) }
    }
    $doc.Close($false); $doc = $null
    Write-Output 'status=ok'
} finally {
    if ($doc) { try { $doc.Close($false) } catch {} }
    if ($app) { try { $app.Quit() } catch {} }
}
