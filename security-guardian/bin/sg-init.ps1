<#
Security Guardian - initialize a repository.
Copies the scanner, project config, exceptions file, project skills and the mandatory
AGENTS.md security section. It never overwrites existing files unless -Force is given.
#>
param(
    [string]$RepoPath = '',
    [switch]$Force,
    [switch]$NoSkills,
    [switch]$NoAgents
)

$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($RepoPath)) { $RepoPath = (Get-Location).Path }
$repo = [System.IO.Path]::GetFullPath($RepoPath)
if (-not (Test-Path -LiteralPath $repo -PathType Container)) { throw "Repository path not found: $repo" }

$toolkit = Split-Path -Parent $PSScriptRoot
if (-not (Test-Path -LiteralPath (Join-Path $toolkit 'skills'))) {
    $candidate = Join-Path $env:USERPROFILE '.security-guardian'
    if (Test-Path -LiteralPath (Join-Path $candidate 'skills')) { $toolkit = $candidate }
    else { throw "Security Guardian toolkit not found next to $PSScriptRoot and not in $candidate" }
}

function Copy-IfMissing {
    param([string]$From, [string]$To, [bool]$Overwrite = $false)
    if (-not (Test-Path -LiteralPath $From)) { return 'missing-source' }
    $destDir = Split-Path -Parent $To
    if ($destDir -and -not (Test-Path -LiteralPath $destDir)) { New-Item -ItemType Directory -Path $destDir -Force | Out-Null }
    if ((Test-Path -LiteralPath $To) -and (-not $Overwrite)) { return 'kept' }
    Copy-Item -LiteralPath $From -Destination $To -Force
    return 'copied'
}

$utf8 = New-Object System.Text.UTF8Encoding($false)
$results = New-Object System.Collections.ArrayList

# 1. Scanner + local Semgrep rules
[void]$results.Add('scripts/security/security-check.ps1: ' + (Copy-IfMissing (Join-Path $toolkit 'bin\security-check.ps1') (Join-Path $repo 'scripts\security\security-check.ps1') ([bool]$Force)))
[void]$results.Add('scripts/security/rules/semgrep-rules.yml: ' + (Copy-IfMissing (Join-Path $toolkit 'rules\semgrep-rules.yml') (Join-Path $repo 'scripts\security\rules\semgrep-rules.yml') ([bool]$Force)))

# 2. Config and exceptions
$sgDir = Join-Path $repo '.security-guardian'
if (-not (Test-Path -LiteralPath $sgDir)) { New-Item -ItemType Directory -Path $sgDir -Force | Out-Null }
$cfgDest = Join-Path $sgDir 'config.json'
if ((Test-Path -LiteralPath $cfgDest) -and (-not $Force)) { [void]$results.Add('.security-guardian/config.json: kept') }
else {
    $cfgSrc = Join-Path $toolkit 'templates\config.default.json'
    $cfgText = [System.IO.File]::ReadAllText($cfgSrc, [System.Text.Encoding]::UTF8)
    $projName = Split-Path -Leaf $repo
    $cfgObj = $cfgText | ConvertFrom-Json
    $cfgObj | Add-Member -NotePropertyName project -NotePropertyValue $projName -Force
    [System.IO.File]::WriteAllText($cfgDest, ($cfgObj | ConvertTo-Json -Depth 10), $utf8)
    [void]$results.Add('.security-guardian/config.json: copied')
}
$exDest = Join-Path $sgDir 'exceptions.json'
if ((Test-Path -LiteralPath $exDest) -and (-not $Force)) { [void]$results.Add('.security-guardian/exceptions.json: kept') }
else {
    Copy-Item -LiteralPath (Join-Path $toolkit 'templates\exceptions.example.json') -Destination $exDest -Force
    [void]$results.Add('.security-guardian/exceptions.json: copied (empty)')
}

