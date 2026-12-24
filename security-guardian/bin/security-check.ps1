<#
Security Guardian - local security scanner (Windows PowerShell 5.1+)
Version 1.0.0

Read-only by default. It never edits source files and never prints raw secret values.
Modes: quick (built-in, fast), full (all available tools), dependencies, secrets, report (full + reports).
Exit codes: 0 = gate passed, 1 = gate blocked, 2 = scanner error.
See SECURITY_GUARDIAN_README.md and the security-guardian toolkit docs.
#>
[CmdletBinding()]
param(
    [ValidateSet('quick', 'full', 'dependencies', 'secrets', 'report')]
    [string]$Mode = 'quick',
    [string]$Path = '',
    [string]$OutputDir = '',
    [switch]$Json,
    [switch]$Quiet,
    [switch]$NoWrite
)

$ErrorActionPreference = 'Stop'
$script:Version = '1.0.0'
if ([string]::IsNullOrWhiteSpace($Path)) { $Path = (Get-Location).Path }
$script:Root = [System.IO.Path]::GetFullPath($Path)
$script:Root = $script:Root.TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar)
if (-not (Test-Path -LiteralPath $script:Root -PathType Container)) {
    [Console]::Error.WriteLine("Security Guardian: path not found: $script:Root")
    exit 2
}
$script:Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

# Toolkit root: parent of bin/, or ~/.security-guardian when running a project copy.
$script:ToolkitRoot = Split-Path -Parent $PSScriptRoot
if (-not (Test-Path -LiteralPath (Join-Path $script:ToolkitRoot 'owasp'))) {
    $homeToolkit = Join-Path $env:USERPROFILE '.security-guardian'
    if (Test-Path -LiteralPath (Join-Path $homeToolkit 'owasp')) { $script:ToolkitRoot = $homeToolkit }
}

# ---------------------------------------------------------------------------
# Generic helpers
# ---------------------------------------------------------------------------

function Get-Prop {
    param($Obj, [string]$Name, $Default = $null)
    if ($null -eq $Obj) { return $Default }
    $p = $Obj.PSObject.Properties[$Name]
    if ($null -eq $p -or $null -eq $p.Value) { return $Default }
    return $p.Value
}

function Get-Sha1Hex {
    param([string]$Text)
    $sha = [System.Security.Cryptography.SHA1]::Create()
    try {
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($Text)
        $hash = $sha.ComputeHash($bytes)
        return ([System.BitConverter]::ToString($hash).Replace('-', '').ToLowerInvariant())
    } finally { $sha.Dispose() }
}

function Get-Sha256Hex {
    param([byte[]]$Bytes)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { return ([System.BitConverter]::ToString($sha.ComputeHash($Bytes)).Replace('-', '').ToLowerInvariant()) }
    finally { $sha.Dispose() }
}

