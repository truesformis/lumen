<#
Security Guardian - install the toolkit into the user profile.
Default target: ~/.security-guardian (Windows: C:\Users\<you>\.security-guardian).
It copies toolkit files only; it does not touch existing project files, hooks or skills.
#>
param(
    [string]$Target = '',
    [switch]$Force
)

$ErrorActionPreference = 'Stop'
if ([string]::IsNullOrWhiteSpace($Target)) { $Target = Join-Path $env:USERPROFILE '.security-guardian' }
$source = Split-Path -Parent $PSScriptRoot
if (-not (Test-Path -LiteralPath (Join-Path $source 'bin\security-check.ps1'))) {
    throw 'Run install.ps1 from the security-guardian/bin folder of the toolkit.'
}
$Target = [System.IO.Path]::GetFullPath($Target)
if ((Test-Path -LiteralPath $Target) -and (-not $Force)) {
    throw ('Target already exists: ' + $Target + '. Use -Force to overwrite toolkit files (project configs and reports are not touched).')
}
if (-not (Test-Path -LiteralPath $Target)) { New-Item -ItemType Directory -Path $Target -Force | Out-Null }

$dirs = @('bin', 'owasp', 'rules', 'skills', 'templates', 'tests', 'docs')
foreach ($d in $dirs) {
    $src = Join-Path $source $d
    if (-not (Test-Path -LiteralPath $src)) { continue }
    $dst = Join-Path $Target $d
    if (-not (Test-Path -LiteralPath $dst)) { New-Item -ItemType Directory -Path $dst -Force | Out-Null }
    Copy-Item -Path (Join-Path $src '*') -Destination $dst -Recurse -Force
}
foreach ($f in @('README.md', 'VERSION')) {
    $src = Join-Path $source $f
    if (Test-Path -LiteralPath $src) { Copy-Item -LiteralPath $src -Destination (Join-Path $Target $f) -Force }
}

Write-Output ('Security Guardian toolkit installed in: ' + $Target)
Write-Output ''
Write-Output 'Scanner:   ' + (Join-Path $Target 'bin\security-check.ps1')
Write-Output 'OWASP KB:  ' + (Join-Path $Target 'owasp\README.md')
Write-Output 'Skills:    ' + (Join-Path $Target 'skills')
Write-Output 'Hooks:     ' + (Join-Path $Target 'bin\sg-hook.ps1')
Write-Output ''
Write-Output 'Next steps:'
Write-Output '1. In every repository run: powershell.exe -NoProfile -ExecutionPolicy Bypass -File "' + (Join-Path $Target 'bin\sg-init.ps1') + '" -RepoPath <repo>'
Write-Output '2. Add the security skills to your Freebuff account (Settings -> Skills) or use the project copies in .agents/skills.'
Write-Output '3. Approve the Security Guardian hooks in Freebuff Desktop (Settings -> Hooks).'
Write-Output '4. Enable project instructions in Freebuff Desktop so AGENTS.md is read.'
