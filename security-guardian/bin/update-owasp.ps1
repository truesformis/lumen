<#
Security Guardian - check whether the OWASP knowledge base digests are outdated.
Compares the stored upstream commit and per-file SHA-256 with the current OWASP
CheatSheetSeries master branch. Read-only: it never edits the digests.
Exit codes: 0 = up to date, 1 = changed upstream, 2 = error.
#>
param()

$ErrorActionPreference = 'Stop'
try { [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.SecurityProtocolType]::Tls12 } catch { }

$toolkit = Split-Path -Parent $PSScriptRoot
$owaspDir = Join-Path $toolkit 'owasp'
$sourcesPath = Join-Path $owaspDir 'sources.json'
if (-not (Test-Path -LiteralPath $sourcesPath)) {
    $owaspDir = Join-Path $PSScriptRoot 'owasp'
    $sourcesPath = Join-Path $owaspDir 'sources.json'
}
if (-not (Test-Path -LiteralPath $sourcesPath)) {
    [Console]::Error.WriteLine('Security Guardian: sources.json not found. Run install.ps1 first.')
    exit 2
}

function Get-Sha256Hex {
    param([byte[]]$Bytes)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { return ([System.BitConverter]::ToString($sha.ComputeHash($Bytes)).Replace('-', '').ToLowerInvariant()) }
    finally { $sha.Dispose() }
}

function Get-Bytes {
    param([string]$Url)
    $wc = New-Object System.Net.WebClient
    try {
        $wc.Headers.Add('User-Agent', 'Security-Guardian/1.0')
        return $wc.DownloadData($Url)
    } finally { $wc.Dispose() }
}

$sources = [System.IO.File]::ReadAllText($sourcesPath, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
$storedCommit = [string]$sources.upstream_commit
$latestCommit = ''
try {
    $apiBytes = Get-Bytes 'https://api.github.com/repos/OWASP/CheatSheetSeries/commits/master'
    $apiText = [System.Text.Encoding]::UTF8.GetString($apiBytes)
    $apiJson = $apiText | ConvertFrom-Json
    $latestCommit = [string]$apiJson.sha
} catch {
    $latestCommit = $storedCommit
    Write-Output ('Warning: cannot read the latest upstream commit (' + $_.Exception.Message + '). Checking files at the stored commit.')
}

Write-Output ('OWASP CheatSheetSeries stored commit: ' + $storedCommit)
Write-Output ('OWASP CheatSheetSeries latest commit: ' + $latestCommit)
$base = 'https://raw.githubusercontent.com/OWASP/CheatSheetSeries/' + $(if ($latestCommit) { $latestCommit } else { $storedCommit }) + '/cheatsheets/'
$changed = 0; $same = 0; $failed = 0
foreach ($p in $sources.topics.PSObject.Properties) {
    $topic = $p.Name
    $info = $p.Value
    $file = [string]$info.file
    $expected = [string]$info.sha256
    try {
        $bytes = Get-Bytes ($base + $file)
        $actual = Get-Sha256Hex $bytes
        if ($actual -eq $expected) {
            $same++
            Write-Output ('OK      ' + $topic)
        } else {
            $changed++
            Write-Output ('CHANGED ' + $topic + ' (' + $file + ')')
        }
    } catch {
        $failed++
        Write-Output ('ERROR   ' + $topic + ': ' + $_.Exception.Message)
    }
}
Write-Output ''
Write-Output ('Result: ' + $same + ' unchanged, ' + $changed + ' changed, ' + $failed + ' failed.')
if ($changed -gt 0 -or $latestCommit -ne $storedCommit) {
    Write-Output 'Action: review the changed official cheat sheets and update the digest and sources.json. Do not copy the whole site.'
    exit 1
}
if ($failed -gt 0) { exit 2 }
Write-Output 'Knowledge base is up to date with the checked upstream commit.'
exit 0
