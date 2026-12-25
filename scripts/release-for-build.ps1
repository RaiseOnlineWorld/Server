# Builds ro-server and ro-import for one client build into a release folder (Phase 5 Task 1c, K248: going to
# another build is one setting and a new build). The protocol code is generated for that build in this clean
# worktree, built, and the generated files are put back, so the tree stays at its commit.
# Run it as a job of the test queue (it runs cargo); the switch itself is scripts\switch-build.ps1.
#
#   scripts\release-for-build.ps1 -Build 2026-12-17 -Out C:\rizeonline\.superpowers\release\<name>
#
# Writes <Out>\release\ro-server.exe, <Out>\release\ro-import.exe and <Out>\commit.txt (commit and build).
param(
    [Parameter(Mandatory)][string]$Build,
    [Parameter(Mandatory)][string]$Out
)
$ErrorActionPreference = 'Continue'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root
if ($Build -notmatch '^\d{4}-\d{2}-\d{2}$') { "-Build $Build is no client build"; exit 2 }
if (-not (Test-Path "catalog\builds\$Build")) { "the catalog has no layer catalog\builds\$Build"; exit 2 }
$env:SQLX_OFFLINE = 'true'
$dirty = @(git status --porcelain)
if ($dirty.Count) { 'worktree not clean, nothing done:'; $dirty; exit 3 }
$commit = (git rev-parse HEAD).Trim()
$failed = ''
function Run([string]$Name, [scriptblock]$Command) {
    if ($script:failed) { return }
    "=== $Name"
    & $Command 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { $script:failed = $Name; "--- $Name exit $LASTEXITCODE" }
}
try {
    Run "generate $Build" { cargo run -q --release -p ro-codegen -- generate --catalog catalog --build $Build }
    Run "check $Build" { cargo run -q --release -p ro-codegen -- check --catalog catalog --build $Build }
    Run 'build' { cargo build --release -p ro-server -p ro-import }
    if (-not $failed) {
        $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
        New-Item -ItemType Directory -Force "$Out\release" | Out-Null
        foreach ($exe in 'ro-server.exe', 'ro-import.exe') {
            Copy-Item -Force (Join-Path $target "release\$exe") "$Out\release\$exe" -ErrorAction SilentlyContinue
            if (-not $?) { $failed = "copy of $exe (does a server of that folder run?)" }
        }
        if (-not $failed) { Set-Content -Encoding ascii "$Out\commit.txt" "$commit $Build" }
    }
} finally {
    # Generated code and pages of the other build go; the commit's own come back.
    git checkout -q -f -- crates/ro-protocol/src/generated docs/protocol catalog 2>&1 | Out-Null
    git clean -fdq crates/ro-protocol/src/generated docs/protocol catalog 2>&1 | Out-Null
    $left = @(git status --porcelain)
    "worktree back at $((git rev-parse --short HEAD)), changed files left: $($left.Count)"
    if ($left.Count) { $left | Select-Object -First 10; if (-not $failed) { $failed = 'restore' } }
}
if ($failed) { "FAILED: $failed"; exit 1 }
"OK: $Out\release (commit $commit, client build $Build)"
exit 0