# 3. Project skills
if (-not $NoSkills) {
    $skillsSrc = Join-Path $toolkit 'skills'
    $skillsDst = Join-Path $repo '.agents\skills'
    $skillDirs = @()
    if (Test-Path -LiteralPath $skillsSrc) { $skillDirs = @(Get-ChildItem -LiteralPath $skillsSrc -Directory) }
    foreach ($sd in $skillDirs) {
        $srcFile = Join-Path $sd.FullName 'SKILL.md'
        if (-not (Test-Path -LiteralPath $srcFile)) { continue }
        $dstFile = Join-Path $skillsDst ($sd.Name + '\SKILL.md')
        [void]$results.Add('.agents/skills/' + $sd.Name + '/SKILL.md: ' + (Copy-IfMissing $srcFile $dstFile ([bool]$Force)))
    }
}

# 4. AGENTS.md mandatory security section
if (-not $NoAgents) {
    $agentsPath = Join-Path $repo 'AGENTS.md'
    $markerStart = '<!-- SECURITY-GUARDIAN:START -->'
    $markerEnd = '<!-- SECURITY-GUARDIAN:END -->'
    $section = [System.IO.File]::ReadAllText((Join-Path $toolkit 'templates\AGENTS.security.md'), [System.Text.Encoding]::UTF8)
    if (-not (Test-Path -LiteralPath $agentsPath)) {
        $header = "# AGENTS.md - project instructions`n`nAdd build, test and style notes for this project below.`nThe Security Guardian section is mandatory and must stay enabled.`n`n"
        [System.IO.File]::WriteAllText($agentsPath, $header + $section + "`n", $utf8)
        [void]$results.Add('AGENTS.md: created with Security Guardian section')
    } else {
        $existing = [System.IO.File]::ReadAllText($agentsPath, [System.Text.Encoding]::UTF8)
        if ($existing -notmatch [regex]::Escape($markerStart)) {
            [System.IO.File]::WriteAllText($agentsPath, $existing.TrimEnd() + "`n`n" + $section + "`n", $utf8)
            [void]$results.Add('AGENTS.md: Security Guardian section appended')
        } else { [void]$results.Add('AGENTS.md: Security Guardian section already present') }
    }
}

# 5. .gitignore: generated reports stay out of Git
$giPath = Join-Path $repo '.gitignore'
$giAdd = @()
$giExisting = ''
if (Test-Path -LiteralPath $giPath) { $giExisting = [System.IO.File]::ReadAllText($giPath, [System.Text.Encoding]::UTF8) }
if ($giExisting -notmatch '(?m)^\s*\.security-guardian/reports/?\s*$') {
    $giAdd += @('', '# Security Guardian generated reports', '.security-guardian/reports/')
}
if ($giExisting -notmatch '(?m)^\s*\.env(\*|\.|\s|$)') {
    $giAdd += @('', '# Local secrets', '.env', '.env.*', '*.pem', '*.key')
}
if ($giAdd.Count -gt 0) {
    $prefix = if ($giExisting) { $giExisting.TrimEnd() + "`n" } else { '' }
    [System.IO.File]::WriteAllText($giPath, $prefix + ($giAdd -join "`n") + "`n", $utf8)
    if ($giExisting) { [void]$results.Add('.gitignore: security ignore rules appended') } else { [void]$results.Add('.gitignore: created with security ignore rules') }
} else { [void]$results.Add('.gitignore: already has security ignore rules') }

Write-Output ('Security Guardian initialized in: ' + $repo)
foreach ($r in $results) { Write-Output ('- ' + $r) }
Write-Output ''
Write-Output 'Next steps:'
Write-Output '1. Enable project instructions in Freebuff Desktop (Settings) so AGENTS.md is read.'
Write-Output '2. Run: powershell.exe -NoProfile -ExecutionPolicy Bypass -File scripts\security\security-check.ps1 -Mode quick'
Write-Output '3. Before a release run -Mode full (or -Mode report) and review .security-guardian/reports/security-report.md'
Write-Output '4. Do not edit exceptions.json without an approved human exception (reason, approvedBy, expires).'
