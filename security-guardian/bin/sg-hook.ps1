<#
Security Guardian - Freebuff hook handler (Desktop, PreToolUse / PostToolUse).
Reads the hook JSON from stdin. Exit 0 = allow, exit 2 = block (stderr message).
Fails open on internal errors, except a failed Security Gate on release commands.
The hook never prints command text or secret values.
#>
param(
    [ValidateSet('pre', 'post')]
    [string]$Phase = 'pre'
)

$ErrorActionPreference = 'SilentlyContinue'
$script:HomeDir = $env:USERPROFILE
$script:LogDir = Join-Path $script:HomeDir '.security-guardian\logs'
if ($env:SG_HOOK_LOG_DIR) { $script:LogDir = $env:SG_HOOK_LOG_DIR }
$script:LogFile = Join-Path $script:LogDir 'hooks.log'

function Write-HookLog {
    param([hashtable]$Entry)
    try {
        if (-not (Test-Path -LiteralPath $script:LogDir)) { New-Item -ItemType Directory -Path $script:LogDir -Force | Out-Null }
        $Entry.ts = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        $Entry.phase = $Phase
        Add-Content -LiteralPath $script:LogFile -Value ($Entry | ConvertTo-Json -Compress -Depth 4) -Encoding UTF8
    } catch { }
}

function Allow {
    param([string]$Rule = 'ok', [string]$Note = '')
    Write-HookLog @{ decision = 'allow'; rule = $Rule; note = $Note }
    exit 0
}

function Block {
    param([string]$Rule, [string]$Message)
    Write-HookLog @{ decision = 'block'; rule = $Rule; message = $Message }
    try { [Console]::Error.WriteLine($Message) } catch { }
    exit 2
}

$raw = ''
try { $raw = [Console]::In.ReadToEnd() } catch { $raw = '' }
if ([string]::IsNullOrWhiteSpace($raw)) { exit 0 }
$data = $null
try { $data = $raw | ConvertFrom-Json } catch {
    Write-HookLog @{ decision = 'allow'; rule = 'invalid-input'; note = 'hook stdin was not JSON' }
    exit 0
}
$cwd = [string]$data.cwd
if (-not $cwd) { $cwd = (Get-Location).Path }
$tool = [string]$data.tool_name
$ti = $data.tool_input

function Test-BroadDeleteTarget {
    param([string]$Command)
    $c = $Command
    # rm with recursive and force flags
    if ($c -match '(?i)\brm\s+-[a-z]*(?:r[a-z]*f|f[a-z]*r)[a-z]*\b') {
        $m = [regex]::Match($c, '(?i)\brm\s+((?:-[a-z]+\s+)+)([^\s;&|]+)')
        if ($m.Success) {
            $target = $m.Groups[2].Value.Trim('"', "'")
            if ($target -match '(?i)^(/|/\*|~|~/|~\*|\$HOME|\$\{HOME\}|/c/?\*?|[a-z]:[\\/]?\*?|/etc|/etc/\*|/usr|/usr/\*|/var|/var/\*|/home|/home/\*|%USERPROFILE%|%USERPROFILE%[\\/]|%SystemRoot%|%SystemRoot%[\\/]|C:\\Windows|C:/Windows)$') {
                return $true
            }
        }
    }
    # PowerShell / cmd recursive delete on a drive root, home or system dir
    if ($c -match '(?i)\b(remove-item|ri|rd|rmdir|del|erase)\b[^\n]*(\s-r[a-z]*\b|/s\b)') {
        foreach ($tok in ($c -split '\s+')) {
            $t = $tok.Trim('"', "'", ';', '&', '|')
            if ($t -match '(?i)^([a-z]:[\\/]\*?|/|~[\\/]?|\$HOME|\$\{HOME\}|%USERPROFILE%[\\/]?|%SystemRoot%[\\/]?|c:[\\/](users|windows)([\\/][^\\/]+)?)$') { return $true }
        }
    }
    if ($c -match '(?i)\b(format-volume|clear-disk|initialize-disk|remove-partition|diskpart|mkfs(\.[a-z0-9]+)?|fdisk)\b|\bformat\s+[a-z]:|\bdd\b[^\n]*\bof=/dev/(sd|nvme|hd|vd|mmcblk)') { return $true }
    if ($c -match '(?i)\b(vssadmin\s+delete\s+shadows|wbadmin\s+delete|bcdedit\s+/delete)\b') { return $true }
    return $false
}

