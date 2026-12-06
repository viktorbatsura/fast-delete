<#
.SYNOPSIS
    Sets the app version in every file that carries it.

.DESCRIPTION
    Updates src-tauri/tauri.conf.json, src-tauri/Cargo.toml, src-tauri/Cargo.lock,
    package.json and package-lock.json. Nothing is committed: the script prints the git
    commands for the release instead.

.EXAMPLE
    npm run version:bump -- 0.1.1

.EXAMPLE
    ./scripts/bump-version.ps1 0.2.0 -DryRun
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory, Position = 0)]
    [string]$Version,

    # Shows what would change without writing anything.
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'

if ($Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') {
    throw "'$Version' is not a valid version. Use MAJOR.MINOR.PATCH, for example 0.1.1"
}

$root = Split-Path -Parent $PSScriptRoot
$utf8 = [System.Text.UTF8Encoding]::new($false)

# The first match of each pattern is the app version; the `v` group is what gets replaced.
$targets = @(
    @{ File = 'src-tauri/tauri.conf.json'; Pattern = '(?m)^\s*"version":\s*"(?<v>[^"]+)"' },
    @{ File = 'src-tauri/Cargo.toml'; Pattern = '(?m)^version\s*=\s*"(?<v>[^"]+)"' },
    @{ File = 'src-tauri/Cargo.lock'; Pattern = 'name = "fast-delete"\r?\nversion = "(?<v>[^"]+)"' }
)

# Phase 1: find every version first, so a missing one aborts before any file is touched.
$changes = foreach ($target in $targets) {
    $path = Join-Path $root $target.File
    $text = [System.IO.File]::ReadAllText($path)
    $match = [regex]::Match($text, $target.Pattern)
    if (-not $match.Success) {
        throw "Version not found in $($target.File)"
    }
    $group = $match.Groups['v']
    [pscustomobject]@{
        File    = $target.File
        Path    = $path
        Old     = $group.Value
        NewText = $text.Substring(0, $group.Index) + $Version + $text.Substring($group.Index + $group.Length)
    }
}

$packageJson = Join-Path $root 'package.json'
$npmOld = (Get-Content $packageJson -Raw | ConvertFrom-Json).version

# Phase 2: write. Byte-exact rewrite keeps line endings and formatting.
foreach ($change in $changes) {
    if (-not $DryRun) {
        [System.IO.File]::WriteAllText($change.Path, $change.NewText, $utf8)
    }
    Write-Host ('{0,-28} {1} -> {2}' -f $change.File, $change.Old, $Version)
}

# npm updates package.json and package-lock.json consistently.
if (-not $DryRun) {
    Push-Location $root
    try {
        npm version $Version --no-git-tag-version --allow-same-version | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw 'npm version failed'
        }
    }
    finally {
        Pop-Location
    }
}
Write-Host ('{0,-28} {1} -> {2}' -f 'package.json (+ lock)', $npmOld, $Version)

if ($DryRun) {
    Write-Host "`nDry run: no files were changed." -ForegroundColor Yellow
    return
}

Write-Host "`nVersion set to $Version. To release:" -ForegroundColor Green
Write-Host "  git add -A"
Write-Host "  git commit -m `"chore: release v$Version`""
Write-Host "  git push"
Write-Host "  git tag v$Version"
Write-Host "  git push origin v$Version"
