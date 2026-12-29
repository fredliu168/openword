# Validates a DOCX by opening it read-only in the installed WPS Writer via COM.
# Usage: powershell -File re\tools\wps_validate_output.ps1 -Path <docx> [-Pdf <pdf>]
param([Parameter(Mandatory=$true)][string]$Path, [string]$Pdf = '')
$ErrorActionPreference = 'Stop'
$app = $null
$doc = $null
try {
    $app = New-Object -ComObject KWPS.Application
    try { $app.Visible = $false } catch {}
    $doc = $app.Documents.Open($Path, $false, $true)
    Write-Output "wps.com version=$($app.Version) name=$($app.Name)"
    Write-Output "document=$Path"
    Write-Output "paragraphs=$($doc.Paragraphs.Count) tables=$($doc.Tables.Count) hyperlinks=$($doc.Hyperlinks.Count) words=$($doc.Words.Count)"
    if ($doc.Tables.Count -gt 0) {
        $t = $doc.Tables.Item(1)
        Write-Output "table1 rows=$($t.Rows.Count) columns=$($t.Columns.Count)"
        $vals = @()
        for ($r = 1; $r -le [Math]::Min(2, $t.Rows.Count); $r++) {
            for ($c = 1; $c -le [Math]::Min(3, $t.Columns.Count); $c++) {
                try { $vals += ($t.Cell($r, $c).Range.Text.Trim()) } catch {}
            }
        }
        Write-Output ("table1.sample=" + ($vals -join ' | '))
    }
    Write-Output ("header=" + $doc.Sections.Item(1).Headers.Item(1).Range.Text.Trim())
    Write-Output ("footer=" + $doc.Sections.Item(1).Footers.Item(1).Range.Text.Trim())
    for ($i = 1; $i -le [Math]::Min(8, $doc.Paragraphs.Count); $i++) {
        $txt = $doc.Paragraphs.Item($i).Range.Text.Trim()
        if ($txt.Length -gt 80) { $txt = $txt.Substring(0, 80) + '...' }
        Write-Output ("p{0} style={1} text={2}" -f $i, $doc.Paragraphs.Item($i).Style.NameLocal, $txt)
    }
    if ($Pdf) {
        $doc.ExportAsFixedFormat($Pdf, 17)
        Write-Output ("pdf={0} bytes={1}" -f $Pdf, (Get-Item -LiteralPath $Pdf).Length)
    }
    $doc.Close($false)
    $doc = $null
    Write-Output 'status=ok'
}
catch {
    Write-Output ("error=" + $_.Exception.Message)
    throw
}
finally {
    if ($doc) { try { $doc.Close($false) } catch {} }
    if ($app) { try { $app.Quit() } catch {} }
}