function Get-GateDecision {
    param([string]$ProjectDir)
    $scanner = Join-Path $script:HomeDir '.security-guardian\bin\security-check.ps1'
    if (-not (Test-Path -LiteralPath $scanner)) {
        $local = Join-Path $ProjectDir 'scripts\security\security-check.ps1'
        if (Test-Path -LiteralPath $local) { $scanner = $local }
    }
    if (-not (Test-Path -LiteralPath $scanner)) { return 'missing' }
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = 'powershell.exe'
    $psi.Arguments = '-NoProfile -ExecutionPolicy Bypass -File "' + $scanner + '" -Mode quick -Path "' + $ProjectDir + '" -Json -Quiet'
    $psi.WorkingDirectory = $ProjectDir
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    try {
        $p = [System.Diagnostics.Process]::Start($psi)
        $outTask = $p.StandardOutput.ReadToEndAsync()
        $errTask = $p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit(15000)) {
            try { $p.Kill() } catch { }
            return 'timeout'
        }
        try { [void]$p.WaitForExit() } catch { }
        $out = ''
        try { $out = $outTask.Result } catch { }
        if (-not $out) { return 'error' }
        $j = $out | ConvertFrom-Json
        $gate = $j.summary.gate
        if ($null -eq $gate) { return 'error' }
        if ($gate.blocked -eq $true) {
            $crit = [int]$gate.activeCritical
            $high = [int]$gate.activeHigh
            return ('blocked: CRITICAL=' + $crit + ' HIGH=' + $high + '. Run scripts/security/security-check.ps1 -Mode quick (or -Mode report) and fix or triage the findings before release.')
        }
        return 'pass'
    } catch { return 'error' }
}