function Normalize-RelPath {
    param([string]$File)
    if ([string]::IsNullOrWhiteSpace($File)) { return '' }
    $p = $File.Replace('\', '/')
    $rootF = $script:Root.Replace('\', '/').TrimEnd('/')
    if ($p.StartsWith($rootF + '/', [System.StringComparison]::OrdinalIgnoreCase)) { $p = $p.Substring($rootF.Length + 1) }
    if ($p.StartsWith('./')) { $p = $p.Substring(2) }
    return $p
}

function Read-JsonFile {
    param([string]$File)
    if (-not (Test-Path -LiteralPath $File)) { return $null }
    $raw = [System.IO.File]::ReadAllText($File, [System.Text.Encoding]::UTF8)
    if ([string]::IsNullOrWhiteSpace($raw)) { return $null }
    return ($raw | ConvertFrom-Json)
}

function Write-TextFile {
    param([string]$File, [string]$Text)
    $dir = Split-Path -Parent $File
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    [System.IO.File]::WriteAllText($File, $Text, $script:Utf8NoBom)
}

function Quote-Arg {
    param([string]$A)
    if ($null -eq $A) { return '""' }
    if ($A -eq '') { return '""' }
    if ($A -match '^[A-Za-z0-9_\./\\:=@\+%,-]+$') { return $A }
    return '"' + ($A.Replace('"', '\"')) + '"'
}

function Invoke-External {
    param([string]$Exe, [string[]]$ArgList, [int]$TimeoutSec = 60)
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = (($ArgList | ForEach-Object { Quote-Arg ([string]$_) }) -join ' ')
    $psi.WorkingDirectory = $script:Root
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    try {
        $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
        $psi.StandardErrorEncoding = [System.Text.Encoding]::UTF8
    } catch { }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try { $p = [System.Diagnostics.Process]::Start($psi) }
    catch {
        return [pscustomobject]@{ ExitCode = -1; StdOut = ''; StdErr = $_.Exception.Message; TimedOut = $false; DurationMs = 0; StartError = $true }
    }
    try {
        $outTask = $p.StandardOutput.ReadToEndAsync()
        $errTask = $p.StandardError.ReadToEndAsync()
        $finished = $p.WaitForExit($TimeoutSec * 1000)
        if (-not $finished) {
            try { $p.Kill() } catch { }
            try { [void]$p.WaitForExit(2000) } catch { }
            $sw.Stop()
            return [pscustomobject]@{ ExitCode = -2; StdOut = ''; StdErr = 'timeout'; TimedOut = $true; DurationMs = $sw.ElapsedMilliseconds; StartError = $false }
        }
        try { [void]$p.WaitForExit() } catch { }
        $out = ''; $err = ''
        try { $out = $outTask.Result } catch { }
        try { $err = $errTask.Result } catch { }
        $sw.Stop()
        return [pscustomobject]@{ ExitCode = $p.ExitCode; StdOut = $out; StdErr = $err; TimedOut = $false; DurationMs = $sw.ElapsedMilliseconds; StartError = $false }
    } finally {
        if ($p) { try { $p.Dispose() } catch { } }
    }
}

function Find-Tool {
    param([string[]]$Names, [string[]]$Candidates = @())
    foreach ($n in $Names) {
        $c = Get-Command $n -ErrorAction SilentlyContinue
        if ($c -and $c.Source) { return $c.Source }
    }
    foreach ($cand in $Candidates) {
        if ($cand -and (Test-Path -LiteralPath $cand)) { return $cand }
    }
    return $null
}

function Test-SecretValue {
    param([string]$Value)
    if ([string]::IsNullOrWhiteSpace($Value)) { return $false }
    $v = $Value.Trim()
    if ($v.Length -lt 8) { return $false }
    if ($v -match '\s') { return $false }
    if ($v -match '(?i)^(your|example|placeholder|changeme|change[_-]?me|redacted|dummy|sample|fake|none|null|true|false|undefined|todo|xxx+|\*+|<[^>]+>)$') { return $false }
    if ($v -match '(?i)(your[_-]|example|placeholder|changeme|redacted|dummy|sample|fake|process\.env|os\.environ|getenv|env\.|\$\{|\{\{|<[a-z]|^%[a-z_]+%$)') { return $false }
    if ($v -match '^[\.\*xX_-]+$') { return $false }
    if ($v -match '(?i)(test|dummy|fake|sample|example|placeholder)') { return $false }
    if ($v -match '^[a-z][a-z0-9]*(?:\.[a-z0-9]+){2,}$') { return $false }
    return $true
}

function Test-KeyMaterial {
    param([string[]]$Lines, [int]$Index, [int]$HeaderEnd)
    $line = [string]$Lines[$Index]
    if ($HeaderEnd -lt $line.Length) {
        $rest = $line.Substring($HeaderEnd)
        if ($rest -match '[A-Za-z0-9+/=]{40,}') { return $true }
    }
    $checked = 0
    for ($j = $Index + 1; $j -lt $Lines.Length -and $checked -lt 2; $j++) {
        $nxt = ([string]$Lines[$j]).Trim()
        if ($nxt.Length -eq 0) { continue }
        $checked++
        if ($nxt -match '^[A-Za-z0-9+/=]{40,}$') { return $true }
        return $false
    }
    return $false
}

function ConvertFrom-Base64Url {
    param([string]$Text)
    $t = $Text.Replace('-', '+').Replace('_', '/')
    $rem = $t.Length % 4
    if ($rem -eq 2) { $t = $t + '==' }
    elseif ($rem -eq 3) { $t = $t + '=' }
    elseif ($rem -ne 0) { return $null }
    try { return [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String($t)) }
    catch { return $null }
}

function Test-JwtLikelyReal {
    param([string]$Token)
    $parts = $Token.Split('.')
    if ($parts.Length -ne 3) { return $false }
    $h = ConvertFrom-Base64Url $parts[0]
    $p = ConvertFrom-Base64Url $parts[1]
    if ([string]::IsNullOrEmpty($h) -or [string]::IsNullOrEmpty($p)) { return $false }
    if ($h -notmatch '"alg"\s*:') { return $false }
    try { $null = $p | ConvertFrom-Json } catch { return $false }
    # Public jwt.io example payload used in tests and tutorials.
    if ($p -match '"sub"\s*:\s*"1234567890"') { return $false }
    return $true
}

function Get-Entropy {
    param([string]$Text)
    if ([string]::IsNullOrEmpty($Text)) { return 0.0 }
    $counts = @{}
    foreach ($ch in $Text.ToCharArray()) {
        $k = [string]$ch
        if ($counts.ContainsKey($k)) { $counts[$k] = [int]$counts[$k] + 1 } else { $counts[$k] = 1 }
    }
    $len = [double]$Text.Length
    $e = 0.0
    foreach ($c in $counts.Values) {
        $p = [double]$c / $len
        if ($p -gt 0) { $e -= $p * [Math]::Log($p, 2) }
    }
    return $e
}

# ---------------------------------------------------------------------------
# Configuration
# ---------------------------------------------------------------------------

$defaultConfigJson = @'
{
  "schema": "security-guardian-config-v1",
  "policy": {
    "blockOnCritical": true,
    "blockOnHigh": true,
    "blockOnMedium": false,
    "requireDocumentationForMedium": true,
    "failOnToolError": false,
    "allowExpiredExceptions": false
  },
  "exclude": [".git", "node_modules", "dist", "build", "target", "vendor", ".venv", "venv", "__pycache__", ".next", ".nuxt", "coverage", "freebuff-sites-build", ".cloud-attachments", ".security-guardian/reports"],
  "maxFileBytes": 1048576,
  "tools": { "gitleaks": true, "semgrep": true, "trivy": true, "osvScanner": true, "npmAuditFallback": true, "zap": true },
  "dast": { "enabled": false, "targetUrl": "" },
  "timeoutsSeconds": { "gitleaks": 90, "semgrep": 120, "trivy": 180, "osvScanner": 120, "zap": 180, "npmAudit": 90 }
}
'@

$script:Config = $defaultConfigJson | ConvertFrom-Json
$configPath = Join-Path $script:Root '.security-guardian\config.json'
$configLoaded = $false
if (Test-Path -LiteralPath $configPath) {
    try {
        $userCfg = Read-JsonFile $configPath
        if ($null -ne $userCfg) {
            foreach ($section in @('policy', 'tools', 'dast', 'timeoutsSeconds')) {
                $ov = Get-Prop $userCfg $section $null
                if ($null -ne $ov) {
                    foreach ($p in $ov.PSObject.Properties) {
                        $script:Config.$section | Add-Member -NotePropertyName $p.Name -NotePropertyValue $p.Value -Force
                    }
                }
            }
            $ex = Get-Prop $userCfg 'exclude' $null
            if ($null -ne $ex) { $script:Config.exclude = @($ex) }
            $configLoaded = $true
        }
    } catch {
        [Console]::Error.WriteLine("Security Guardian: invalid config file, using defaults: $($_.Exception.Message)")
    }
}

$script:ExcludeNames = @{}
$script:ExcludePrefixes = @()
foreach ($e0 in @(Get-Prop $script:Config 'exclude' @())) {
    $e = ([string]$e0).Replace('\', '/').Trim('/').ToLowerInvariant()
    if ($e -eq '') { continue }
    if ($e.Contains('/')) { $script:ExcludePrefixes += $e } else { $script:ExcludeNames[$e] = $true }
}

function Test-ExcludedRel {
    param([string]$Rel)
    $r = $Rel.Replace('\', '/').Trim('/').ToLowerInvariant()
    foreach ($p in $script:ExcludePrefixes) {
        if ($r -eq $p -or $r.StartsWith($p + '/') -or $p.StartsWith($r + '/')) { return $true }
    }
    return $false
}

# ---------------------------------------------------------------------------
# File enumeration
# ---------------------------------------------------------------------------

function Get-ProjectFiles {
    $files = New-Object System.Collections.ArrayList
    $skipExt = @{}
    foreach ($x in @('.png', '.jpg', '.jpeg', '.gif', '.webp', '.ico', '.bmp', '.pdf', '.zip', '.gz', '.tar', '.7z', '.rar',
                     '.exe', '.dll', '.so', '.dylib', '.bin', '.o', '.obj', '.rlib', '.pdb', '.node', '.class', '.jar', '.wasm',
                     '.woff', '.woff2', '.ttf', '.otf', '.eot', '.mp4', '.mp3', '.wav', '.mov', '.avi', '.webm',
                     '.db', '.sqlite', '.sqlite3', '.db-wal', '.db-shm', '.lock', '.map')) { $skipExt[$x] = $true }
    $maxBytes = [int64](Get-Prop $script:Config 'maxFileBytes' 1048576)
    $stack = New-Object System.Collections.Stack
    $stack.Push('')
    while ($stack.Count -gt 0) {
        $rel = [string]$stack.Pop()
        $dir = if ($rel -eq '') { $script:Root } else { Join-Path $script:Root $rel }
        $entries = $null
        try { $entries = [System.IO.Directory]::GetFileSystemEntries($dir) } catch { continue }
        foreach ($e in $entries) {
            $name = [System.IO.Path]::GetFileName($e)
            $childRel = if ($rel -eq '') { $name } else { $rel + '/' + $name }
            $isDir = $false
            try { $isDir = [System.IO.Directory]::Exists($e) } catch { }
            if ($isDir) {
                if ($script:ExcludeNames.ContainsKey($name.ToLowerInvariant())) { continue }
                if (Test-ExcludedRel $childRel) { continue }
                try {
                    $attr = [System.IO.File]::GetAttributes($e)
                    if (($attr -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) { continue }
                } catch { }
                $stack.Push($childRel)
            } else {
                if (Test-ExcludedRel $childRel) { continue }
                try {
                    $fi = New-Object System.IO.FileInfo($e)
                    if ($fi.Length -gt $maxBytes) { continue }
                    $ext = $fi.Extension.ToLowerInvariant()
                    if ($skipExt.ContainsKey($ext)) { continue }
                    [void]$files.Add([pscustomobject]@{ Rel = $childRel; Full = $e; Ext = $ext; Name = $name; Size = $fi.Length })
                } catch { }
            }
        }
    }
    return $files
}

function Get-FileKind {
    param([string]$Ext)
    switch ($Ext) {
        '.js' { return 'js' } '.mjs' { return 'js' } '.cjs' { return 'js' } '.jsx' { return 'js' }
        '.ts' { return 'js' } '.tsx' { return 'js' } '.mts' { return 'js' } '.cts' { return 'js' }
        '.py' { return 'py' } '.pyw' { return 'py' }
        '.rs' { return 'rs' }
        '.html' { return 'web' } '.htm' { return 'web' } '.css' { return 'web' } '.svg' { return 'web' }
        '.yml' { return 'yml' } '.yaml' { return 'yml' }
        '.json' { return 'json' }
        '.sh' { return 'sh' } '.ps1' { return 'ps1' } '.bat' { return 'sh' } '.cmd' { return 'sh' }
        default { return 'other' }
    }
}

function Test-PatternScannable {
    param($File)
    $n = $File.Name.ToLowerInvariant()
    if ($n -match '^(package-lock\.json|npm-shrinkwrap\.json|yarn\.lock|pnpm-lock\.yaml|cargo\.lock|poetry\.lock|composer\.lock|gemfile\.lock|go\.sum|uv\.lock|bun\.lockb)$') { return $false }
    if ($n -match '\.min\.(js|css)$') { return $false }
    if ($n -eq 'semgrep-rules.yml' -or $n -eq 'semgrep-rules.yaml') { return $false }
    if ($File.Size -eq 0) { return $false }
    return $true
}

function Read-Lines {
    param($File)
    try { return ,([System.IO.File]::ReadAllLines($File.Full, [System.Text.Encoding]::UTF8)) }
    catch { return ,([string[]]@()) }
}

# ---------------------------------------------------------------------------
# Built-in pattern rules (all regex results are candidates unless deterministic)
# ---------------------------------------------------------------------------

$ruleJson = @'
[
  {"id":"SG-SEC-001","title":"Private key material in file","severity":"CRITICAL","status":"confirmed","category":"secret","confidence":"high","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; A07:2021 Identification and Authentication Failures","cwe":"CWE-798","regex":"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----","impact":"A private key is readable in the repository. Anyone with access can impersonate the key owner.","remediation":"Remove the key from the file, revoke and rotate the key pair, purge it from Git history, and load the new key from a secret store."},
  {"id":"SG-SEC-002","title":"AWS access key id pattern","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; A07:2021 Identification and Authentication Failures","cwe":"CWE-798","regex":"\\b(AKIA|ASIA)[0-9A-Z]{16}\\b","impact":"A hardcoded AWS key can give access to cloud resources if the key is valid.","remediation":"Verify whether the key is real. If real: disable it in AWS, rotate it, purge history, use IAM roles or environment variables."},
  {"id":"SG-SEC-003","title":"GitHub token pattern","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; A07:2021 Identification and Authentication Failures","cwe":"CWE-798","regex":"\\b(gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{20,})\\b","impact":"A GitHub token can read or write repositories depending on its scopes.","remediation":"Revoke the token in GitHub settings, rotate, remove it from code and history, use GitHub secrets or a secret manager."},
  {"id":"SG-SEC-004","title":"Slack token pattern","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; A07:2021 Identification and Authentication Failures","cwe":"CWE-798","regex":"\\bxox[baprs]-[A-Za-z0-9-]{10,}\\b","impact":"A Slack token can access workspaces and messages.","remediation":"Revoke the token, rotate, remove it from code and history."},
  {"id":"SG-SEC-005","title":"Stripe live key pattern","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; A07:2021 Identification and Authentication Failures","cwe":"CWE-798","regex":"\\b(?:sk|rk)_live_[A-Za-z0-9]{16,}\\b","impact":"A live payment key can charge or refund real money.","remediation":"Roll the key in Stripe immediately, remove it from code and history, use environment variables."},
  {"id":"SG-SEC-006","title":"Google API key pattern","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; A07:2021 Identification and Authentication Failures","cwe":"CWE-798","regex":"\\bAIza[0-9A-Za-z_\\-]{35}\\b","impact":"A Google API key can consume billable APIs or access data depending on restrictions.","remediation":"Restrict and rotate the key in Google Cloud, remove it from code, use environment variables."},
  {"id":"SG-SEC-007","title":"Model provider API key pattern","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; LLM Prompt Injection Prevention Cheat Sheet","cwe":"CWE-798","regex":"\\bsk-(?:ant-|proj-)?[A-Za-z0-9_\\-]{32,}\\b","impact":"An API key for an AI provider can be abused for billable requests.","remediation":"Revoke the key with the provider, rotate, remove from code and history."},
  {"id":"SG-SEC-008","title":"JSON Web Token pattern","severity":"MEDIUM","status":"potential","category":"secret","confidence":"low","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet; REST Security Cheat Sheet","cwe":"CWE-522","regex":"\\beyJ[A-Za-z0-9_-]{8,}\\.[A-Za-z0-9_-]{8,}\\.[A-Za-z0-9_-]{8,}\\b","impact":"A stored JWT may allow session replay until it expires.","remediation":"Confirm whether it is a real token; if so revoke it, remove it, use short-lived tokens stored in a secure store."},
  {"id":"SG-SEC-009","title":"URL with embedded credentials","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet","cwe":"CWE-798","regex":"[a-z][a-z0-9+.-]*://[^/\\s:@\"']+:[^/\\s@\"']+@[^\\s\"'<>]+","impact":"Database or service credentials are embedded in a URL and may leak through logs or git.","remediation":"Move credentials to environment variables or a secret store, rotate the password, and redact URLs in logs."},
  {"id":"SG-SEC-010","title":"Hardcoded bearer token","severity":"HIGH","status":"potential","category":"secret","confidence":"medium","secret":true,"exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet","cwe":"CWE-798","regex":"(?i)authorization\\s*[:=]\\s*[\"']?bearer\\s+[A-Za-z0-9._\\-]{20,}","impact":"An authorization token is hardcoded and can be reused by anyone with repository access.","remediation":"Remove the token, rotate it, load it from a secret store at runtime."},
  {"id":"SG-SEC-011","title":"Hardcoded secret or password assignment","severity":"MEDIUM","status":"potential","category":"secret","confidence":"low","secret":true,"validate":"secret-assignment","exts":["*"],"owasp":"OWASP Secrets Management Cheat Sheet","cwe":"CWE-798","regex":"(?i)\\b(password|passwd|pwd|secret|api[_-]?key|apikey|access[_-]?token|auth[_-]?token|client[_-]?secret|private[_-]?key|token)\\b\\s*[:=]\\s*[\"']([^\"'\\r\\n]{8,})[\"']","impact":"A credential-like literal is stored in source. If it is real, anyone with code access can use it.","remediation":"Confirm whether it is real. Replace with a placeholder or environment variable; if real, rotate it and purge history."},
  {"id":"SG-CODE-001","title":"Dynamic code execution (eval / new Function)","severity":"HIGH","status":"potential","category":"code","confidence":"medium","secret":false,"exts":["js"],"owasp":"OWASP Injection Prevention Cheat Sheet; A03:2021 Injection","cwe":"CWE-95","regex":"\\b(eval|new\\s+Function)\\s*\\(","impact":"If untrusted data reaches this call, an attacker can run arbitrary JavaScript.","remediation":"Remove eval/new Function. Use JSON.parse or explicit parsing and allowlisted logic."},
  {"id":"SG-CODE-002","title":"Unsafe HTML sink","severity":"MEDIUM","status":"potential","category":"code","confidence":"medium","secret":false,"exts":["js","web"],"owasp":"OWASP Cross-Site Scripting Prevention Cheat Sheet; A03:2021 Injection","cwe":"CWE-79","regex":"(\\.innerHTML\\s*=|dangerouslySetInnerHTML|document\\.write\\s*\\(|\\.outerHTML\\s*=)","impact":"Untrusted HTML written through this sink can execute scripts (XSS).","remediation":"Use textContent or framework escaping. If HTML is required, sanitize with a maintained allowlist library (for example DOMPurify)."},
  {"id":"SG-CODE-003","title":"Shell execution from child_process","severity":"HIGH","status":"potential","category":"code","confidence":"medium","secret":false,"exts":["js"],"owasp":"OWASP Injection Prevention Cheat Sheet; A03:2021 Injection","cwe":"CWE-78","regex":"(\\bexecSync\\s*\\(|child_process[^\\n]*\\bexec\\s*\\(|\\bexec\\s*\\([^\\n]*\\b(child_process|shell)\\b)","impact":"A shell command built with untrusted input enables command injection.","remediation":"Use execFile/spawn with an argument array, fixed executable and allowlisted arguments. Never pass input to a shell string."},
  {"id":"SG-CODE-004","title":"Child process with shell enabled","severity":"HIGH","status":"potential","category":"code","confidence":"medium","secret":false,"exts":["js"],"owasp":"OWASP Injection Prevention Cheat Sheet; A03:2021 Injection","cwe":"CWE-78","regex":"(?i)\\bshell\\s*:\\s*true\\b","impact":"Spawning a shell exposes the command to injection through arguments.","remediation":"Set shell to false and pass arguments as an array; validate input against an allowlist."},
  {"id":"SG-CODE-005","title":"Possible SQL built by concatenation","severity":"HIGH","status":"potential","category":"code","confidence":"low","secret":false,"exts":["js","py"],"owasp":"OWASP Injection Prevention Cheat Sheet; A03:2021 Injection","cwe":"CWE-89","regex":"(?i)\\b(select|insert\\s+into|update\\s+[a-z_]+\\s+set|delete\\s+from)\\b[^\\n]{0,120}(\\+\\s*[A-Za-z_$]|\\$\\{|%\\s*\\(|%\\s*[A-Za-z_]|f[\"'])","impact":"If the concatenated value comes from user input, an attacker can change the SQL statement.","remediation":"Use parameterized queries or prepared statements. Map identifiers (table, column, direction) against a fixed allowlist."},
  {"id":"SG-CODE-006","title":"Python shell command execution","severity":"HIGH","status":"potential","category":"code","confidence":"medium","secret":false,"exts":["py"],"owasp":"OWASP Injection Prevention Cheat Sheet; A03:2021 Injection","cwe":"CWE-78","regex":"(\\bos\\.system\\s*\\(|subprocess\\.(run|call|Popen|check_output)\\s*\\([^\\n]*shell\\s*=\\s*True)","impact":"A shell command with untrusted input enables command injection.","remediation":"Use subprocess with a list of arguments and shell=False. Allowlist command names and validate arguments."},
  {"id":"SG-CODE-007","title":"Unsafe deserialization","severity":"MEDIUM","status":"potential","category":"code","confidence":"medium","secret":false,"exts":["py"],"owasp":"OWASP Injection Prevention Cheat Sheet","cwe":"CWE-502","regex":"\\b(pickle\\.loads?|yaml\\.load)\\s*\\(","impact":"Deserializing untrusted data can execute arbitrary code.","remediation":"Use JSON or another safe format. Use yaml.safe_load and never unpickle untrusted data."},
  {"id":"SG-CODE-008","title":"TLS certificate verification disabled","severity":"HIGH","status":"potential","category":"code","confidence":"high","secret":false,"exts":["js","py","web","rs","json","ps1","sh"],"owasp":"OWASP Cryptographic Storage Cheat Sheet; A02:2021 Cryptographic Failures","cwe":"CWE-295","regex":"(?i)(rejectUnauthorized\\s*:\\s*false|NODE_TLS_REJECT_UNAUTHORIZED\\s*=\\s*[\"']?0|\\bverify\\s*=\\s*False|InsecureSkipVerify\\s*:\\s*true|TrustServerCertificate\\s*=\\s*true)","impact":"Traffic can be intercepted or modified by a man in the middle.","remediation":"Enable certificate verification. For local development use a trusted local CA instead of disabling checks."},
  {"id":"SG-CODE-009","title":"Wide-open CORS configuration","severity":"MEDIUM","status":"potential","category":"code","confidence":"low","secret":false,"exts":["js","py"],"owasp":"OWASP REST Security Cheat Sheet","cwe":"CWE-942","regex":"(?i)(access-control-allow-origin[\"']?\\s*[:=]\\s*[\"']\\*|allow_origins\\s*=\\s*\\[[^\\]]*[\"']\\*[\"']|cors\\s*\\(\\s*\\)\\s*)","impact":"Any website may read responses from the API, especially risky with cookies or credentials.","remediation":"Set an explicit allowlist of origins. Do not combine wildcard origins with credentials."},
  {"id":"SG-CODE-010","title":"Insecure cookie flag","severity":"MEDIUM","status":"potential","category":"code","confidence":"medium","secret":false,"exts":["js"],"owasp":"OWASP Session Management Cheat Sheet","cwe":"CWE-614","regex":"(?i)\\b(?:httpOnly|secure)\\s*:\\s*false","impact":"Session cookies may be read by scripts or sent over plain HTTP.","remediation":"Set httpOnly: true and secure: true, and use SameSite=Lax or Strict."},
  {"id":"SG-CODE-011","title":"File path from request input","severity":"MEDIUM","status":"potential","category":"code","confidence":"low","secret":false,"exts":["js","py"],"owasp":"OWASP Path Traversal Prevention Cheat Sheet","cwe":"CWE-22","regex":"(?i)\\b(readFile|readFileSync|createReadStream|sendFile|FileResponse|open)\\s*\\([^\\n]*(req\\.(params|query|body)|request\\.(args|form|files|json|GET)|params\\[|input\\(|user[_-]?file)","impact":"A crafted path may read or write files outside the intended directory.","remediation":"Resolve canonical paths, verify containment with a trailing separator, and prefer opaque ids mapped to stored paths."},
  {"id":"SG-CODE-012","title":"Server-side request from user input","severity":"HIGH","status":"potential","category":"code","confidence":"low","secret":false,"exts":["js","py"],"owasp":"OWASP Input Validation Cheat Sheet; A10:2021 Server-Side Request Forgery","cwe":"CWE-918","regex":"(?i)\\b(fetch|axios\\.(get|post|put)|requests\\.(get|post|request)|http\\.Get|urllib\\.request\\.urlopen)\\s*\\([^\\n]*(req\\.(query|body|params)|request\\.(args|form|json|GET)|user[_-]?url|target[_-]?url)","impact":"The server may be tricked into calling internal services or metadata endpoints.","remediation":"Validate the URL against an allowlist of hosts and schemes, resolve DNS and block private/internal address ranges."},
  {"id":"SG-CODE-013","title":"Untrusted data in AI system prompt","severity":"MEDIUM","status":"potential","category":"ai","confidence":"low","secret":false,"exts":["js","py"],"owasp":"OWASP LLM Prompt Injection Prevention Cheat Sheet; LLM01:2025 Prompt Injection","cwe":"CWE-1426","regex":"(?i)\\b(system|prompt|messages)\\b[^\\n]{0,80}(\\$\\{[^}]*(input|user|request|body|query|content|web|search|document)|f[\"'][^\"']*\\{[^}]*(input|user|request|content))","impact":"External text placed in a trusted prompt position can override instructions (prompt injection).","remediation":"Keep instructions separate from data, delimit and label untrusted content, apply server-side policy checks and least privilege."},
  {"id":"SG-CODE-014","title":"AI model output executed as code","severity":"HIGH","status":"potential","category":"ai","confidence":"medium","secret":false,"exts":["js","py"],"owasp":"OWASP LLM Prompt Injection Prevention Cheat Sheet; LLM05:2025 Improper Output Handling","cwe":"CWE-94","regex":"(?i)\\b(eval|exec|new\\s+Function|execSync)\\s*\\([^\\n]*(completion|llm|model[_-]?output|ai[_-]?response)","impact":"Untrusted model output executed directly gives an attacker code execution through prompt injection.","remediation":"Never execute model output. Validate it against a schema and map to allowlisted actions."}
]
'@

$parsedRules = $ruleJson | ConvertFrom-Json
$script:Rules = New-Object System.Collections.ArrayList
foreach ($rr in $parsedRules) { [void]$script:Rules.Add($rr) }

function New-Finding {
    param([string]$RuleId, [string]$Title, [string]$Severity, [string]$Status, [string]$Category,
          [string]$File, [int]$Line, [int]$EndLine = 0, [string]$Evidence = '', [string]$Impact = '',
          [string]$Owasp = '', [string]$Cwe = '', [string]$Remediation = '', [string]$Source = 'builtin',
          [string]$DedupeKey = '', [string]$Confidence = 'medium')
    $sev = ([string]$Severity).ToUpperInvariant()
    if (@('CRITICAL', 'HIGH', 'MEDIUM', 'LOW', 'INFO') -notcontains $sev) { $sev = 'MEDIUM' }
    if ($Status -notin @('confirmed', 'potential', 'unverified', 'false_positive')) { $Status = 'potential' }
    if ($EndLine -le 0) { $EndLine = $Line }
    $rel = Normalize-RelPath $File
    $fp = 'SG-' + (Get-Sha1Hex ($RuleId + '|' + $rel + '|' + $Line)).Substring(0, 12)
    if ([string]::IsNullOrWhiteSpace($DedupeKey)) { $DedupeKey = $RuleId + '|' + $rel + '|' + $Line }
    return [pscustomobject]@{
        fingerprint = $fp; ruleId = $RuleId; title = $Title; severity = $sev; status = $Status; confidence = $Confidence;
        category = $Category; file = $rel; line = $Line; endLine = $EndLine; evidence = $Evidence;
        impact = $Impact; owasp = $Owasp; cwe = $Cwe; remediation = $Remediation; sources = @($Source);
        dedupeKey = $DedupeKey; waived = $false; exception = $null
    }
}

function Get-SafeSample {
    param([string]$Line, [int]$MaxLen = 100)
    if ($null -eq $Line) { return '' }
    $s = ($Line -replace '\s+', ' ').Trim()
    $s = $s -replace '[A-Za-z0-9_\-+/=]{20,}', '<redacted-token>'
    if ($s.Length -gt $MaxLen) { $s = $s.Substring(0, $MaxLen) + '...' }
    return $s
}

# ---------------------------------------------------------------------------
# Built-in scan
# ---------------------------------------------------------------------------

function Invoke-BuiltinScan {
    param($Files, [switch]$SecretsOnly)
    $out = New-Object System.Collections.ArrayList
    $secretRuleIds = @{}
    foreach ($rule in $script:Rules) {
        if ($SecretsOnly -and $rule.category -ne 'secret') { continue }
        if ($rule.category -eq 'secret') { $secretRuleIds[$rule.id] = $true }
        $exts = @($rule.exts)
        foreach ($file in $Files) {
            if (-not (Test-PatternScannable $file)) { continue }
            $kind = Get-FileKind $file.Ext
            $applies = $false
            if ($exts -contains '*') { $applies = $true }
            elseif ($exts -contains $kind) { $applies = $true }
            if (-not $applies) { continue }
            $lines = Read-Lines $file
            if ($null -eq $lines -or $lines.Length -eq 0) { continue }
            $hits = 0
            for ($i = 0; $i -lt $lines.Length; $i++) {
                $line = [string]$lines[$i]
                if ($line.Length -eq 0 -or $line.Length -gt 4000) { continue }
                $matches = [regex]::Matches($line, $rule.regex)
                if ($matches.Count -eq 0) { continue }
                foreach ($m in $matches) {
                    if ($hits -ge 15) { break }
                    if ($rule.id -eq 'SG-SEC-001') {
                        if (-not (Test-KeyMaterial -Lines $lines -Index $i -HeaderEnd ($m.Index + $m.Length))) { continue }
                    }
                    if ($rule.id -eq 'SG-SEC-008') {
                        if (-not (Test-JwtLikelyReal $m.Value)) { continue }
                    }
                    $evidence = ''
                    if ($rule.secret) {
                        $val = ''
                        if ($m.Groups.Count -gt 2) { $val = [string]$m.Groups[2].Value }
                        elseif ($m.Groups.Count -gt 1 -and $rule.validate -eq 'secret-assignment') { $val = [string]$m.Groups[1].Value }
                        if ($rule.validate -eq 'secret-assignment') {
                            if (-not (Test-SecretValue $val)) { continue }
                        }
                        if ($rule.id -eq 'SG-SEC-001') { $evidence = 'Private key header detected; value redacted.' }
                        else { $evidence = 'Secret pattern matched; value redacted (length ' + $m.Value.Length + ').' }
                    } else {
                        $evidence = 'Pattern matched: ' + (Get-SafeSample $m.Value 90)
                    }
                    [void]$out.Add((New-Finding -RuleId $rule.id -Title $rule.title -Severity $rule.severity -Status $rule.status `
                        -Category $rule.category -File $file.Rel -Line ($i + 1) -Evidence $evidence -Impact $rule.impact `
                        -Owasp $rule.owasp -Cwe $rule.cwe -Remediation $rule.remediation -Source 'builtin' -Confidence $rule.confidence `
                        -DedupeKey $(if ($rule.category -eq 'secret') { 'secret|' + $file.Rel + '|' + ($i + 1) } else { '' })))
                    $hits++
                }
                if ($hits -ge 15) { break }
            }
        }
    }

    # High-entropy literals (secrets only)
    foreach ($file in $Files) {
        if (-not (Test-PatternScannable $file)) { continue }
        $kind = Get-FileKind $file.Ext
        if ($kind -eq 'other' -and $file.Ext -notin @('.txt', '.md', '.env')) { continue }
        $lines = Read-Lines $file
        if ($null -eq $lines) { continue }
        for ($i = 0; $i -lt $lines.Length; $i++) {
            $line = [string]$lines[$i]
            if ($line.Length -lt 32 -or $line.Length -gt 4000) { continue }
            $ctx = $line
            if ($i -gt 0) { $ctx = [string]$lines[$i - 1] + ' ' + $line }
            if ($ctx -notmatch '(?i)(token|secret|password|passwd|api[_-]?key|apikey|access[_-]?key|private[_-]?key|credential|bearer)') { continue }
            $matches = [regex]::Matches($line, '[''"]([A-Za-z0-9+/=_-]{32,})[''"]')
            foreach ($m in $matches) {
                $val = [string]$m.Groups[1].Value
                if ($val.Length -lt 32) { continue }
                if ($val -match '^[0-9a-fA-F]+$') { continue }
                if ($val -notmatch '[a-z]' -or $val -notmatch '[A-Z]' -or $val -notmatch '[0-9]') { continue }
                if (-not (Test-SecretValue $val)) { continue }
                $e = Get-Entropy $val
                if ($e -lt 4.3) { continue }
                [void]$out.Add((New-Finding -RuleId 'SG-SEC-012' -Title 'High-entropy literal token' -Severity 'MEDIUM' -Status 'potential' `
                    -Category 'secret' -File $file.Rel -Line ($i + 1) -Evidence ('High-entropy quoted literal (entropy ' + [Math]::Round($e, 2) + '); value redacted.') `
                    -Impact 'A random-looking token may be a real API key or credential.' `
                    -Owasp 'OWASP Secrets Management Cheat Sheet' -Cwe 'CWE-798' `
                    -Remediation 'Check whether it is a credential. If real, rotate it and move it to a secret store; otherwise document an exception.' `
                    -Source 'builtin' -Confidence 'low' -DedupeKey ('secret|' + $file.Rel + '|' + ($i + 1))))
            }
        }
    }
    return $out
}

# ---------------------------------------------------------------------------
# Config / AI agent checks
# ---------------------------------------------------------------------------

function Invoke-ConfigChecks {
    param($Files)
    $out = New-Object System.Collections.ArrayList
    $mcpNames = @{}
    foreach ($file in $Files) {
        $relLower = $file.Rel.ToLowerInvariant()

        # Tauri config
        if ($file.Name -ieq 'tauri.conf.json') {
            $j = $null
            try { $j = Read-JsonFile $file.Full } catch { }
            if ($null -ne $j) {
                $app = Get-Prop $j 'app' $null
                $sec = Get-Prop $app 'security' $null
                $csp = Get-Prop $sec 'csp' $null
                $cspStr = ''
                if ($null -ne $csp) { $cspStr = [string]$csp }
                if ([string]::IsNullOrWhiteSpace($cspStr)) {
                    [void]$out.Add((New-Finding -RuleId 'SG-CFG-001' -Title 'Tauri CSP is not set' -Severity 'HIGH' -Status 'confirmed' `
                        -Category 'configuration' -File $file.Rel -Line 1 -Evidence 'app.security.csp is null, empty or missing.' `
                        -Impact 'Without a Content-Security-Policy the webview accepts injected scripts and remote content.' `
                        -Owasp 'OWASP Cross-Site Scripting Prevention Cheat Sheet' -Cwe 'CWE-1021' `
                        -Remediation 'Define a restrictive CSP (default-src self; script-src self; object-src none; frame-src none) and keep script-src free of unsafe-eval/unsafe-inline.' -Confidence 'high'))
                } elseif ($cspStr -match "(?i)unsafe-eval|script-src[^;]*'unsafe-inline'|script-src[^;]*\bunsafe-inline\b") {
                    [void]$out.Add((New-Finding -RuleId 'SG-CFG-001' -Title 'Tauri CSP allows unsafe script execution' -Severity 'HIGH' -Status 'confirmed' `
                        -Category 'configuration' -File $file.Rel -Line 1 -Evidence 'CSP contains unsafe-eval or unsafe-inline in script-src.' `
                        -Impact 'Injected scripts can execute inside the webview.' `
                        -Owasp 'OWASP Cross-Site Scripting Prevention Cheat Sheet' -Cwe 'CWE-1021' `
                        -Remediation 'Remove unsafe-eval and unsafe-inline from script-src; move inline boot code to a module.' -Confidence 'high' -DedupeKey ('SG-CFG-001|' + $file.Rel)))
                }
                $danger = Get-Prop $sec 'dangerousDisableAssetCspModification' $false
                if ($danger -eq $true) {
                    [void]$out.Add((New-Finding -RuleId 'SG-CFG-001' -Title 'Tauri CSP modification protection disabled' -Severity 'HIGH' -Status 'confirmed' `
                        -Category 'configuration' -File $file.Rel -Line 1 -Evidence 'dangerousDisableAssetCspModification is true.' `
                        -Impact 'Tauri script/style injection protection is weakened.' -Owasp 'OWASP Secure Configuration' -Cwe 'CWE-1021' `
                        -Remediation 'Disable dangerousDisableAssetCspModification unless strictly required and documented.' -Confidence 'high' -DedupeKey ('SG-CFG-001-disabled|' + $file.Rel)))
                }
            }
        }

        # Tauri capabilities
        if ($relLower -match '(^|/)src-tauri/capabilities/[^/]+\.json$') {
            $j = $null
            try { $j = Read-JsonFile $file.Full } catch { }
            if ($null -ne $j) {
                $perms = @(Get-Prop $j 'permissions' @())
                foreach ($p0 in $perms) {
                    $perm = ''
                    if ($p0 -is [string]) { $perm = $p0 } else { $perm = [string](Get-Prop $p0 'identifier' '') }
                    if ($perm -match '^(shell:(default|allow-execute|allow-spawn|allow-kill)|fs:default|fs:allow-write|process:default|process:allow-restart|updater:default|http:default)$') {
                        [void]$out.Add((New-Finding -RuleId 'SG-CFG-002' -Title 'Broad Tauri capability permission' -Severity 'MEDIUM' -Status 'potential' `
                            -Category 'configuration' -File $file.Rel -Line 1 -Evidence ('Permission: ' + $perm) `
                            -Impact 'A broad capability lets the frontend run commands, write files or reach the network with limited restriction.' `
                            -Owasp 'OWASP Authorization Cheat Sheet; least privilege' -Cwe 'CWE-250' `
                            -Remediation 'Replace with the narrowest permission and scope needed. Review each capability against the app features.' -Confidence 'medium' `
                            -DedupeKey ('SG-CFG-002|' + $file.Rel + '|' + $perm)))
                    }
                }
            }
        }

        # MCP configuration files
        if ($file.Name -ieq 'mcp.json' -and ($relLower -match '(^|/)\.agents/mcp\.json$' -or $relLower -match '(^|/)\.mcp\.json$' -or $relLower -match '(^|/)mcp\.json$')) {
            $j = $null
            try { $j = Read-JsonFile $file.Full } catch { }
            if ($null -ne $j) {
                $servers = Get-Prop $j 'mcpServers' $null
                if ($null -eq $servers) { $servers = Get-Prop $j 'servers' $null }
                if ($null -ne $servers -and $servers -isnot [string]) {
                    foreach ($sp in $servers.PSObject.Properties) {
                        $srv = $sp.Value
                        $sname = $sp.Name
                        $url = [string](Get-Prop $srv 'url' '')
                        if ($url) {
                            $isLocal = $false
                            if ($url -match '^https?://(localhost|127\.0\.0\.1|\[::1\])(:\d+)?(/|$)') { $isLocal = $true }
                            if ($url -match '^http://' -and -not $isLocal) {
                                [void]$out.Add((New-Finding -RuleId 'SG-CFG-003' -Title 'MCP server uses unencrypted remote HTTP' -Severity 'HIGH' -Status 'potential' `
                                    -Category 'ai-agent' -File $file.Rel -Line 1 -Evidence ('Server "' + $sname + '" uses a non-local http:// URL.') `
                                    -Impact 'Tool calls and data travel unencrypted to a third-party server.' -Owasp 'OWASP Secure Coding with AI Cheat Sheet; MCP and Tool Security' -Cwe 'CWE-319' `
                                    -Remediation 'Use a local stdio server or an https:// endpoint from a trusted provider. Review what data the server receives.' -DedupeKey ('SG-CFG-003-http|' + $sname)))
                            } elseif (-not $isLocal) {
                                [void]$out.Add((New-Finding -RuleId 'SG-CFG-003' -Title 'Remote MCP server sends context off the machine' -Severity 'MEDIUM' -Status 'potential' `
                                    -Category 'ai-agent' -File $file.Rel -Line 1 -Evidence ('Server "' + $sname + '" is a remote endpoint.') `
                                    -Impact 'Project data and prompts may be sent to an external service.' -Owasp 'OWASP Secure Coding with AI Cheat Sheet; MCP and Tool Security' -Cwe 'CWE-200' `
                                    -Remediation 'Confirm the provider is trusted and authorized to receive project data. Limit the tools enabled for this server.' -DedupeKey ('SG-CFG-003-remote|' + $sname)))
                            }
                        }
                        $command = [string](Get-Prop $srv 'command' '')
                        $argsArr = @(Get-Prop $srv 'args' @())
                        $joined = ($argsArr | ForEach-Object { [string]$_ }) -join ' '
                        if ($joined -match '@latest\b' -or ($command -match '(?i)npx(\.cmd)?$' -and $joined -match '(^|\s)-y(\s|$)')) {
                            [void]$out.Add((New-Finding -RuleId 'SG-CFG-003' -Title 'Unpinned MCP server package' -Severity 'MEDIUM' -Status 'potential' `
                                -Category 'ai-agent' -File $file.Rel -Line 1 -Evidence ('Server "' + $sname + '" starts a package without a pinned version.') `
                                -Impact 'A new upstream release can change tools or run unexpected code on every start (supply chain risk).' `
                                -Owasp 'OWASP Vulnerable Dependency Management Cheat Sheet; Secure Coding with AI' -Cwe 'CWE-1357' `
                                -Remediation 'Pin the package to an exact reviewed version and update it deliberately.' -DedupeKey ('SG-CFG-003-pin|' + $sname)))
                        }
                        $envObj = Get-Prop $srv 'env' $null
                        if ($null -ne $envObj) {
                            foreach ($ep in $envObj.PSObject.Properties) {
                                $ev = [string]$ep.Value
                                if ($ev -and $ev -notmatch '^\$' -and (Test-SecretValue $ev) -and $ev.Length -ge 16 -and ($ev -match '[0-9]' -and $ev -match '[A-Za-z]')) {
                                    [void]$out.Add((New-Finding -RuleId 'SG-CFG-003' -Title 'Literal credential in MCP server env' -Severity 'HIGH' -Status 'potential' `
                                        -Category 'ai-agent' -File $file.Rel -Line 1 -Evidence ('Server "' + $sname + '" env "' + $ep.Name + '" is a literal value (redacted).') `
                                        -Impact 'A secret stored in a project MCP config can leak with the repository.' -Owasp 'OWASP Secrets Management Cheat Sheet' -Cwe 'CWE-798' `
                                        -Remediation 'Remove the literal value, rotate the credential if real, and pass it through an environment variable reference.' -DedupeKey ('SG-CFG-003-env|' + $sname + '|' + $ep.Name)))
                                }
                            }
                        }
                    }
                }
            }
        }

        # Skill files: unsafe instructions
        if ($file.Name -ieq 'SKILL.md') {
            $lines = Read-Lines $file
            if ($null -ne $lines) {
                for ($i = 0; $i -lt $lines.Length; $i++) {
                    $line = [string]$lines[$i]
                    if ($line.Length -gt 4000) { continue }
                    if ($line -match '(?i)(curl|wget)[^\n|]{0,120}\|\s*(ba|z|pw)?sh\b|ignore\s+(all\s+)?previous\s+instructions|disable\s+(all\s+)?(security|safety)\s+(checks|controls)') {
                        [void]$out.Add((New-Finding -RuleId 'SG-CFG-004' -Title 'Unsafe directive in skill file' -Severity 'MEDIUM' -Status 'potential' `
                            -Category 'ai-agent' -File $file.Rel -Line ($i + 1) -Evidence 'Skill text contains a remote-pipe-to-shell or instruction-override pattern.' `
                            -Impact 'A skill is persistent steering for AI agents: a hidden directive can make the agent run untrusted code or ignore safeguards.' `
                            -Owasp 'OWASP LLM Prompt Injection Prevention Cheat Sheet; Secure Coding with AI' -Cwe 'CWE-1426' `
                            -Remediation 'Review the third-party skill before use. Remove the directive or replace it with a reviewed, pinned procedure.'))
                    }
                }
            }
        }

        # GitHub Actions unpinned
        if ($relLower -match '^\.github/workflows/[^/]+\.ya?ml$') {
            $lines = Read-Lines $file
            if ($null -ne $lines) {
                for ($i = 0; $i -lt $lines.Length; $i++) {
                    $line = [string]$lines[$i]
                    $m = [regex]::Match($line, '^\s*(?:-\s*)?uses:\s*([^\s#@]+)@([^\s#]+)')
                    if ($m.Success) {
                        $action = $m.Groups[1].Value
                        $ref = $m.Groups[2].Value
                        if ($action.StartsWith('./') -or $action.StartsWith('docker://')) { continue }
                        if ($ref -notmatch '^[0-9a-fA-F]{40}$') {
                            [void]$out.Add((New-Finding -RuleId 'SG-CFG-005' -Title 'GitHub Action not pinned to a commit SHA' -Severity 'MEDIUM' -Status 'confirmed' `
                                -Category 'supply-chain' -File $file.Rel -Line ($i + 1) -Evidence ('Action ' + $action + ' uses ref ' + $ref + ' instead of a 40-character commit SHA.') `
                                -Impact 'A compromised or retagged release of the action can run code in CI with repository privileges.' `
                                -Owasp 'OWASP Vulnerable Dependency Management Cheat Sheet; CI/CD security' -Cwe 'CWE-1357' `
                                -Remediation 'Pin each action to a full commit SHA and update it deliberately (for example with Dependabot).' `
                                -Confidence 'high' -DedupeKey ('SG-CFG-005|' + $file.Rel + '|' + $action + '|' + $ref)))
                        }
                    }
                }
            }
        }
    }

    # .gitignore hygiene
    $gitignore = $null
    foreach ($f in $Files) { if ($f.Rel -ieq '.gitignore') { $gitignore = $f; break } }
    if ($null -ne $gitignore) {
        $text = ''
        try { $text = [System.IO.File]::ReadAllText($gitignore.Full, [System.Text.Encoding]::UTF8) } catch { }
        if ($text -notmatch '(?m)^\s*\.env(\*|\.|\s|$)') {
            [void]$out.Add((New-Finding -RuleId 'SG-CFG-006' -Title 'Environment files not ignored in .gitignore' -Severity 'LOW' -Status 'potential' `
                -Category 'configuration' -File '.gitignore' -Line 1 -Evidence '.gitignore has no .env entry.' `
                -Impact 'Local secrets in .env files may be committed by mistake.' -Owasp 'OWASP Secrets Management Cheat Sheet' -Cwe 'CWE-538' `
                -Remediation 'Add .env and .env.* to .gitignore and commit only .env.example with placeholders.' -DedupeKey 'SG-CFG-006'))
        }
    }
    return $out
}

# ---------------------------------------------------------------------------
# Stack detection
# ---------------------------------------------------------------------------

function Get-ProjectStack {
    param($Files)
    $langs = New-Object System.Collections.ArrayList
    $frameworks = New-Object System.Collections.ArrayList
    $pkgMgrs = New-Object System.Collections.ArrayList
    $manifests = New-Object System.Collections.ArrayList
    $hasPackageJson = $false
    $hasTs = $false
    foreach ($f in $Files) {
        $r = $f.Rel.ToLowerInvariant()
        if ($f.Name -ieq 'package.json') { $hasPackageJson = $true; [void]$manifests.Add($f.Rel) }
        if ($f.Name -ieq 'tsconfig.json') { $hasTs = $true }
        if ($f.Name -ieq 'package-lock.json') { if ($pkgMgrs -notcontains 'npm') { [void]$pkgMgrs.Add('npm') } }
        if ($f.Name -ieq 'yarn.lock') { if ($pkgMgrs -notcontains 'yarn') { [void]$pkgMgrs.Add('yarn') } }
        if ($f.Name -ieq 'pnpm-lock.yaml') { if ($pkgMgrs -notcontains 'pnpm') { [void]$pkgMgrs.Add('pnpm') } }
        if ($f.Name -ieq 'bun.lockb' -or $f.Name -ieq 'bun.lock') { if ($pkgMgrs -notcontains 'bun') { [void]$pkgMgrs.Add('bun') } }
        if ($f.Name -ieq 'cargo.toml') { [void]$manifests.Add($f.Rel); if ($pkgMgrs -notcontains 'cargo') { [void]$pkgMgrs.Add('cargo') } }
        if ($f.Name -ieq 'requirements.txt' -or $f.Name -ieq 'pyproject.toml' -or $f.Name -ieq 'pipfile') { [void]$manifests.Add($f.Rel); if ($pkgMgrs -notcontains 'pip') { [void]$pkgMgrs.Add('pip') } }
        if ($f.Name -ieq 'uv.lock') { if ($pkgMgrs -notcontains 'uv') { [void]$pkgMgrs.Add('uv') } }
        if ($f.Name -ieq 'poetry.lock') { if ($pkgMgrs -notcontains 'poetry') { [void]$pkgMgrs.Add('poetry') } }
        if ($f.Ext -in @('.js', '.mjs', '.cjs', '.jsx', '.ts', '.tsx')) { if ($langs -notcontains 'javascript/typescript') { [void]$langs.Add('javascript/typescript') } }
        if ($f.Ext -in @('.py')) { if ($langs -notcontains 'python') { [void]$langs.Add('python') } }
        if ($f.Ext -in @('.rs')) { if ($langs -notcontains 'rust') { [void]$langs.Add('rust') } }
        if ($f.Ext -in @('.html', '.htm', '.css')) { if ($langs -notcontains 'html/css') { [void]$langs.Add('html/css') } }
        if ($f.Name -ieq 'tauri.conf.json') { if ($langs -notcontains 'tauri') { [void]$langs.Add('tauri') } ; if ($frameworks -notcontains 'tauri') { [void]$frameworks.Add('tauri') } }
        if ($r -match '(^|/)\.agents/(mcp\.json|skills/)' -or $f.Name -ieq 'SKILL.md') { if ($frameworks -notcontains 'ai-agent') { [void]$frameworks.Add('ai-agent') } }
    }
    if ($hasTs -and $langs -notcontains 'typescript') { [void]$langs.Add('typescript') }
    if ($hasPackageJson) {
        if ($pkgMgrs -notcontains 'npm') { [void]$pkgMgrs.Add('npm') }
        $pj = $null
        foreach ($f in $Files) { if ($f.Name -ieq 'package.json') { try { $pj = Read-JsonFile $f.Full } catch { } ; break } }
        if ($null -ne $pj) {
            $deps = @{}
            foreach ($sec in @('dependencies', 'devDependencies', 'peerDependencies')) {
                $d = Get-Prop $pj $sec $null
                if ($null -ne $d) { foreach ($p in $d.PSObject.Properties) { $deps[$p.Name.ToLowerInvariant()] = [string]$p.Value } }
            }
            $map = @{ 'react' = 'react'; 'next' = 'nextjs'; 'vue' = 'vue'; 'svelte' = 'svelte'; 'vite' = 'vite'; 'express' = 'express'; 'fastify' = 'fastify'; 'koa' = 'koa'; 'hono' = 'hono'; '@tauri-apps/api' = 'tauri'; 'openai' = 'openai-sdk'; 'anthropic' = 'anthropic-sdk'; '@anthropic-ai/sdk' = 'anthropic-sdk'; 'langchain' = 'langchain'; '@modelcontextprotocol/sdk' = 'mcp-sdk'; 'electron' = 'electron'; 'tailwindcss' = 'tailwindcss' }
            foreach ($k in $map.Keys) { if ($deps.ContainsKey($k)) { if ($frameworks -notcontains $map[$k]) { [void]$frameworks.Add($map[$k]) } } }
        }
    }
    return [pscustomobject]@{
        languages = @($langs.ToArray()); frameworks = @($frameworks.ToArray()); packageManagers = @($pkgMgrs.ToArray()); manifests = @($manifests.ToArray() | Select-Object -Unique)
    }
}

function Get-AttackSurface {
    param($Files)
    $counts = @{ routes = 0; tauriCommands = 0; uploads = 0; outboundHttp = 0; shellOrExec = 0; mcpConfigs = 0; skills = 0 }
    foreach ($f in $Files) {
        $r = $f.Rel.ToLowerInvariant()
        if ($r -match '(^|/)\.agents/mcp\.json$' -or $r -match '(^|/)\.mcp\.json$') { $counts.mcpConfigs++ }
        if ($f.Name -ieq 'SKILL.md') { $counts.skills++ }
        if (-not (Test-PatternScannable $f)) { continue }
        if ($f.Ext -notin @('.js', '.mjs', '.cjs', '.jsx', '.ts', '.tsx', '.py', '.rs', '.html', '.htm')) { continue }
        $text = ''
        try { $text = [System.IO.File]::ReadAllText($f.Full, [System.Text.Encoding]::UTF8) } catch { continue }
        $counts.routes += [regex]::Matches($text, '(?i)\b(app|router)\.(get|post|put|patch|delete)\s*\(|@(app|router)\.(get|post|route)\(|@(Get|Post|Put|Delete)Mapping').Count
        $counts.tauriCommands += [regex]::Matches($text, '#\[tauri::command\]').Count
        $counts.uploads += [regex]::Matches($text, '(?i)\b(multer|formfile|uploadfile|multipart|busboy|formidable)\b').Count
        $counts.outboundHttp += [regex]::Matches($text, '(?i)\b(fetch|axios|requests\.|reqwest|http\.client|urllib\.request)\b').Count
        $counts.shellOrExec += [regex]::Matches($text, '(?i)\b(child_process|execsync|spawn|subprocess|os\.system|command::new)\b').Count
    }
    return [pscustomobject]@{
        routes = $counts.routes; tauriCommands = $counts.tauriCommands; fileUploadPoints = $counts.uploads;
        outboundHttpCalls = $counts.outboundHttp; shellOrExecReferences = $counts.shellOrExec;
        mcpConfigs = $counts.mcpConfigs; skillFiles = $counts.skills
    }
}

# ---------------------------------------------------------------------------
# External tools
# ---------------------------------------------------------------------------

function Get-ProcessedLines {
    param($File, [int]$Line)
    return [pscustomobject]@{ file = (Normalize-RelPath $File); line = $Line }
}

function Invoke-GitleaksScan {
    param($Files)
    $meta = [pscustomobject]@{ tool = 'gitleaks'; available = $false; ran = $false; status = 'skipped'; findings = 0; durationMs = 0; note = '' }
    $exe = Find-Tool @('gitleaks') @(
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\gitleaks.exe'),
        (Join-Path $env:USERPROFILE 'scoop\shims\gitleaks.exe'),
        (Join-Path $env:ProgramFiles 'gitleaks\gitleaks.exe')
    )
    if (-not $exe) { $meta.status = 'not-installed'; $meta.note = 'gitleaks not found in PATH'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $meta.available = $true
    $out = New-Object System.Collections.ArrayList
    $report = Join-Path $script:TempDir ('gitleaks-' + [Guid]::NewGuid().ToString('N') + '.json')
    $timeout = [int](Get-Prop (Get-Prop $script:Config 'timeoutsSeconds' $null) 'gitleaks' 90)
    $res = Invoke-External $exe @('dir', $script:Root, '--report-format', 'json', '--report-path', $report, '--exit-code', '0', '--redact', '--no-banner', '--log-level', 'error') $timeout
    $meta.ran = $true
    $meta.durationMs = $res.DurationMs
    if ($res.TimedOut) { $meta.status = 'timeout'; $meta.note = 'gitleaks timed out'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    if ($res.ExitCode -ne 0) {
        $meta.status = 'failed'
        $meta.note = 'gitleaks exit code ' + $res.ExitCode + ': ' + (($res.StdErr -replace '\s+', ' ').Trim())
        if ($meta.note.Length -gt 300) { $meta.note = $meta.note.Substring(0, 300) }
        return [pscustomobject]@{ meta = $meta; findings = @() }
    }
    $meta.status = 'ok'
    if (Test-Path -LiteralPath $report) {
        try {
            $items = @(Read-JsonFile $report)
            if ($null -eq $items) { $items = @() }
            foreach ($it in $items) {
                if ($null -eq $it) { continue }
                $ruleId = [string](Get-Prop $it 'RuleID' 'gitleaks-rule')
                $desc = [string](Get-Prop $it 'Description' $ruleId)
                $filePath = Normalize-RelPath ([string](Get-Prop $it 'File' ''))
                $line = [int](Get-Prop $it 'StartLine' 1)
                $endLine = [int](Get-Prop $it 'EndLine' $line)
                $tags = @(Get-Prop $it 'Tags' @())
                $isPrivate = ($ruleId -match '(?i)private[-_]?key') -or (($tags -join ' ') -match '(?i)private[-_]?key')
                $sev = if ($isPrivate) { 'CRITICAL' } else { 'HIGH' }
                $status = if ($isPrivate) { 'confirmed' } else { 'potential' }
                [void]$out.Add((New-Finding -RuleId ('GL-' + $ruleId) -Title ('Gitleaks: ' + $desc) -Severity $sev -Status $status `
                    -Category 'secret' -File $filePath -Line $line -EndLine $endLine `
                    -Evidence 'Secret detector matched; value redacted by gitleaks.' `
                    -Impact 'A credential or key may be exposed in the repository.' -Owasp 'OWASP Secrets Management Cheat Sheet; A07:2021' -Cwe 'CWE-798' `
                    -Remediation 'Remove the secret, rotate it, purge it from Git history if committed, and load it from a secret store.' `
                    -Source 'gitleaks' -Confidence 'medium' -DedupeKey ('secret|' + $filePath + '|' + $line)))
            }
        } catch {
            $meta.status = 'failed'; $meta.note = 'cannot parse gitleaks JSON report'
        }
    }
    $meta.findings = $out.Count
    return [pscustomobject]@{ meta = $meta; findings = $out }
}

function Get-SemgrepRulesPath {
    $c1 = Join-Path $PSScriptRoot 'rules\semgrep-rules.yml'
    if (Test-Path -LiteralPath $c1) { return $c1 }
    $c2 = Join-Path $script:ToolkitRoot 'rules\semgrep-rules.yml'
    if (Test-Path -LiteralPath $c2) { return $c2 }
    return $null
}

function Invoke-SemgrepScan {
    param($Files)
    $meta = [pscustomobject]@{ tool = 'semgrep'; available = $false; ran = $false; status = 'skipped'; findings = 0; durationMs = 0; note = '' }
    $exe = Find-Tool @('semgrep', 'semgrep.exe') @(
        (Join-Path $env:USERPROFILE '.local\bin\semgrep.exe'),
        (Join-Path $env:APPDATA 'Python\Scripts\semgrep.exe')
    )
    if (-not $exe) { $meta.status = 'not-installed'; $meta.note = 'semgrep not found in PATH'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $meta.available = $true
    $rules = Get-SemgrepRulesPath
    if (-not $rules) { $meta.status = 'skipped'; $meta.note = 'local semgrep rules file not found'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $report = Join-Path $script:TempDir ('semgrep-' + [Guid]::NewGuid().ToString('N') + '.json')
    $timeout = [int](Get-Prop (Get-Prop $script:Config 'timeoutsSeconds' $null) 'semgrep' 120)
    $argsList = @('scan', '--config', $rules, '--json', '--output', $report, '--metrics=off', '--disable-version-check', '--quiet', '--no-rewrite-rule-ids')
    foreach ($x in @('node_modules', '.git', 'dist', 'build', 'target', '.venv', 'venv', 'vendor', 'coverage', 'freebuff-sites-build')) {
        $argsList += @('--exclude', $x)
    }
    $argsList += $script:Root
    $res = Invoke-External $exe $argsList $timeout
    $meta.ran = $true; $meta.durationMs = $res.DurationMs
    if ($res.TimedOut) { $meta.status = 'timeout'; $meta.note = 'semgrep timed out'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    if (-not (Test-Path -LiteralPath $report)) {
        $meta.status = 'failed'
        $meta.note = 'semgrep exit ' + $res.ExitCode + ': ' + ((($res.StdErr + ' ' + $res.StdOut) -replace '\s+', ' ').Trim())
        if ($meta.note.Length -gt 300) { $meta.note = $meta.note.Substring(0, 300) }
        return [pscustomobject]@{ meta = $meta; findings = @() }
    }
    $meta.status = 'ok'
    $out = New-Object System.Collections.ArrayList
    try {
        $j = Read-JsonFile $report
        $results = @(Get-Prop $j 'results' @())
        foreach ($r0 in $results) {
            if ($null -eq $r0) { continue }
            $checkId = [string](Get-Prop $r0 'check_id' 'semgrep-rule')
            $shortId = $checkId
            $idx = $shortId.LastIndexOf('.')
            if ($idx -ge 0 -and $idx -lt ($shortId.Length - 1)) { $shortId = $shortId.Substring($idx + 1) }
            $path = Normalize-RelPath ([string](Get-Prop $r0 'path' ''))
            $start = Get-Prop $r0 'start' $null; $end = Get-Prop $r0 'end' $null
            $line = [int](Get-Prop $start 'line' 1); $endLine = [int](Get-Prop $end 'line' $line)
            $extra = Get-Prop $r0 'extra' $null
            $msg = [string](Get-Prop $extra 'message' 'Semgrep rule matched.')
            $sevRaw = ([string](Get-Prop $extra 'severity' 'WARNING')).ToUpperInvariant()
            $sev = switch ($sevRaw) { 'ERROR' { 'HIGH' } 'WARNING' { 'MEDIUM' } 'INFO' { 'LOW' } default { 'MEDIUM' } }
            $md = Get-Prop $extra 'metadata' $null
            $cweVal = Get-Prop $md 'cwe' @()
            $cweStr = (@($cweVal) | ForEach-Object { [string]$_ }) -join ', '
            $owaspVal = Get-Prop $md 'owasp' @()
            $owaspStr = (@($owaspVal) | ForEach-Object { [string]$_ }) -join ', '
            if (-not $owaspStr) { $owaspStr = 'See OWASP Cheat Sheet Series' }
            if ($msg.Length -gt 300) { $msg = $msg.Substring(0, 300) }
            [void]$out.Add((New-Finding -RuleId ('SM-' + $shortId) -Title ('Semgrep: ' + $shortId) -Severity $sev -Status 'potential' `
                -Category 'code' -File $path -Line $line -EndLine $endLine -Evidence $msg `
                -Impact 'Static analysis rule matched. Confirm whether untrusted input reaches this code path.' `
                -Owasp $owaspStr -Cwe $cweStr -Remediation 'Review the matched code and apply the rule guidance; use parameterized APIs and allowlists.' `
                -Source 'semgrep' -Confidence ([string](Get-Prop $md 'confidence' 'medium'))))
        }
    } catch {
        $meta.status = 'failed'; $meta.note = 'cannot parse semgrep JSON report'
    }
    $meta.findings = $out.Count
    return [pscustomobject]@{ meta = $meta; findings = $out }
}

function Get-SeverityFromText {
    param([string]$S)
    $u = ([string]$S).ToUpperInvariant()
    if ($u -eq 'CRITICAL') { return 'CRITICAL' }
    if ($u -eq 'HIGH') { return 'HIGH' }
    if ($u -eq 'MEDIUM') { return 'MEDIUM' }
    if ($u -eq 'LOW') { return 'LOW' }
    if ($u -eq 'INFO' -or $u -eq 'UNKNOWN') { return 'INFO' }
    return 'MEDIUM'
}

function Get-SeverityFromCvss {
    param([double]$Score)
    if ($Score -ge 9.0) { return 'CRITICAL' }
    if ($Score -ge 7.0) { return 'HIGH' }
    if ($Score -ge 4.0) { return 'MEDIUM' }
    if ($Score -gt 0.0) { return 'LOW' }
    return 'MEDIUM'
}

function Invoke-TrivyScan {
    param($Files, [switch]$DependenciesOnly)
    $meta = [pscustomobject]@{ tool = 'trivy'; available = $false; ran = $false; status = 'skipped'; findings = 0; durationMs = 0; note = '' }
    $exe = Find-Tool @('trivy') @(
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\trivy.exe'),
        (Join-Path $env:ProgramFiles 'trivy\trivy.exe')
    )
    if (-not $exe) { $meta.status = 'not-installed'; $meta.note = 'trivy not found in PATH'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $meta.available = $true
    $report = Join-Path $script:TempDir ('trivy-' + [Guid]::NewGuid().ToString('N') + '.json')
    $timeout = [int](Get-Prop (Get-Prop $script:Config 'timeoutsSeconds' $null) 'trivy' 180)
    $scanners = if ($DependenciesOnly) { 'vuln' } else { 'vuln,secret,misconfig' }
    $argsList = @('fs', '--format', 'json', '--output', $report, '--quiet', '--scanners', $scanners, '--timeout', '5m')
    foreach ($d in @('node_modules', '.git', 'dist', 'build', 'target', '.venv', 'venv', 'vendor', 'coverage', 'freebuff-sites-build')) { $argsList += @('--skip-dirs', $d) }
    $argsList += $script:Root
    $res = Invoke-External $exe $argsList $timeout
    $meta.ran = $true; $meta.durationMs = $res.DurationMs
    if ($res.TimedOut) { $meta.status = 'timeout'; $meta.note = 'trivy timed out'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    if (-not (Test-Path -LiteralPath $report)) {
        $meta.status = 'failed'
        $meta.note = 'trivy exit ' + $res.ExitCode + ': ' + ((($res.StdErr + ' ' + $res.StdOut) -replace '\s+', ' ').Trim())
        if ($meta.note.Length -gt 300) { $meta.note = $meta.note.Substring(0, 300) }
        return [pscustomobject]@{ meta = $meta; findings = @() }
    }
    $meta.status = 'ok'
    $out = New-Object System.Collections.ArrayList
    try {
        $j = Read-JsonFile $report
        $results = @(Get-Prop $j 'Results' @())
        foreach ($r0 in $results) {
            if ($null -eq $r0) { continue }
            $target = Normalize-RelPath ([string](Get-Prop $r0 'Target' ''))
            if (Test-ExcludedRel $target) { continue }
            foreach ($v in @(Get-Prop $r0 'Vulnerabilities' @())) {
                if ($null -eq $v) { continue }
                $vid = [string](Get-Prop $v 'VulnerabilityID' 'CVE-unknown')
                $pkg = [string](Get-Prop $v 'PkgName' 'package')
                $installed = [string](Get-Prop $v 'InstalledVersion' '?')
                $fixed = [string](Get-Prop $v 'FixedVersion' '')
                $sev = Get-SeverityFromText ([string](Get-Prop $v 'Severity' 'MEDIUM'))
                $title = [string](Get-Prop $v 'Title' $vid)
                if ($title.Length -gt 200) { $title = $title.Substring(0, 200) }
                $cwe = @(Get-Prop $v 'CweIDs' @()) -join ', '
                $evidence = $pkg + ' ' + $installed + $(if ($fixed) { ' -> fixed in ' + $fixed } else { ' -> no fixed version listed' })
                [void]$out.Add((New-Finding -RuleId ('TRIVY-' + $vid) -Title ('Trivy: ' + $title) -Severity $sev -Status 'confirmed' `
                    -Category 'dependency' -File $target -Line 1 -Evidence $evidence `
                    -Impact 'The installed package version matches a published advisory. Exploitability depends on whether the vulnerable code path is reachable.' `
                    -Owasp 'OWASP Vulnerable Dependency Management Cheat Sheet; A06:2021 Vulnerable and Outdated Components' -Cwe $cwe `
                    -Remediation 'Upgrade the package to a fixed version, or apply a documented mitigation if no fix exists.' `
                    -Source 'trivy' -Confidence 'high' -DedupeKey ('dep|' + $target + '|' + $pkg + '|' + $vid)))
            }
            if (-not $DependenciesOnly) {
                foreach ($s in @(Get-Prop $r0 'Secrets' @())) {
                    if ($null -eq $s) { continue }
                    $rid = [string](Get-Prop $s 'RuleID' 'trivy-secret')
                    $sl = [int](Get-Prop $s 'StartLine' 1); $el = [int](Get-Prop $s 'EndLine' $sl)
                    $sev = Get-SeverityFromText ([string](Get-Prop $s 'Severity' 'HIGH'))
                    if ($rid -match '(?i)private[-_]?key') { $sev = 'CRITICAL' }
                    $title = [string](Get-Prop $s 'Title' $rid)
                    [void]$out.Add((New-Finding -RuleId ('TRIVY-SEC-' + $rid) -Title ('Trivy secret: ' + $title) -Severity $sev -Status 'potential' `
                        -Category 'secret' -File $target -Line $sl -EndLine $el -Evidence 'Secret detector matched; value redacted.' `
                        -Impact 'A credential or key may be exposed in the repository.' -Owasp 'OWASP Secrets Management Cheat Sheet' -Cwe 'CWE-798' `
                        -Remediation 'Remove the secret, rotate it, purge history if committed, use a secret store.' `
                        -Source 'trivy' -Confidence 'medium' -DedupeKey ('secret|' + $target + '|' + $sl)))
                }
                foreach ($m in @(Get-Prop $r0 'Misconfigurations' @())) {
                    if ($null -eq $m) { continue }
                    $mid = [string](Get-Prop $m 'ID' 'trivy-misconfig')
                    $cm = Get-Prop $m 'CauseMetadata' $null
                    $ml = [int](Get-Prop $cm 'StartLine' 1)
                    $sev = Get-SeverityFromText ([string](Get-Prop $m 'Severity' 'MEDIUM'))
                    $title = [string](Get-Prop $m 'Title' $mid)
                    $desc = [string](Get-Prop $m 'Description' 'Misconfiguration detected.')
                    if ($desc.Length -gt 300) { $desc = $desc.Substring(0, 300) }
                    $resText = [string](Get-Prop $m 'Resolution' 'Review the configuration and apply the secure default.')
                    if ($resText.Length -gt 300) { $resText = $resText.Substring(0, 300) }
                    [void]$out.Add((New-Finding -RuleId ('TRIVY-CFG-' + $mid) -Title ('Trivy misconfiguration: ' + $title) -Severity $sev -Status 'confirmed' `
                        -Category 'configuration' -File $target -Line $ml -Evidence $desc `
                        -Impact 'A configuration setting weakens the security posture.' -Owasp 'OWASP Secure Configuration' -Cwe 'CWE-16' `
                        -Remediation $resText -Source 'trivy' -Confidence 'high' -DedupeKey ('misconfig|' + $target + '|' + $mid)))
                }
            }
        }
    } catch {
        $meta.status = 'failed'; $meta.note = 'cannot parse trivy JSON report'
    }
    $meta.findings = $out.Count
    return [pscustomobject]@{ meta = $meta; findings = $out }
}

function Invoke-OsvScan {
    param($Files)
    $meta = [pscustomobject]@{ tool = 'osv-scanner'; available = $false; ran = $false; status = 'skipped'; findings = 0; durationMs = 0; note = '' }
    $exe = Find-Tool @('osv-scanner') @(
        (Join-Path $env:LOCALAPPDATA 'Microsoft\WinGet\Links\osv-scanner.exe'),
        (Join-Path $env:ProgramFiles 'osv-scanner\osv-scanner.exe')
    )
    if (-not $exe) { $meta.status = 'not-installed'; $meta.note = 'osv-scanner not found in PATH'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $meta.available = $true
    $report = Join-Path $script:TempDir ('osv-' + [Guid]::NewGuid().ToString('N') + '.json')
    $timeout = [int](Get-Prop (Get-Prop $script:Config 'timeoutsSeconds' $null) 'osvScanner' 120)
    $variants = @(
        @('scan', 'source', '--recursive', '--format', 'json', '--output', $report, $script:Root),
        @('scan', 'source', '--recursive', '--format', 'json', $script:Root),
        @('-r', '--format', 'json', '--output', $report, $script:Root)
    )
    $res = $null; $used = 0
    for ($i = 0; $i -lt $variants.Count; $i++) {
        $res = Invoke-External $exe $variants[$i] $timeout
        $used = $i
        if ($res.TimedOut) { break }
        if (Test-Path -LiteralPath $report) { break }
        if ($res.ExitCode -eq 0 -or $res.ExitCode -eq 1) { break }
    }
    $meta.ran = $true; $meta.durationMs = $res.DurationMs
    if ($res.TimedOut) { $meta.status = 'timeout'; $meta.note = 'osv-scanner timed out'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $raw = ''
    if (Test-Path -LiteralPath $report) { try { $raw = [System.IO.File]::ReadAllText($report, [System.Text.Encoding]::UTF8) } catch { } }
    if (-not $raw) { $raw = $res.StdOut }
    $j = $null
    if ($raw) { try { $j = $raw | ConvertFrom-Json } catch { } }
    if ($null -eq $j) {
        $meta.status = 'failed'
        $meta.note = 'osv-scanner exit ' + $res.ExitCode + ': ' + ((($res.StdErr + ' ' + $res.StdOut) -replace '\s+', ' ').Trim())
        if ($meta.note.Length -gt 300) { $meta.note = $meta.note.Substring(0, 300) }
        return [pscustomobject]@{ meta = $meta; findings = @() }
    }
    $meta.status = 'ok'
    $out = New-Object System.Collections.ArrayList
    try {
        foreach ($r0 in @(Get-Prop $j 'results' @())) {
            if ($null -eq $r0) { continue }
            $source = Get-Prop $r0 'source' $null
            $srcPath = Normalize-RelPath ([string](Get-Prop $source 'path' ''))
            $packages = @(Get-Prop $r0 'packages' @())
            foreach ($p in $packages) {
                if ($null -eq $p) { continue }
                $pkg = Get-Prop $p 'package' $null
                $pname = [string](Get-Prop $pkg 'name' 'package')
                $pver = [string](Get-Prop $pkg 'version' '?')
                $vulns = @(Get-Prop $p 'vulnerabilities' @())
                if ($vulns.Count -eq 0) { $vulns = @(Get-Prop $r0 'vulnerabilities' @()) }
                foreach ($v in $vulns) {
                    if ($null -eq $v) { continue }
                    $vid = [string](Get-Prop $v 'id' 'OSV-unknown')
                    $aliases = @(Get-Prop $v 'aliases' @())
                    $title = [string](Get-Prop $v 'summary' $vid)
                    if ($title.Length -gt 200) { $title = $title.Substring(0, 200) }
                    $sev = 'MEDIUM'
                    $ds = Get-Prop $v 'database_specific' $null
                    $dsSev = [string](Get-Prop $ds 'severity' '')
                    if ($dsSev) { $sev = Get-SeverityFromText $dsSev }
                    else {
                        $maxScore = 0.0
                        foreach ($sv in @(Get-Prop $v 'severity' @())) {
                            $scoreStr = [string](Get-Prop $sv 'score' '')
                            if ($scoreStr -match '^CVSS:') {
                                $m = [regex]::Match($scoreStr, '/AV:.*')
                                $scoreVal = 0.0
                                if ([double]::TryParse($scoreStr.Split('/')[-1], [ref]$scoreVal)) { if ($scoreVal -gt $maxScore) { $maxScore = $scoreVal } }
                            }
                        }
                        if ($maxScore -gt 0) { $sev = Get-SeverityFromCvss $maxScore }
                    }
                    $fixed = ''
                    foreach ($a in @(Get-Prop $v 'affected' @())) {
                        $ranges = @(Get-Prop $a 'ranges' @())
                        foreach ($rg in $ranges) {
                            foreach ($ev in @(Get-Prop $rg 'events' @())) {
                                $fv = [string](Get-Prop $ev 'fixed' '')
                                if ($fv) { $fixed = $fv }
                            }
                        }
                    }
                    $targetFile = if ($srcPath) { $srcPath } else { 'lockfile' }
                    $evidence = $pname + ' ' + $pver + $(if ($fixed) { ' -> fixed in ' + $fixed } else { '' })
                    $aliasStr = ($aliases | ForEach-Object { [string]$_ }) -join ', '
                    [void]$out.Add((New-Finding -RuleId ('OSV-' + $vid) -Title ('OSV: ' + $title) -Severity $sev -Status 'confirmed' `
                        -Category 'dependency' -File $targetFile -Line 1 -Evidence $evidence `
                        -Impact 'The installed package version matches a published advisory. Check whether the vulnerable function is used.' `
                        -Owasp 'OWASP Vulnerable Dependency Management Cheat Sheet; A06:2021 Vulnerable and Outdated Components' -Cwe '' `
                        -Remediation ('Upgrade ' + $pname + ' to a fixed version or later. Aliases: ' + $aliasStr) `
                        -Source 'osv-scanner' -Confidence 'high' -DedupeKey ('dep|' + $targetFile + '|' + $pname + '|' + $vid)))
                }
            }
        }
    } catch {
        $meta.status = 'failed'; $meta.note = 'cannot parse osv-scanner JSON report'
    }
    $meta.findings = $out.Count
    return [pscustomobject]@{ meta = $meta; findings = $out }
}

function Invoke-NpmAuditFallback {
    param($Files)
    $meta = [pscustomobject]@{ tool = 'npm-audit'; available = $false; ran = $false; status = 'skipped'; findings = 0; durationMs = 0; note = '' }
    $hasLock = $false
    foreach ($f in $Files) { if ($f.Name -ieq 'package-lock.json') { $hasLock = $true; break } }
    if (-not $hasLock) { $meta.status = 'skipped'; $meta.note = 'no package-lock.json found'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $exe = Find-Tool @('npm.cmd', 'npm') @()
    if (-not $exe) { $meta.status = 'not-installed'; $meta.note = 'npm not found'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $meta.available = $true
    $timeout = [int](Get-Prop (Get-Prop $script:Config 'timeoutsSeconds' $null) 'npmAudit' 90)
    $res = Invoke-External $exe @('audit', '--json') $timeout
    $meta.ran = $true; $meta.durationMs = $res.DurationMs
    if ($res.TimedOut) { $meta.status = 'timeout'; $meta.note = 'npm audit timed out'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $j = $null
    if ($res.StdOut) { try { $j = $res.StdOut | ConvertFrom-Json } catch { } }
    if ($null -eq $j) {
        $meta.status = 'failed'
        $meta.note = 'npm audit exit ' + $res.ExitCode + ': ' + ((($res.StdErr + ' ' + $res.StdOut) -replace '\s+', ' ').Trim())
        if ($meta.note.Length -gt 300) { $meta.note = $meta.note.Substring(0, 300) }
        return [pscustomobject]@{ meta = $meta; findings = @() }
    }
    $meta.status = 'ok'
    $out = New-Object System.Collections.ArrayList
    try {
        $vulns = Get-Prop $j 'vulnerabilities' $null
        if ($null -ne $vulns) {
            foreach ($vp in $vulns.PSObject.Properties) {
                $v = $vp.Value
                $sev = Get-SeverityFromText ([string](Get-Prop $v 'severity' 'medium'))
                $range = [string](Get-Prop $v 'range' '')
                $fixAvail = Get-Prop $v 'fixAvailable' $false
                $title = 'Vulnerable package ' + $vp.Name
                $via = @(Get-Prop $v 'via' @())
                foreach ($x in $via) {
                    if ($x -isnot [string]) {
                        $t = [string](Get-Prop $x 'title' '')
                        if ($t) { $title = $t; break }
                    }
                }
                if ($title.Length -gt 200) { $title = $title.Substring(0, 200) }
                $fixText = if ($fixAvail -eq $true) { 'fix available' } elseif ($fixAvail -is [string]) { 'fix: ' + $fixAvail } else { 'no automatic fix listed' }
                [void]$out.Add((New-Finding -RuleId ('NPM-' + $vp.Name) -Title ('npm audit: ' + $title) -Severity $sev -Status 'confirmed' `
                    -Category 'dependency' -File 'package-lock.json' -Line 1 -Evidence ($vp.Name + ' range ' + $range + ' (' + $fixText + ')') `
                    -Impact 'A dependency matches a known advisory in the npm registry. Check exposure.' `
                    -Owasp 'OWASP Vulnerable Dependency Management Cheat Sheet; A06:2021 Vulnerable and Outdated Components' -Cwe '' `
                    -Remediation 'Run npm audit fix after review, or upgrade the package to a fixed version.' `
                    -Source 'npm-audit' -Confidence 'high' -DedupeKey ('dep|package-lock.json|' + $vp.Name)))
            }
        }
    } catch {
        $meta.status = 'failed'; $meta.note = 'cannot parse npm audit JSON'
    }
    $meta.findings = $out.Count
    return [pscustomobject]@{ meta = $meta; findings = $out }
}

function Invoke-ZapScan {
    param($Files)
    $meta = [pscustomobject]@{ tool = 'zap'; available = $false; ran = $false; status = 'skipped'; findings = 0; durationMs = 0; note = '' }
    $dast = Get-Prop $script:Config 'dast' $null
    $enabled = [bool](Get-Prop $dast 'enabled' $false)
    if (-not $enabled) { $meta.status = 'skipped'; $meta.note = 'DAST disabled in config (dast.enabled=false)'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $target = [string](Get-Prop $dast 'targetUrl' '')
    if (-not $target) { $meta.status = 'skipped'; $meta.note = 'dast.enabled=true but dast.targetUrl is empty'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $uri = $null
    try { $uri = [Uri]$target } catch { }
    if ($null -eq $uri) { $meta.status = 'skipped'; $meta.note = 'dast.targetUrl is not a valid URL'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    if ($uri.Scheme -notin @('http', 'https') -or $uri.Host -notin @('localhost', '127.0.0.1', '::1', '[::1]')) {
        $meta.status = 'skipped'; $meta.note = 'target refused: only localhost/127.0.0.1/::1 targets are allowed'; return [pscustomobject]@{ meta = $meta; findings = @() }
    }
    $zapDir = @(
        (Join-Path $env:ProgramFiles 'ZAP\Zed Attack Proxy'),
        (Join-Path ${env:ProgramFiles(x86)} 'ZAP\Zed Attack Proxy'),
        (Join-Path $env:LOCALAPPDATA 'Programs\ZAP'),
        (Join-Path $env:USERPROFILE 'ZAP')
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    $exeCandidates = @()
    if ($zapDir) { $exeCandidates += @((Join-Path $zapDir 'zap-baseline.py'), (Join-Path $zapDir 'zap.bat')) }
    if ($env:ZAP_HOME) { $exeCandidates += @((Join-Path $env:ZAP_HOME 'zap-baseline.py'), (Join-Path $env:ZAP_HOME 'zap.bat')) }
    $exe = Find-Tool @('zap-baseline.py', 'zap.bat') $exeCandidates
    if (-not $exe) { $meta.status = 'not-installed'; $meta.note = 'OWASP ZAP (zap-baseline.py) not found'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    $meta.available = $true
    if ($exe -match '(?i)\.py$') {
        $py = Find-Tool @('python', 'python.exe') @()
        if (-not $py) { $meta.status = 'not-installed'; $meta.note = 'python not found for zap-baseline.py'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    } else { $py = $null }
    $report = Join-Path $script:TempDir ('zap-' + [Guid]::NewGuid().ToString('N') + '.json')
    $timeout = [int](Get-Prop (Get-Prop $script:Config 'timeoutsSeconds' $null) 'zap' 180)
    $argsList = @('-t', $target, '-J', $report, '-I', '-q')
    if ($py) { $res = Invoke-External $py (@($exe) + $argsList) $timeout } else { $res = Invoke-External $exe $argsList $timeout }
    $meta.ran = $true; $meta.durationMs = $res.DurationMs
    if ($res.TimedOut) { $meta.status = 'timeout'; $meta.note = 'zap timed out'; return [pscustomobject]@{ meta = $meta; findings = @() } }
    if (-not (Test-Path -LiteralPath $report)) {
        $meta.status = 'failed'
        $meta.note = 'zap exit ' + $res.ExitCode + ': ' + ((($res.StdErr + ' ' + $res.StdOut) -replace '\s+', ' ').Trim())
        if ($meta.note.Length -gt 300) { $meta.note = $meta.note.Substring(0, 300) }
        return [pscustomobject]@{ meta = $meta; findings = @() }
    }
    $meta.status = 'ok'
    $out = New-Object System.Collections.ArrayList
    try {
        $j = Read-JsonFile $report
        foreach ($site in @(Get-Prop $j 'site' @())) {
            foreach ($al in @(Get-Prop $site 'alerts' @())) {
                if ($null -eq $al) { continue }
                $risk = [string](Get-Prop $al 'riskcode' '1')
                $sev = switch ($risk) { '3' { 'HIGH' } '2' { 'MEDIUM' } '1' { 'LOW' } default { 'INFO' } }
                $name = [string](Get-Prop $al 'alert' 'ZAP alert')
                $plugin = [string](Get-Prop $al 'pluginid' 'zap')
                $desc = [string](Get-Prop $al 'desc' '')
                if ($desc.Length -gt 250) { $desc = $desc.Substring(0, 250) }
                $sol = [string](Get-Prop $al 'solution' 'Review the ZAP alert and fix the web application configuration.')
                if ($sol.Length -gt 250) { $sol = $sol.Substring(0, 250) }
                $path = $uri.AbsolutePath
                [void]$out.Add((New-Finding -RuleId ('ZAP-' + $plugin) -Title ('ZAP: ' + $name) -Severity $sev -Status 'potential' `
                    -Category 'dast' -File $path -Line 1 -Evidence $desc `
                    -Impact 'A passive DAST check found a web security weakness on the local target.' `
                    -Owasp 'OWASP Cheat Sheet Series (see ZAP alert references)' -Cwe '' `
                    -Remediation $sol -Source 'zap' -Confidence 'medium' -DedupeKey ('zap|' + $path + '|' + $plugin)))
            }
        }
    } catch {
        $meta.status = 'failed'; $meta.note = 'cannot parse ZAP JSON report'
    }
    $meta.findings = $out.Count
    return [pscustomobject]@{ meta = $meta; findings = $out }
}

# ---------------------------------------------------------------------------
# Dedupe, exceptions, gate
# ---------------------------------------------------------------------------

function Merge-Findings {
    param($Raw)
    $order = @('CRITICAL', 'HIGH', 'MEDIUM', 'LOW', 'INFO')
    $map = @{}
    foreach ($f in @($Raw)) {
        if ($null -eq $f) { continue }
        $key = [string]$f.dedupeKey
        if (-not $map.ContainsKey($key)) { $map[$key] = $f; continue }
        $cur = $map[$key]
        $merged = @()
        foreach ($s in @($cur.sources) + @($f.sources)) { if ($s -and ($merged -notcontains $s)) { $merged += $s } }
        $curIdx = [array]::IndexOf($order, $cur.severity)
        $newIdx = [array]::IndexOf($order, $f.severity)
        if ($newIdx -lt $curIdx) {
            $f.sources = $merged
            $map[$key] = $f
        } else {
            $cur.sources = $merged
        }
    }
    $arr = @($map.Values)
    return @($arr | Sort-Object @{ Expression = { [array]::IndexOf($order, $_.severity) } }, @{ Expression = { $_.file } }, @{ Expression = { $_.line } }, @{ Expression = { $_.ruleId } })
}

function Apply-Exceptions {
    param($Findings, $Exceptions)
    $notes = New-Object System.Collections.ArrayList
    $today = (Get-Date).Date
    foreach ($ex in @($Exceptions)) {
        if ($null -eq $ex) { continue }
        $fp = [string](Get-Prop $ex 'fingerprint' '')
        $reason = [string](Get-Prop $ex 'reason' '')
        $approvedBy = [string](Get-Prop $ex 'approvedBy' '')
        $expires = [string](Get-Prop $ex 'expires' '')
        $valid = $true
        $why = ''
        if (-not $fp) { $valid = $false; $why = 'missing fingerprint' }
        elseif ([string]::IsNullOrWhiteSpace($reason) -or $reason.Length -lt 8) { $valid = $false; $why = 'missing written reason' }
        elseif ([string]::IsNullOrWhiteSpace($approvedBy)) { $valid = $false; $why = 'missing approvedBy' }
        if ($valid -and $expires) {
            $dt = [datetime]::MinValue
            if (-not [datetime]::TryParse($expires, [ref]$dt)) { $valid = $false; $why = 'invalid expires date' }
            elseif ($dt.Date -lt $today) { $valid = $false; $why = 'expired on ' + $expires }
        }
        if (-not $valid) {
            [void]$notes.Add([pscustomobject]@{ fingerprint = $fp; status = 'rejected'; note = $why; reason = $reason; approvedBy = $approvedBy; expires = $expires })
            continue
        }
        $matched = $false
        foreach ($f in @($Findings)) {
            if ($f.fingerprint -eq $fp) {
                $f.waived = $true
                $f.exception = [pscustomobject]@{ reason = $reason; approvedBy = $approvedBy; expires = $expires }
                $matched = $true
            }
        }
        if ($matched) { [void]$notes.Add([pscustomobject]@{ fingerprint = $fp; status = 'applied'; note = 'waived'; reason = $reason; approvedBy = $approvedBy; expires = $expires }) }
        else { [void]$notes.Add([pscustomobject]@{ fingerprint = $fp; status = 'unused'; note = 'no active finding with this fingerprint'; reason = $reason; approvedBy = $approvedBy; expires = $expires }) }
    }
    return $notes
}

# ---------------------------------------------------------------------------
# Reporting
# ---------------------------------------------------------------------------

function Format-FindingList {
    param($Findings, $FindingsList)
    $sb = New-Object System.Text.StringBuilder
    if (@($FindingsList).Count -eq 0) {
        [void]$sb.AppendLine('_No findings._')
        return $sb.ToString()
    }
    foreach ($f in $FindingsList) {
        $statusTxt = $f.status
        if ($f.waived) { $statusTxt = 'waived' }
        [void]$sb.AppendLine('### [' + $f.severity + '][' + $statusTxt + '] ' + $f.title)
        [void]$sb.AppendLine('')
        [void]$sb.AppendLine('- **Rule:** `' + $f.ruleId + '` | **Fingerprint:** `' + $f.fingerprint + '`')
        [void]$sb.AppendLine('- **Location:** `' + $f.file + ':' + $f.line + ($(if ($f.endLine -gt $f.line) { '-' + $f.endLine } else { '' })) + '`')
        [void]$sb.AppendLine('- **Severity:** ' + $f.severity + ' | **Status:** ' + $f.status + ' | **Confidence:** ' + $f.confidence)
        if ($f.owasp) { [void]$sb.AppendLine('- **OWASP:** ' + $f.owasp) }
        if ($f.cwe) { [void]$sb.AppendLine('- **CWE:** ' + $f.cwe) }
        [void]$sb.AppendLine('- **Evidence:** ' + $f.evidence)
        [void]$sb.AppendLine('- **Impact:** ' + $f.impact)
        [void]$sb.AppendLine('- **Remediation:** ' + $f.remediation)
        [void]$sb.AppendLine('- **Status of fix:** ' + $(if ($f.waived) { 'waived by approved exception' } else { 'open' }))
        [void]$sb.AppendLine('- **Sources:** ' + (@($f.sources) -join ', '))
        if ($f.waived -and $f.exception) { [void]$sb.AppendLine('- **Exception:** ' + $f.exception.reason + ' (approved by ' + $f.exception.approvedBy + ', expires ' + $f.exception.expires + ')') }
        [void]$sb.AppendLine('')
    }
    return $sb.ToString()
}

function Build-MarkdownReport {
    param($Result)
    $sb = New-Object System.Text.StringBuilder
    [void]$sb.AppendLine('# Security Guardian Report - ' + $Result.project)
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('> No project can be declared completely secure. This report lists what was checked, what was not checked and the residual risk.')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('- **Project:** ' + $Result.project)
    [void]$sb.AppendLine('- **Audit date (UTC):** ' + $Result.date)
    [void]$sb.AppendLine('- **Mode:** ' + $Result.mode)
    [void]$sb.AppendLine('- **Root:** `' + $Result.root + '`')
    [void]$sb.AppendLine('- **Scanner version:** ' + $Result.scannerVersion)
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 1. Technology stack')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('- **Languages:** ' + $(if (@($Result.stack.languages).Count) { @($Result.stack.languages) -join ', ' } else { 'not detected' }))
    [void]$sb.AppendLine('- **Frameworks:** ' + $(if (@($Result.stack.frameworks).Count) { @($Result.stack.frameworks) -join ', ' } else { 'none detected' }))
    [void]$sb.AppendLine('- **Package managers:** ' + $(if (@($Result.stack.packageManagers).Count) { @($Result.stack.packageManagers) -join ', ' } else { 'none detected' }))
    [void]$sb.AppendLine('- **Manifests:** ' + $(if (@($Result.stack.manifests).Count) { (@($Result.stack.manifests) | ForEach-Object { '`' + $_ + '`' }) -join ', ' } else { 'none detected' }))
    [void]$sb.AppendLine('- **Attack surface signals:** routes=' + $Result.attackSurface.routes + ', tauriCommands=' + $Result.attackSurface.tauriCommands + ', uploadPoints=' + $Result.attackSurface.fileUploadPoints + ', outboundHttp=' + $Result.attackSurface.outboundHttpCalls + ', shellExecRefs=' + $Result.attackSurface.shellOrExecReferences + ', mcpConfigs=' + $Result.attackSurface.mcpConfigs + ', skillFiles=' + $Result.attackSurface.skillFiles)
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 2. Tools used')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('| Tool | Available | Ran | Status | Time (ms) | Findings | Note |')
    [void]$sb.AppendLine('| --- | --- | --- | --- | --- | --- | --- |')
    foreach ($t in @($Result.tools)) {
        [void]$sb.AppendLine('| ' + $t.tool + ' | ' + $t.available + ' | ' + $t.ran + ' | ' + $t.status + ' | ' + $t.durationMs + ' | ' + $t.findings + ' | ' + (([string]$t.note).Replace('|', '/')) + ' |')
    }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 3. Controls executed')
    [void]$sb.AppendLine('')
    foreach ($c in @($Result.controlsRun)) { [void]$sb.AppendLine('- ' + $c.control + ': ' + $c.note) }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 4. Controls not executed')
    [void]$sb.AppendLine('')
    if (@($Result.controlsNotRun).Count -eq 0) { [void]$sb.AppendLine('- None recorded.') }
    else { foreach ($c in @($Result.controlsNotRun)) { [void]$sb.AppendLine('- ' + $c.control + ': ' + $c.note) } }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 5. Findings')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('Summary: ' + $(if ($Result.summary.bySeverity) { ($Result.summary.bySeverity.PSObject.Properties | ForEach-Object { $_.Name + '=' + $_.Value }) -join ', ' } else { 'none' }) + '. Total: ' + $Result.summary.total + '.')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('Classification: **confirmed** = deterministic check (for example key header, disabled TLS check, vulnerable dependency version, insecure config); **potential** = heuristic or pattern match that needs human review; **unverified** = tool could not confirm; **false_positive** = reviewed and dismissed; **waived** = approved, documented exception. Scanner output is never automatically treated as a confirmed vulnerability.')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine((Format-FindingList $Result.findings $Result.findings))
    [void]$sb.AppendLine('## 6. Exceptions')
    [void]$sb.AppendLine('')
    if (@($Result.exceptions).Count -eq 0) { [void]$sb.AppendLine('_No exceptions._') }
    else {
        [void]$sb.AppendLine('| Fingerprint | Status | Approved by | Expires | Reason |')
        [void]$sb.AppendLine('| --- | --- | --- | --- | --- |')
        foreach ($e in @($Result.exceptions)) { [void]$sb.AppendLine('| ' + $e.fingerprint + ' | ' + $e.status + ' | ' + $e.approvedBy + ' | ' + $e.expires + ' | ' + (([string]$e.reason).Replace('|', '/')).Replace("`n", ' ') + ' |') }
    }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 7. Security Gate')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('- **Decision:** ' + $(if ($Result.summary.gate.blocked) { 'BLOCKED' } else { 'PASSED' }))
    [void]$sb.AppendLine('- **Active findings:** ' + ($Result.summary.gate.activeCritical) + ' CRITICAL, ' + ($Result.summary.gate.activeHigh) + ' HIGH, ' + ($Result.summary.gate.activeMedium) + ' MEDIUM, ' + ($Result.summary.gate.activeLow) + ' LOW, ' + ($Result.summary.gate.activeInfo) + ' INFO')
    foreach ($r in @($Result.summary.gate.reasons)) { [void]$sb.AppendLine('- **Reason:** ' + $r) }
    if (@($Result.summary.gate.reasons).Count -eq 0) { [void]$sb.AppendLine('- No CRITICAL or HIGH finding above the configured block threshold. MEDIUM findings still need review and documentation.') }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 8. Knowledge base')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('- OWASP topics: ' + $Result.knowledgeBase.topics + ' digests; upstream commit `' + $Result.knowledgeBase.commit + '`; retrieved ' + $Result.knowledgeBase.retrieved + '; license ' + $Result.knowledgeBase.license + '.')
    [void]$sb.AppendLine('- Freshness check: `powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$HOME/.security-guardian/bin/update-owasp.ps1"`')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 9. Residual risks')
    [void]$sb.AppendLine('')
    foreach ($r in @($Result.residualRisks)) { [void]$sb.AppendLine('- ' + $r) }
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('## 10. Disclaimer')
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('This is a local, best-effort security review. It can miss vulnerabilities, and a clean scan does not prove that the software is secure. Secrets validity is not checked. Dependency advisories depend on external databases. Manual review and testing are still required. No source code is uploaded by this scanner; some tools download advisory databases or query package registries (package names only).')
    return $sb.ToString()
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

$script:TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ('sg-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $script:TempDir -Force | Out-Null

try {
    $startedAt = Get-Date
    $files = @(Get-ProjectFiles)
    $stack = Get-ProjectStack $files
    $attackSurface = Get-AttackSurface $files

    $rawFindings = New-Object System.Collections.ArrayList
    $tools = New-Object System.Collections.ArrayList
    $controlsRun = New-Object System.Collections.ArrayList
    $controlsNotRun = New-Object System.Collections.ArrayList

    $doSecrets = $Mode -in @('quick', 'full', 'report', 'secrets')
    $doCode = $Mode -in @('quick', 'full', 'report')
    $doDeps = $Mode -in @('full', 'report', 'dependencies')

    if ($doSecrets -or $doCode) {
        $builtin = @(Invoke-BuiltinScan -Files $files -SecretsOnly:(-not $doCode))
        foreach ($f in $builtin) { [void]$rawFindings.Add($f) }
        [void]$tools.Add([pscustomobject]@{ tool = 'builtin-patterns'; available = $true; ran = $true; status = 'ok'; findings = $builtin.Count; durationMs = 0; note = 'Regex secret and code pattern checks' })
        [void]$controlsRun.Add([pscustomobject]@{ control = 'secret-pattern-scan'; note = 'Built-in secret patterns and entropy scan' })
        if ($doCode) {
            [void]$controlsRun.Add([pscustomobject]@{ control = 'code-pattern-scan'; note = 'Built-in sink patterns for XSS, injection, TLS, CORS, path traversal, SSRF, AI prompts' })
        }
    }
    if ($doCode) {
        $cfgFindings = @(Invoke-ConfigChecks -Files $files)
        foreach ($f in $cfgFindings) { [void]$rawFindings.Add($f) }
        [void]$tools.Add([pscustomobject]@{ tool = 'builtin-config'; available = $true; ran = $true; status = 'ok'; findings = $cfgFindings.Count; durationMs = 0; note = 'Tauri CSP/capabilities, MCP config, skills, workflows, gitignore' })
        [void]$controlsRun.Add([pscustomobject]@{ control = 'config-and-agent-checks'; note = 'Tauri CSP/capabilities, MCP configs, SKILL.md directives, GitHub Actions pinning, .gitignore' })
    }

    $toolsCfg = Get-Prop $script:Config 'tools' $null
    if ($Mode -in @('secrets', 'full', 'report')) {
        if ([bool](Get-Prop $toolsCfg 'gitleaks' $true)) {
            $gl = Invoke-GitleaksScan -Files $files
            [void]$tools.Add($gl.meta); foreach ($f in $gl.findings) { [void]$rawFindings.Add($f) }
            if ($gl.meta.ran) { [void]$controlsRun.Add([pscustomobject]@{ control = 'gitleaks'; note = 'Status: ' + $gl.meta.status + $(if ($gl.meta.note) { ' (' + $gl.meta.note + ')' } else { '' }) }) }
            elseif (-not $gl.meta.available) { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'gitleaks'; note = 'Not installed. Install: winget install --id Gitleaks.Gitleaks -e' }) }
        } else { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'gitleaks'; note = 'Disabled in project config' }); }
    } else {
        [void]$controlsNotRun.Add([pscustomobject]@{ control = 'gitleaks'; note = 'Not part of mode ' + $Mode })
    }

    if ($Mode -in @('full', 'report')) {
        if ([bool](Get-Prop $toolsCfg 'semgrep' $true)) {
            $sm = Invoke-SemgrepScan -Files $files
            [void]$tools.Add($sm.meta); foreach ($f in $sm.findings) { [void]$rawFindings.Add($f) }
            if ($sm.meta.ran) { [void]$controlsRun.Add([pscustomobject]@{ control = 'semgrep'; note = 'Local rules only; metrics off. Status: ' + $sm.meta.status + $(if ($sm.meta.note) { ' (' + $sm.meta.note + ')' } else { '' }) }) }
            elseif (-not $sm.meta.available) { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'semgrep'; note = 'Not installed. Install: uv tool install semgrep --python 3.13' }) }
        } else { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'semgrep'; note = 'Disabled in project config' }); }
    } else {
        [void]$controlsNotRun.Add([pscustomobject]@{ control = 'semgrep'; note = 'Not part of mode ' + $Mode })
    }

    if ($doDeps) {
        $trivyOk = $false; $osvOk = $false
        if ([bool](Get-Prop $toolsCfg 'trivy' $true)) {
            $tv = Invoke-TrivyScan -Files $files -DependenciesOnly:($Mode -eq 'dependencies')
            [void]$tools.Add($tv.meta); foreach ($f in $tv.findings) { [void]$rawFindings.Add($f) }
            if ($tv.meta.ran) { $trivyOk = $true; [void]$controlsRun.Add([pscustomobject]@{ control = 'trivy'; note = 'Status: ' + $tv.meta.status + $(if ($tv.meta.note) { ' (' + $tv.meta.note + ')' } else { '' }) }) }
            elseif (-not $tv.meta.available) { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'trivy'; note = 'Not installed. Install: winget install --id AquaSecurity.Trivy -e' }) }
        } else { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'trivy'; note = 'Disabled in project config' }); }
        if ([bool](Get-Prop $toolsCfg 'osvScanner' $true)) {
            $ov = Invoke-OsvScan -Files $files
            [void]$tools.Add($ov.meta); foreach ($f in $ov.findings) { [void]$rawFindings.Add($f) }
            if ($ov.meta.ran) { $osvOk = $true; [void]$controlsRun.Add([pscustomobject]@{ control = 'osv-scanner'; note = 'Status: ' + $ov.meta.status + $(if ($ov.meta.note) { ' (' + $ov.meta.note + ')' } else { '' }) }) }
            elseif (-not $ov.meta.available) { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'osv-scanner'; note = 'Not installed. Install: winget install --id Google.OSVScanner -e' }) }
        } else { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'osv-scanner'; note = 'Disabled in project config' }); }
        if ((-not $trivyOk) -and (-not $osvOk) -and [bool](Get-Prop $toolsCfg 'npmAuditFallback' $true)) {
            $na = Invoke-NpmAuditFallback -Files $files
            if ($na.meta.available -or $na.meta.ran) {
                [void]$tools.Add($na.meta); foreach ($f in $na.findings) { [void]$rawFindings.Add($f) }
                [void]$controlsNotRun.Add([pscustomobject]@{ control = 'npm-audit-fallback'; note = 'Used because Trivy/OSV-Scanner were unavailable. Status: ' + $na.meta.status + ' (queries the npm registry with package names)' })
            }
        }
        $hasCargoLock = $false
        foreach ($f in $files) { if ($f.Name -ieq 'cargo.lock') { $hasCargoLock = $true; break } }
        if ($hasCargoLock -and (-not $trivyOk) -and (-not $osvOk)) {
            [void]$controlsNotRun.Add([pscustomobject]@{ control = 'cargo-audit'; note = 'Cargo.lock found but Trivy/OSV-Scanner are unavailable. Install cargo-audit or one of those scanners.' })
        }
    } else {
        [void]$controlsNotRun.Add([pscustomobject]@{ control = 'dependency-scanners'; note = 'Not part of mode ' + $Mode })
    }

    if ($Mode -in @('full', 'report')) {
        if ([bool](Get-Prop $toolsCfg 'zap' $true)) {
            $zp = Invoke-ZapScan -Files $files
            [void]$tools.Add($zp.meta); foreach ($f in $zp.findings) { [void]$rawFindings.Add($f) }
            if ($zp.meta.ran) { [void]$controlsRun.Add([pscustomobject]@{ control = 'zap-passive-baseline'; note = 'Local target only. Status: ' + $zp.meta.status + $(if ($zp.meta.note) { ' (' + $zp.meta.note + ')' } else { '' }) }) }
            elseif ($zp.meta.status -eq 'not-installed') { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'owasp-zap'; note = 'Not installed (optional DAST). Install: winget install --id ZAP.ZAP -e' }) }
            elseif ($zp.meta.status -eq 'skipped') { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'owasp-zap'; note = $zp.meta.note }) }
        } else { [void]$controlsNotRun.Add([pscustomobject]@{ control = 'owasp-zap'; note = 'Disabled in project config' }); }
    } else {
        [void]$controlsNotRun.Add([pscustomobject]@{ control = 'owasp-zap'; note = 'Not part of mode ' + $Mode })
    }
    [void]$controlsNotRun.Add([pscustomobject]@{ control = 'manual-review'; note = 'Business logic, authorization rules and exploitability need human review; the scanner is not a proof of security' })
    [void]$controlsNotRun.Add([pscustomobject]@{ control = 'secret-validity'; note = 'Scanner findings are not tested against providers (no credential use)' })

    $findingsMerged = @(Merge-Findings -Raw $rawFindings)

    $exceptionsInput = @()
    $exceptionsPath = Join-Path $script:Root '.security-guardian\exceptions.json'
    if (Test-Path -LiteralPath $exceptionsPath) {
        try {
            $exDoc = Read-JsonFile $exceptionsPath
            $exceptionsInput = @(Get-Prop $exDoc 'exceptions' @())
        } catch { [Console]::Error.WriteLine('Security Guardian: cannot parse exceptions.json: ' + $_.Exception.Message) }
    }
    $exceptionNotes = @(Apply-Exceptions -Findings $findingsMerged -Exceptions $exceptionsInput)

    $bySeverity = [ordered]@{ CRITICAL = 0; HIGH = 0; MEDIUM = 0; LOW = 0; INFO = 0 }
    $byStatus = @{ confirmed = 0; potential = 0; unverified = 0; false_positive = 0; waived = 0 }
    $activeCrit = 0; $activeHigh = 0; $activeMed = 0; $activeLow = 0; $activeInfo = 0
    foreach ($f in $findingsMerged) {
        $bySeverity[$f.severity] = [int]$bySeverity[$f.severity] + 1
        if ($f.waived) { $byStatus.waived = [int]$byStatus.waived + 1 } else { $byStatus[$f.status] = [int]$byStatus[$f.status] + 1 }
        if (-not $f.waived) {
            switch ($f.severity) {
                'CRITICAL' { $activeCrit++ } 'HIGH' { $activeHigh++ } 'MEDIUM' { $activeMed++ } 'LOW' { $activeLow++ } 'INFO' { $activeInfo++ }
            }
        }
    }
    $policy = Get-Prop $script:Config 'policy' $null
    $blockCrit = [bool](Get-Prop $policy 'blockOnCritical' $true)
    $blockHigh = [bool](Get-Prop $policy 'blockOnHigh' $true)
    $blockMed = [bool](Get-Prop $policy 'blockOnMedium' $false)
    $reasons = New-Object System.Collections.ArrayList
    if ($blockCrit -and $activeCrit -gt 0) { [void]$reasons.Add(($activeCrit.ToString() + ' active CRITICAL finding(s): release is blocked')) }
    if ($blockHigh -and $activeHigh -gt 0) { [void]$reasons.Add(($activeHigh.ToString() + ' active HIGH finding(s): commit/release blocked by policy')) }
    if ($blockMed -and $activeMed -gt 0) { [void]$reasons.Add(($activeMed.ToString() + ' active MEDIUM finding(s): blocked by policy')) }
    $blocked = ($reasons.Count -gt 0)

    $kb = [pscustomobject]@{ topics = 16; commit = 'unknown'; retrieved = 'unknown'; license = 'CC-BY-SA-4.0' }
    $srcFile = Join-Path $script:ToolkitRoot 'owasp\sources.json'
    if (Test-Path -LiteralPath $srcFile) {
        try {
            $src = Read-JsonFile $srcFile
            $kb = [pscustomobject]@{ topics = @($src.topics.PSObject.Properties).Count; commit = [string]$src.upstream_commit; retrieved = [string]$src.retrieved; license = [string]$src.license }
        } catch { }
    }

    $projectName = Split-Path -Leaf $script:Root
    $residual = @(
        'Dynamic tests (DAST) run only when configured with a local target; no active exploitation is performed.',
        'Scanner pattern matches are candidates until a human confirms reachability.',
        'Secrets found in files are not validated against the provider; treat them as compromised until rotated.',
        'Dependency results depend on the advisory database snapshot at scan time.',
        'Business logic, authorization rules, prompt-injection resistance and UI flows require manual review.',
        'A clean report does not prove the application is secure.'
    )

    $result = [pscustomobject]@{
        schemaVersion = 1
        scanner = 'security-guardian'
        scannerVersion = $script:Version
        project = $projectName
        date = $startedAt.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        mode = $Mode
        root = $script:Root
        stack = $stack
        attackSurface = $attackSurface
        knowledgeBase = $kb
        tools = @($tools.ToArray())
        controlsRun = @($controlsRun.ToArray())
        controlsNotRun = @($controlsNotRun.ToArray())
        findings = @($findingsMerged)
        exceptions = @($exceptionNotes)
        summary = [pscustomobject]@{
            total = $findingsMerged.Count
            bySeverity = [pscustomobject]$bySeverity
            byStatus = [pscustomobject]$byStatus
            gate = [pscustomobject]@{
                blocked = $blocked
                activeCritical = $activeCrit; activeHigh = $activeHigh; activeMedium = $activeMed; activeLow = $activeLow; activeInfo = $activeInfo
                reasons = @($reasons.ToArray())
                policy = [pscustomobject]@{ blockOnCritical = $blockCrit; blockOnHigh = $blockHigh; blockOnMedium = $blockMed }
            }
        }
        residualRisks = @($residual)
        disclaimer = 'No project can be declared completely secure. This report lists checks executed, checks not executed and residual risk.'
    }

    if ($Mode -in @('full', 'report')) {
        if (-not $NoWrite) {
            $dir = $OutputDir
            if ([string]::IsNullOrWhiteSpace($dir)) { $dir = Join-Path $script:Root '.security-guardian\reports' }
            $dir = [System.IO.Path]::GetFullPath($dir)
            $jsonText = $result | ConvertTo-Json -Depth 14
            Write-TextFile (Join-Path $dir 'security-report.json') $jsonText
            Write-TextFile (Join-Path $dir 'security-report.md') (Build-MarkdownReport $result)
            if (-not $Json -and -not $Quiet) { Write-Output ('Reports written to: ' + $dir) }
        }
    }

    if ($Json) {
        $result | ConvertTo-Json -Depth 14
    } elseif (-not $Quiet) {
        Write-Output ('Security Guardian ' + $script:Version + ' - mode=' + $Mode + ' project=' + $projectName)
        Write-Output ('Stack: ' + $(if (@($stack.languages).Count) { @($stack.languages) -join ', ' } else { 'not detected' }))
        Write-Output ('Findings: ' + $findingsMerged.Count + ' total (' + $bySeverity.CRITICAL + ' CRITICAL, ' + $bySeverity.HIGH + ' HIGH, ' + $bySeverity.MEDIUM + ' MEDIUM, ' + $bySeverity.LOW + ' LOW, ' + $bySeverity.INFO + ' INFO)')
        foreach ($f in $findingsMerged) {
            $st = if ($f.waived) { 'waived' } else { $f.status }
            Write-Output ($f.severity + ' [' + $st + '] ' + $f.ruleId + ' ' + $f.file + ':' + $f.line + ' - ' + $f.title)
        }
        if (@($exceptionNotes).Count -gt 0) {
            foreach ($e in $exceptionNotes) { Write-Output ('Exception ' + $e.fingerprint + ': ' + $e.status + ' (' + $e.note + ')') }
        }
        if ($blocked) { Write-Output ('GATE: BLOCKED - ' + (@($reasons) -join '; ')) } else { Write-Output 'GATE: PASSED (MEDIUM findings still need review)' }
        Write-Output 'Note: no project can be declared completely secure. See the full report for checks not run and residual risks.'
    }

    if ($blocked) { exit 1 } else { exit 0 }
} catch {
    $lineNo = ''
    try { if ($_.InvocationInfo -and $_.InvocationInfo.ScriptLineNumber) { $lineNo = ' (line ' + $_.InvocationInfo.ScriptLineNumber + ')' } } catch { }
    [Console]::Error.WriteLine('Security Guardian error' + $lineNo + ': ' + $_.Exception.Message)
    exit 2
} finally {
    try { Remove-Item -LiteralPath $script:TempDir -Recurse -Force -ErrorAction SilentlyContinue } catch { }
}