if ($Phase -eq 'pre') {
    $cmd = ''
    if ($null -ne $ti) { $cmd = [string]$ti.command }
    if ([string]::IsNullOrWhiteSpace($cmd)) { Allow 'no-command' '' }

    # 1. Remote content piped into a shell or script host
    if ($cmd -match '(?i)\b(curl|wget)\b[^\n|]*\|\s*(sudo\s+)?(env\s+)?(bash|sh|zsh|pwsh|powershell|iex)\b') {
        Block 'remote-pipe-shell' 'Security Guardian blocked this command: it pipes downloaded content directly into a shell. Download the file, review it, then run it as a separate step with user approval.'
    }
    if ($cmd -match '(?i)\b(iwr|irm|invoke-webrequest|invoke-restmethod)\b[^\n|]*\|\s*(iex|invoke-expression)\b') {
        Block 'remote-pipe-shell' 'Security Guardian blocked this command: it executes downloaded content in memory (Invoke-Expression). Download, review, then run explicitly with user approval.'
    }
    if ($cmd -match '(?i)\b(iex|invoke-expression)\b[^\n]*(downloadstring|downloadfile|invoke-webrequest|\biwr\b|\birm\b)') {
        Block 'remote-pipe-shell' 'Security Guardian blocked this command: it evaluates remote content. Download and review the file first.'
    }

    # 2. Destructive delete / disk / backup destruction
    if (Test-BroadDeleteTarget $cmd) {
        Block 'destructive-delete' 'Security Guardian blocked this command: it can delete a drive, home directory, system directory or all backups. Ask the user for explicit confirmation and narrow the target before running it.'
    }

    # 3. Credential files sent over the network
    if (($cmd -match '(?i)(id_rsa|id_ed25519|\.ssh[\\/]|\.aws[\\/]credentials|\.netrc|login data|cookies\.sqlite|\.gnupg|wallet\.dat|keystore)') -and
        ($cmd -match '(?i)\b(curl|wget|invoke-webrequest|iwr|irm|scp|sftp|ftp|nc|ncat|socat|send-mailmessage|webhook|upload)\b')) {
        Block 'credential-exfiltration' 'Security Guardian blocked this command: it combines a credential or browser-secret path with a network transfer. This can exfiltrate private data and needs explicit user approval.'
    }

    # 4. Destructive git operations
    if ($cmd -match '(?i)\bgit\s+push\b[^\n]*(\s--force-with-lease\b|\s-f\b|\s--force\b)') {
        Block 'git-force-push' 'Security Guardian blocked git force-push. Force-pushing rewrites remote history. Ask the user for explicit approval first.'
    }
    if ($cmd -match '(?i)\bgit\s+push\b[^\n]*\s--delete\b') {
        Block 'git-delete-remote' 'Security Guardian blocked deleting a remote branch. Ask the user for explicit approval first.'
    }
    if ($cmd -match '(?i)\bgit\s+reset\s+--hard\b') {
        Block 'git-reset-hard' 'Security Guardian blocked git reset --hard because it discards uncommitted work. Ask the user to confirm and use git stash or a backup branch first.'
    }
    if ($cmd -match '(?i)\bgit\s+clean\s+-[a-z]*f[a-z]*x[a-z]*\b|\bgit\s+clean\s+-[a-z]*x[a-z]*f[a-z]*\b') {
        Block 'git-clean-fdx' 'Security Guardian blocked git clean -fdx because it deletes ignored files (local secrets, build caches, data). Ask the user for explicit approval first.'
    }

    # 5. Disabling security controls or modifying system-wide configuration
    if ($cmd -match '(?i)(set-mppreference[^\n]*-disable[a-z]*\s+(\$true|1)|netsh\s+advfirewall\s+set\s+\w+\s+state\s+off|disable-netfirewallrule|add-mppreference[^\n]*-exclusion|reg\s+(add|delete)\s+hklm\b|reg\s+delete\s+hkcu\\software\\microsoft\\windows\\currentversion\\run\b|takeown\s+/r\b|icacls\s+[^\n]*/grant\s+everyone)') {
        Block 'system-security-change' 'Security Guardian blocked a change to system security settings (Defender, firewall, registry, broad ownership/permissions). This needs explicit user approval.'
    }
    if ($cmd -match '(?i)\b(shutdown\s+(/s|/r|/p|-s|-r)|stop-computer|restart-computer)\b') {
        Block 'power-control' 'Security Guardian blocked a shutdown/restart command. Agents must not power off or reboot the user machine without explicit approval.'
    }
    if ($cmd -match '(?i)\b(drop\s+database|drop\s+schema|truncate\s+table)\b') {
        Block 'database-destructive' 'Security Guardian blocked a destructive database statement (DROP/TRUNCATE). Confirm the target database and ask the user for explicit approval.'
    }

    # 6. Release / publish commands: run the quick Security Gate first
    if ($cmd -match '(?i)\b(npm\s+publish|pnpm\s+publish|yarn\s+publish|cargo\s+publish|twine\s+upload|gh\s+release\s+create|git\s+push\b[^\n]*(\s--tags\b|\s--follow-tags\b)|gh\s+workflow\s+run\b[^\n]*\b(release|deploy|publish))') {
        $decision = Get-GateDecision $cwd
        if ($decision -like 'blocked:*') {
            Block 'security-gate-release' ('Security Guardian Security Gate blocked this release/publish command: ' + $decision.Substring(8))
        }
        if ($decision -eq 'timeout' -or $decision -eq 'error' -or $decision -eq 'missing') {
            Block 'security-gate-unavailable' ('Security Guardian could not complete the Security Gate before this release command (' + $decision + '). Run scripts/security/security-check.ps1 -Mode quick manually and verify the result.')
        }
        Allow 'release-gate-passed' ''
    }

    Allow 'ok' ''
}

if ($Phase -eq 'post') {
    $path = ''
    if ($null -ne $ti) {
        $path = [string]$ti.file_path
        if (-not $path) { $path = [string]$ti.path }
    }
    if ([string]::IsNullOrWhiteSpace($path)) { Allow 'no-path' '' }
    if (-not [System.IO.Path]::IsPathRooted($path)) { $path = Join-Path $cwd $path }
    $full = ''
    try { $full = [System.IO.Path]::GetFullPath($path) } catch { Allow 'bad-path' '' }
    $cwdFull = ''
    try { $cwdFull = [System.IO.Path]::GetFullPath($cwd).TrimEnd('\', '/') } catch { $cwdFull = '' }
    if ($cwdFull -and -not ($full.StartsWith($cwdFull + '\', [System.StringComparison]::OrdinalIgnoreCase) -or $full.Equals($cwdFull, [System.StringComparison]::OrdinalIgnoreCase))) {
        Allow 'outside-project' ''
    }
    if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { Allow 'missing-file' '' }
    $ext = [System.IO.Path]::GetExtension($full).ToLowerInvariant()
    if ($ext -in @('.md', '.rst', '.png', '.jpg', '.jpeg', '.gif', '.webp', '.svg', '.ico', '.pdf', '.zip', '.gz', '.lock', '.map')) {
        Allow 'document-or-binary' ''
    }
    try {
        $fi = New-Object System.IO.FileInfo($full)
        if ($fi.Length -gt 1048576) { Allow 'too-large' '' }
        $lines = [System.IO.File]::ReadAllLines($full, [System.Text.Encoding]::UTF8)
    } catch { Allow 'unreadable' '' }
    $rel = $full
    if ($cwdFull -and $full.StartsWith($cwdFull + '\', [System.StringComparison]::OrdinalIgnoreCase)) { $rel = $full.Substring($cwdFull.Length + 1).Replace('\', '/') }

    $patterns = @(
        @{ id = 'SG-SEC-001'; rx = '-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----'; msg = 'private key material' },
        @{ id = 'SG-SEC-002'; rx = '\b(AKIA|ASIA)[0-9A-Z]{16}\b'; msg = 'AWS access key pattern' },
        @{ id = 'SG-SEC-003'; rx = '\b(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})\b'; msg = 'GitHub token pattern' },
        @{ id = 'SG-SEC-004'; rx = '\bxox[baprs]-[A-Za-z0-9-]{10,}\b'; msg = 'Slack token pattern' },
        @{ id = 'SG-SEC-005'; rx = '\b(?:sk|rk)_live_[A-Za-z0-9]{16,}\b'; msg = 'Stripe live key pattern' },
        @{ id = 'SG-SEC-006'; rx = '\bAIza[0-9A-Za-z_\-]{35}\b'; msg = 'Google API key pattern' },
        @{ id = 'SG-SEC-007'; rx = '\bsk-(?:ant-)?[A-Za-z0-9_\-]{20,}\b'; msg = 'model provider API key pattern' },
        @{ id = 'SG-SEC-009'; rx = '[a-z][a-z0-9+.-]*://[^/\s:@'']+:[^/\s@'']+@[^\s''"<>]+'; msg = 'URL with embedded credentials' },
        @{ id = 'SG-SEC-010'; rx = '(?i)authorization\s*[:=]\s*["'']?bearer\s+[A-Za-z0-9._\-]{20,}'; msg = 'hardcoded bearer token' }
    )
    for ($i = 0; $i -lt $lines.Length; $i++) {
        $line = [string]$lines[$i]
        if ($line.Length -eq 0 -or $line.Length -gt 4000) { continue }
        foreach ($p in $patterns) {
            if ([regex]::IsMatch($line, $p.rx)) {
                $msg = 'Security Guardian blocked this edit: possible ' + $p.msg + ' written to ' + $rel + ':' + ($i + 1) + ' (' + $p.id + '). Value redacted. Remove it; if it was a real credential, rotate it. Do not commit it. Run scripts/security/security-check.ps1 -Mode secrets for details.'
                Block ('post-secret:' + $p.id) $msg
            }
        }
    }
    Allow 'post-clean' ''
}

Allow 'noop' ''
