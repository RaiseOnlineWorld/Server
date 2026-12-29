# CI gate (Windows PowerShell 5.1 compatible). Stops at the first failing step.
#
# Usage: ./scripts/ci.ps1 [-Scope <name>[,<name>...]] [-Base <git ref>] [-NoDependents] [-DryRun]
#   Scopes (docs/tools/ci.md): quick, db, heavy, golden, codegen, deny, uexport, full, parity, build-2026-12-04, ciscripts,
#   all (default), affected.
#   `ciscripts` runs the tests of the `affected` mapping of this script and ci.sh (scripts/tests/test_ci_affected.py).
#   `heavy` (DB tests that import the real build snapshot, K109) runs in `all` and on its own, never in `affected`.
#   `parity` (the pre-registered parity tests that wait for their samples, Phase 3 Task 34) runs only on its own,
#   at a phase acceptance: never in `all`, `affected` or `full`.
#   `build-2026-12-04` (the goldens of the recordings of client build 2026-12-04, K272 (2)) generates the protocol
#   code for 2026-12-04, runs them (with `full`, their ignored tests too) and generates the served build's code
#   again, so the tree is left as committed: never in `all`, `affected` or `full`.
#   -Base is the ref `affected` diffs against (default phase-3-combat).
#   -DryRun (with affected): print the mapping and what would run, then stop; builds and tests nothing.
#   -NoDependents (with affected, K315): test only the changed crates, without their reverse dependencies
#   (clippy --workspace --all-targets still compiles them); a change of this script or ci.sh then runs
#   `ciscripts` instead of `all`. The rounds of a phase use it; the phase close runs `all` (K314).
# Test categories are nextest profiles in .config/nextest.toml; ci.sh implements the same scopes.
param(
    [string[]]$Scope = @('all'),
    [string]$Base = 'phase-3-combat',
    [switch]$NoDependents,
    [switch]$DryRun
)

$ErrorActionPreference = 'Continue' # native exit codes are checked explicitly below
Set-Location (Split-Path -Parent $PSScriptRoot)

# sqlx checked macros (query!, K81) are compiled from the committed `.sqlx/` data, never from a live DB.
# Regenerate it after changing any query! text or migration, through the test queue in a worktree:
#   tq-submit.ps1 -Worktree <wt> -Name <task>-sqlx -Command "& '.\scripts\sqlx-prepare.ps1'"
# The helper scripts/sqlx-prepare.ps1 applies the migrations to a scratch DB (as ro-db's migrate_all
# does), runs `cargo sqlx prepare --workspace -- --all-targets --all-features` against it and drops it
# (docs/tools/ci.md "sqlx offline data"); then commit `.sqlx/`. cargo-sqlx: `cargo install sqlx-cli --version =0.9.1 --locked
# --no-default-features --features postgres,rustls`.
# DB tests need RO_TEST_DB_URL (environment or .env); copy .env.example to .env if they fail.
Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
$env:SQLX_OFFLINE = 'true'

$KnownScopes = @('quick', 'db', 'heavy', 'golden', 'codegen', 'deny', 'uexport', 'full', 'parity', 'build-2026-12-04', 'ciscripts', 'all', 'affected')
# The category of the goldens of client build 2026-12-04 (K272 (2), docs/tools/switch-build.md section 5): they
# decode with the code generated for that build, so they run only in their own scope, around a generation.
$OlderBuild = '2026-12-04'
$OlderBuildCategory = "build-$OlderBuild"
# Test categories that are nextest profiles; together they must cover every non-ignored test.
$TestCategories = @('quick', 'db', 'heavy', 'golden', 'parity', $OlderBuildCategory)
# Categories that `affected` never runs for the affected crates (K109): `heavy` runs in `all` and `-Scope heavy`;
# `parity` only with `-Scope parity` (the default profile leaves it out of `all` and `full`); build-2026-12-04
# only with `-Scope build-2026-12-04` (the code of the served build cannot decode its recordings).
$NotAffectedCategories = @('heavy', 'parity', $OlderBuildCategory)
# Categories that need the test database; their tests select the `db-tests` test group. build-2026-12-04 holds
# one DB test (ro-game::level_actors_content).
$DbCategories = @('db', 'heavy', 'parity', $OlderBuildCategory)
# The served client build while `build-2026-12-04` runs: Stop-Ci generates its code again before it stops.
$script:RestoreBuild = $null
# The full-data tests read the Node prototype checkout named by RO_LEGACY_ROOT, by default
# C:/riseonlinepoc (G-P8-04; tools/ro-codegen/tests/common/mod.rs `legacy_root`).
$LegacyRoot = if ($env:RO_LEGACY_ROOT) { $env:RO_LEGACY_ROOT } else { 'C:/riseonlinepoc' }
# The chat reproduction test of ro-pcap also reads a kept copy of this server's development wire log
# of 2026-12-10 (tools/ro-pcap/tests/reproduction.rs `wire_log_dir`) from RO_WIRE_LOG_DIR, by default
# .superpowers/inputs/wire of the main checkout (git-ignored, so a worktree has none). Never the live
# logs/: the development server deletes its oldest wire.log* files (max_files). Exported before
# `full` so the test reads the directory checked here.
$WireLogFile = 'wire.log.2026-12-10'

$Results = New-Object System.Collections.ArrayList
$CiClock = [System.Diagnostics.Stopwatch]::StartNew()

function Write-Summary {
    param([string]$Outcome)
    Write-Host ''
    Write-Host '==> CI summary'
    foreach ($r in $Results) {
        # Invariant culture: the summary is read by the acceptance reports (a Turkish locale writes 1.459 for 1459).
        Write-Host ([string]::Format([cultureinfo]::InvariantCulture, '    {0,-34} {1,-8} {2,7:F1}s  {3}', $r.Step, $r.Status, $r.Seconds, $r.Detail))
    }
    $tests = 0
    foreach ($r in $Results) { if ($r.Tests -gt 0) { $tests += $r.Tests } }
    Write-Host ([string]::Format([cultureinfo]::InvariantCulture, 'CI {0}: scope={1} categories={2} steps={3} tests={4} time={5:F0}s', `
            $Outcome, ($script:ScopeList -join ','), ($script:CategoriesRun -join ','), $Results.Count, $tests, `
            $CiClock.Elapsed.TotalSeconds))
}

function Stop-Ci {
    param([string]$Message, [int]$Code)
    Write-Host "FAILED: $Message"
    if ($script:RestoreBuild) {
        # A failure inside the `build-2026-12-04` scope: the tree gets the served build's code back first.
        $back = $script:RestoreBuild
        $script:RestoreBuild = $null
        Write-Host "==> ro-codegen generate (back to $back)"
        & cargo run -q -p ro-codegen -- generate --catalog catalog --build $back
        if ($LASTEXITCODE -ne 0) { Write-Host "    the code of $back was NOT generated again: run ro-codegen generate --catalog catalog --build $back" }
    }
    Write-Summary 'FAILED'
    if ($Code -eq 0) { $Code = 1 }
    exit $Code
}

function Add-Result {
    param([string]$Step, [string]$Status, [double]$Seconds, [int]$Tests, [string]$Detail)
    [void]$Results.Add([pscustomobject]@{ Step = $Step; Status = $Status; Seconds = $Seconds; Tests = $Tests; Detail = $Detail })
}

function Invoke-Step {
    param([string]$Name, [scriptblock]$Command)
    Write-Host "==> $Name"
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    & $Command
    $code = $LASTEXITCODE
    $clock.Stop()
    if ($code -ne 0) {
        Add-Result $Name 'FAILED' $clock.Elapsed.TotalSeconds 0 "exit code $code"
        Stop-Ci "$Name (exit code $code)" $code
    }
    Add-Result $Name 'ok' $clock.Elapsed.TotalSeconds 0 ''
}

# Test selection for nextest: the whole workspace, or only the tests of some packages. Packages are
# chosen with a filterset, not `-p`: `-p` unifies features differently and rebuilds crates the
# workspace build (category guard) already built.
function Get-Selection {
    param([string[]]$Packages)
    if ($null -eq $Packages) { return @('--workspace') }
    $expr = ($Packages | ForEach-Object { "package(=$_)" }) -join ' | '
    return @('--workspace', '-E', $expr)
}

# The tests a nextest profile selects, one `<binary-id> <test name>` line each. Builds if needed.
function Get-TestList {
    param([string]$TestProfile, [string[]]$Selection, [string]$RunIgnored = 'default')
    $lines = & cargo nextest list --profile $TestProfile --run-ignored $RunIgnored -T oneline @Selection
    if ($LASTEXITCODE -ne 0) { Stop-Ci "cargo nextest list --profile $TestProfile (exit code $LASTEXITCODE)" $LASTEXITCODE }
    return @($lines | Where-Object { $_ -match '\S' } | ForEach-Object { $_.Trim() })
}

# Fails unless RO_TEST_DB_URL is set in the environment or in a .env above the repository root
# (the lookup TestDb does; real environment variables win). The value is never printed (R-SEC-1).
function Assert-TestDbConfigured {
    if ($env:RO_TEST_DB_URL -and $env:RO_TEST_DB_URL.Trim()) { return }
    $dir = (Get-Location).Path
    while ($dir) {
        $file = Join-Path $dir '.env'
        if (Test-Path $file -PathType Leaf) {
            $hit = Select-String -Path $file -Pattern '^\s*RO_TEST_DB_URL\s*=\s*\S' -Quiet
            if ($hit) { return }
        }
        $parent = Split-Path -Parent $dir
        if ($parent -eq $dir) { break }
        $dir = $parent
    }
    Stop-Ci 'RO_TEST_DB_URL is not set (environment or .env). DB tests never skip (R-TEST-2): copy .env.example to .env and fill it in.' 1
}

function Assert-LegacyRoot {
    if (-not (Test-Path $LegacyRoot -PathType Container)) {
        Stop-Ci "the full-data tests need $LegacyRoot (the Node prototype); it is missing. They never skip (R-TEST-2)." 1
    }
}

# RO_WIRE_LOG_DIR, else .superpowers/inputs/wire beside the main checkout's .git (the git common
# directory).
function Get-WireLogDir {
    if ($env:RO_WIRE_LOG_DIR) { return $env:RO_WIRE_LOG_DIR }
    $common = & git rev-parse --path-format=absolute --git-common-dir
    if ($LASTEXITCODE -ne 0 -or -not $common) { Stop-Ci 'git rev-parse --git-common-dir failed (the default of RO_WIRE_LOG_DIR)' 1 }
    return (Join-Path (Split-Path -Parent ($common | Select-Object -First 1).Trim()) '.superpowers\inputs\wire')
}

function Assert-WireLog {
    $dir = Get-WireLogDir
    $file = Join-Path $dir $WireLogFile
    if (-not (Test-Path $file -PathType Leaf)) {
        Stop-Ci "the full-data tests need this server's development wire log copy $file (RO_WIRE_LOG_DIR, by default .superpowers/inputs/wire of the main checkout; docs/tools/ci.md); it is missing. They never skip (R-TEST-2)." 1
    }
    $env:RO_WIRE_LOG_DIR = $dir
}

# Runs one test category. $Packages = $null means the whole workspace. With -AllowEmpty a category
# that selects no test in the given packages is reported as such instead of failing (affected only).
# With -IgnoredOnly a category profile runs its ignored tests (`--run-ignored only`; build-2026-12-04 with full).
function Invoke-TestCategory {
    param([string]$Category, [string[]]$Packages, [switch]$AllowEmpty, [switch]$IgnoredOnly)
    $sel = Get-Selection $Packages
    $where = if ($null -eq $Packages) { 'workspace' } else { $Packages -join ' ' }
    $name = if ($IgnoredOnly) { "tests: $Category ignored ($where)" } else { "tests: $Category ($where)" }
    Write-Host "==> $name"
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    switch ($Category) {
        'all' { $profileName = 'default'; $ignored = 'default' }
        'full' { $profileName = 'default'; $ignored = 'only' }
        default { $profileName = $Category; $ignored = if ($IgnoredOnly) { 'only' } else { 'default' } }
    }
    $list = Get-TestList $profileName $sel $ignored
    if ($list.Count -eq 0) {
        $clock.Stop()
        if ($AllowEmpty) {
            Add-Result $name 'none' $clock.Elapsed.TotalSeconds 0 'no test of this category in the affected crates'
            Write-Host "    no $Category test in the affected crates"
            return
        }
        Add-Result $name 'FAILED' $clock.Elapsed.TotalSeconds 0 'selected no test'
        Stop-Ci "$name selected no test (vacuum guard, R-TEST-3)" 1
    }
    if ($DbCategories -contains $Category) { Assert-TestDbConfigured }
    if ($Category -eq 'full' -or $IgnoredOnly) { Assert-LegacyRoot; Assert-WireLog }
    if (($Category -eq 'heavy' -or $Category -eq 'all') -and $null -eq $Packages) {
        # K130: build the snapshot templates first, one test per content-consumer binary, so that
        # no test thread of the run below waits for another test's template build.
        Write-Host '==> snapshot templates (K130)'
        & cargo nextest run --profile $profileName -E 'test(=the_snapshot_template_is_built)' --no-tests=fail @sel
        if ($LASTEXITCODE -ne 0) {
            $code = $LASTEXITCODE
            $clock.Stop()
            Add-Result $name 'FAILED' $clock.Elapsed.TotalSeconds $list.Count "snapshot templates: exit code $code"
            Stop-Ci "${name}: the snapshot templates were not built (exit code $code)" $code
        }
    }
    # RO_CI_NO_FAIL_FAST=1 (a queue job's choice): every test runs, so one red does not hide the others.
    # An array built in place: a one-element array returned by `if` would unroll into a plain string.
    $failFast = @()
    if ($env:RO_CI_NO_FAIL_FAST -eq '1') { $failFast += '--no-fail-fast'; Write-Host '    (--no-fail-fast)' }
    & cargo nextest run --profile $profileName --run-ignored $ignored @failFast @sel
    $code = $LASTEXITCODE
    $clock.Stop()
    if ($code -ne 0) {
        Add-Result $name 'FAILED' $clock.Elapsed.TotalSeconds $list.Count "exit code $code"
        Stop-Ci "$name (exit code $code)" $code
    }
    Add-Result $name 'ok' $clock.Elapsed.TotalSeconds $list.Count "$($list.Count) tests"
    if ($Category -ne 'all' -and $script:CategoriesRun -notcontains $Category) { $script:CategoriesRun += $Category }
}

# The binary-id alternatives of one `key = """ ... """` filterset in `section` of .config/nextest.toml
# (e.g. '[profile.db]' + default-filter, '[[profile.default.overrides]]' + filter): @{ Alts = sorted
# unique 'E <id>' / 'R <regex body>' strings; Group = its test-group value or '' }. The section must
# occur exactly once. Only this subset of the nextest filterset language is understood:
# `binary_id(<name>)` and `binary_id(/^<literal or [a-z] range characters>$/)` joined by `|`. Anything
# else stops CI, so the category guard can never silently mis-classify a binary. ci.sh implements the
# same subset.
function Read-Filter {
    param([string]$Section, [string]$Key)
    $inSection = $false; $inFilter = $false; $count = 0; $got = $false
    $buf = ''; $group = ''
    foreach ($raw in (Get-Content -LiteralPath '.config/nextest.toml')) {
        $line = $raw.TrimEnd("`r")
        if (-not $inFilter -and $line -match '^\s*\[') {
            $inSection = (($line -replace '\s', '') -eq $Section)
            if ($inSection) { $count++ }
            continue
        }
        if (-not $inSection) { continue }
        if ($inFilter) {
            if ($line -match '^"""\s*$') { $inFilter = $false; $got = $true; continue }
            if ($line.Contains('"""') -or $line.Contains('#')) {
                Stop-Ci "category guard: unsupported syntax in the $Key of ${Section}: $line" 1
            }
            $buf += $line + "`n"
            continue
        }
        if ($line -match ('^\s*' + [regex]::Escape($Key) + '\s*=')) {
            if ($line -notmatch ('^' + [regex]::Escape($Key) + '\s*=\s*"""\s*$') -or $got) {
                Stop-Ci "category guard: $Key of $Section must be one multi-line triple-quoted string" 1
            }
            $inFilter = $true
        }
        elseif ($line -match '^test-group\s*=\s*(.*)$') { $group = ($Matches[1] -replace "[\s'""]", '') }
    }
    if ($count -ne 1) { Stop-Ci "category guard: $Section must occur exactly once in .config/nextest.toml (found $count)" 1 }
    if ($inFilter) { Stop-Ci "category guard: unterminated $Key of $Section" 1 }
    if (-not $got) { Stop-Ci "category guard: $Section has no $Key" 1 }
    $alphabet = '0123456789abcdefghijklmnopqrstuvwxyz'
    $alts = @()
    foreach ($part in $buf.Split('|')) {
        $p = $part.Trim()
        if ($p -cmatch '^binary_id\(([A-Za-z0-9_][A-Za-z0-9_:/.-]*)\)$') { $alts += "E $($Matches[1])" }
        elseif ($p -cmatch '^binary_id\(/(\^(?:[A-Za-z0-9_:-]|\[[a-z0-9]-[a-z0-9]\])*\$)/\)$') {
            $body = $Matches[1]
            foreach ($m in [regex]::Matches($body, '\[([a-z0-9])-([a-z0-9])\]')) {
                if ($alphabet.IndexOf($m.Groups[1].Value) -gt $alphabet.IndexOf($m.Groups[2].Value)) {
                    Stop-Ci "category guard: reversed character range in $body" 1
                }
            }
            $alts += "R $body"
        }
        else { Stop-Ci "category guard: unsupported filterset in $Section (only binary_id(<name>) and binary_id(/^..`$/) joined by |): $p" 1 }
    }
    return @{ Alts = @($alts | Sort-Object -Unique -CaseSensitive); Group = $group }
}

# Every non-ignored test must be in exactly one of the quick/db/heavy/golden/parity/build-2026-12-04 profiles (ignored
# tests are the `full` category). Fails on a test binary in no category or in two. Lists the workspace
# ONCE (default profile without its default-filter, which leaves out the parity category) and
# evaluates the profiles' default-filters itself: one `nextest list` per profile executes every test
# binary each time (minutes). The `db-tests` test group (connection budget, docs/tools/ci.md) selects
# the db, heavy, parity and build-2026-12-04 binaries with an override filter that must hold exactly the
# alternatives of those profiles' lists; that is checked here too.
function Invoke-CategoryGuard {
    Write-Host '==> category guard'
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $problems = @()
    $filters = @{}
    foreach ($cat in $TestCategories) {
        $r = Read-Filter "[profile.$cat]" 'default-filter'
        $filters[$cat] = @{
            Exact = @($r.Alts | Where-Object { $_.StartsWith('E ') } | ForEach-Object { $_.Substring(2) })
            Regex = @($r.Alts | Where-Object { $_.StartsWith('R ') } | ForEach-Object { $_.Substring(2) })
            Alts  = $r.Alts
        }
    }
    $ov = Read-Filter '[[profile.default.overrides]]' 'filter'
    if ($ov.Group -ne 'db-tests') {
        $problems += "[[profile.default.overrides]] must have test-group = 'db-tests' (found '$(if ($ov.Group) { $ov.Group } else { 'none' })')"
    }
    $dbAlts = @()
    foreach ($cat in $DbCategories) { $dbAlts += $filters[$cat].Alts }
    $dbAlts = @($dbAlts | Sort-Object -Unique -CaseSensitive)
    $diff = Compare-Object -CaseSensitive $dbAlts @($ov.Alts)
    if ($diff) {
        $problems += "the filter of [[profile.default.overrides]] (test group db-tests) differs from the default-filters of [profile.db], [profile.heavy], [profile.parity] and [profile.$OlderBuildCategory]:"
        foreach ($d in $diff) {
            $problems += '  ' + $(if ($d.SideIndicator -eq '<=') { "only in profile db/heavy/parity/${OlderBuildCategory}: " } else { 'only in the override: ' }) + $d.InputObject
        }
    }
    $everything = Get-TestList 'default' (@('--ignore-default-filter') + (Get-Selection $null)) 'default'
    $binaries = @{}
    foreach ($t in $everything) { $binaries[($t -split ' ', 2)[0]] = $true }
    foreach ($b in ($binaries.Keys | Sort-Object)) {
        $hit = @()
        foreach ($cat in $TestCategories) {
            $f = $filters[$cat]
            $in = $f.Exact -ccontains $b
            if (-not $in) { foreach ($re in $f.Regex) { if ($b -cmatch $re) { $in = $true; break } } }
            if ($in) { $hit += $cat }
        }
        if ($hit.Count -eq 0) { $problems += "test binary in no category: $b" }
        elseif ($hit.Count -gt 1) { $problems += "in two categories ($($hit -join ', ')): $b" }
    }
    $clock.Stop()
    if ($everything.Count -eq 0) { $problems += 'the workspace lists no test at all' }
    if ($problems.Count -gt 0) {
        foreach ($p in $problems) { Write-Host "    $p" }
        Add-Result 'category guard' 'FAILED' $clock.Elapsed.TotalSeconds 0 "$($problems.Count) problems"
        Stop-Ci 'category guard: classify every test binary in .config/nextest.toml and the table in docs/tools/ci.md' 1
    }
    Add-Result 'category guard' 'ok' $clock.Elapsed.TotalSeconds 0 "$($everything.Count) tests, each in one category"
}

# ---------------------------------------------------------------- affected

# Repository-relative paths (forward slashes) changed versus $Base: committed (`base...HEAD`),
# staged, unstaged and untracked.
function Get-ChangedPaths {
    $committed = & git diff --name-only "$Base...HEAD"
    if ($LASTEXITCODE -ne 0) { Stop-Ci "git diff $Base...HEAD failed (is -Base a valid ref?)" 1 }
    $local = & git diff --name-only HEAD
    if ($LASTEXITCODE -ne 0) { Stop-Ci 'git diff HEAD failed' 1 }
    $untracked = & git ls-files --others --exclude-standard
    if ($LASTEXITCODE -ne 0) { Stop-Ci 'git ls-files failed' 1 }
    return @(@($committed) + @($local) + @($untracked) | Where-Object { $_ } | Sort-Object -Unique)
}

# name -> repository-relative package dir, name -> workspace packages depending on it, and
# name -> the dependency keys of its manifest (the `rename`, else the package name; all kinds).
function Get-WorkspaceGraph {
    $json = & cargo metadata --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { Stop-Ci 'cargo metadata failed' $LASTEXITCODE }
    $meta = ($json -join "`n") | ConvertFrom-Json
    $root = ($meta.workspace_root -replace '\\', '/').TrimEnd('/') + '/'
    $dirs = @{}
    $rdeps = @{}
    $depKeys = @{}
    foreach ($p in $meta.packages) {
        $dir = (Split-Path -Parent $p.manifest_path) -replace '\\', '/'
        if ($dir.ToLower().StartsWith($root.ToLower())) { $dir = $dir.Substring($root.Length) }
        $dirs[$p.name] = $dir
        $rdeps[$p.name] = @()
        $depKeys[$p.name] = @($p.dependencies | ForEach-Object { if ($_.rename) { $_.rename } else { $_.name } } | Sort-Object -Unique)
    }
    foreach ($p in $meta.packages) {
        foreach ($d in $p.dependencies) {
            if ($d.path -and $rdeps.ContainsKey($d.name) -and $rdeps[$d.name] -notcontains $p.name) {
                $rdeps[$d.name] += $p.name
            }
        }
    }
    return @{ Dirs = $dirs; RDeps = $rdeps; DepKeys = $depKeys }
}

# Lines of a file at the merge base of $Base and HEAD (the side `git diff $Base...HEAD` compares
# with), or $null when the file did not exist there.
function Get-BaseLines {
    param([string]$Path)
    $mb = & git merge-base $Base HEAD
    if ($LASTEXITCODE -ne 0 -or -not $mb) { return $null }
    $saved = [Console]::OutputEncoding
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    $lines = & git show "$(([string]$mb).Trim()):$Path" 2>$null
    $code = $LASTEXITCODE
    [Console]::OutputEncoding = $saved
    if ($code -ne 0) { return $null }
    return @($lines)
}

# The tables of a TOML file: name (spaces and quotes removed) -> significant lines (trimmed; blank
# and whole-line comments dropped). Lines before the first header form the table ''. Only the
# shapes of the root manifest are understood (headers on their own line); anything unusual ends up
# as a changed table outside the dependency tables, which selects the whole workspace (fail safe).
function Split-TomlTables {
    param([string[]]$Lines)
    $tables = @{ '' = (New-Object System.Collections.Generic.List[string]) }
    $name = ''
    foreach ($raw in $Lines) {
        $line = $raw.Trim().Trim([char]0xFEFF) # a byte order mark is not content
        if ($line -eq '' -or $line.StartsWith('#')) { continue }
        if ($line -match '^\[\[?([^\[\]]+)\]\]?\s*(#.*)?$') {
            $name = $Matches[1] -replace '[\s"'']', ''
            if (-not $tables.ContainsKey($name)) { $tables[$name] = New-Object System.Collections.Generic.List[string] }
            if ($line.StartsWith('[[')) { $tables[$name].Add('[[]]') } # array-of-tables element boundary
            continue
        }
        $tables[$name].Add($line)
    }
    return $tables
}

# key -> text of the `key = value` entries of a table; a line that starts no entry (continuation
# of a multi-line array) belongs to the entry above it.
function Split-TomlEntries {
    param($Lines)
    $entries = @{}
    $key = ''
    foreach ($line in $Lines) {
        if ($line -match '^["'']?([A-Za-z0-9_.-]+)["'']?\s*=') { $key = $Matches[1]; $entries[$key] = $line; continue }
        if ($entries.ContainsKey($key)) { $entries[$key] += "`n" + $line } else { $entries[$key] = $line }
    }
    return $entries
}

# Keys whose entries differ between two tables (added, removed or changed).
function Compare-TomlEntries {
    param($Old, $New)
    $o = Split-TomlEntries $Old
    $n = Split-TomlEntries $New
    $changed = @()
    foreach ($k in (@($o.Keys) + @($n.Keys) | Sort-Object -Unique)) {
        if (-not ($o.ContainsKey($k) -and $n.ContainsKey($k) -and ($o[$k] -ceq $n[$k]))) { $changed += $k }
    }
    return $changed
}

# Root Cargo.toml (docs/tools/ci.md "affected"): changed [workspace.dependencies] entries select the
# packages whose manifest uses one of those keys; a change of [workspace] members/exclude selects
# nothing (the member's own files map on their own); any other changed table selects the workspace.
function Get-CargoTomlPlan {
    param($Graph)
    $old = Get-BaseLines 'Cargo.toml'
    if ($null -eq $old -or -not (Test-Path 'Cargo.toml' -PathType Leaf)) { return @{ All = $true; Add = @(); Detail = 'Cargo.toml added or removed' } }
    $ot = Split-TomlTables $old
    $nt = Split-TomlTables @(Get-Content -Encoding UTF8 'Cargo.toml')
    $depKeys = @(); $members = @(); $other = @()
    foreach ($t in (@($ot.Keys) + @($nt.Keys) | Sort-Object -Unique)) {
        $o = if ($ot.ContainsKey($t)) { $ot[$t] } else { @() }
        $n = if ($nt.ContainsKey($t)) { $nt[$t] } else { @() }
        if (($o -join "`n") -ceq ($n -join "`n") -and $ot.ContainsKey($t) -eq $nt.ContainsKey($t)) { continue }
        if ($t -eq 'workspace.dependencies') {
            foreach ($k in (Compare-TomlEntries $o $n)) { $depKeys += ($k -split '\.', 2)[0] }
        }
        elseif ($t.StartsWith('workspace.dependencies.')) { $depKeys += ($t.Substring(23) -split '\.', 2)[0] }
        elseif ($t -eq 'workspace') {
            foreach ($k in (Compare-TomlEntries $o $n)) {
                if (@('members', 'exclude') -ccontains $k) { $members += $k } else { $other += "workspace.$k" }
            }
        }
        else { $other += $(if ($t) { "[$t]" } else { 'top-level keys' }) }
    }
    if ($other.Count) { return @{ All = $true; Add = @(); Detail = "changed: $($other -join ', ')" } }
    $depKeys = @($depKeys | Where-Object { $_ } | Sort-Object -Unique)
    $add = @()
    foreach ($p in ($Graph.DepKeys.Keys | Sort-Object)) {
        foreach ($k in $Graph.DepKeys[$p]) { if ($depKeys -ccontains $k) { $add += $p; break } }
    }
    $detail = @()
    if ($depKeys.Count) { $detail += "workspace dependencies changed: $($depKeys -join ' ')" }
    if ($members.Count) { $detail += "workspace $($members -join '/') changed" }
    if (-not $detail.Count) { $detail += 'comments or formatting only' }
    return @{ All = $false; Add = $add; Detail = ($detail -join '; ') }
}

# Cargo.lock packages: "name version" -> @{ Name; Text; Deps; Member }. Member = no `source` (a
# workspace or path package). Header keys (`version = 4`) are kept under the key ''.
function Read-CargoLock {
    param([string[]]$Lines)
    $pkgs = @{}
    $head = New-Object System.Collections.Generic.List[string]
    $cur = $null
    $inDeps = $false
    $finish = {
        if ($null -ne $cur) {
            $cur.Member = -not $cur.Source
            $pkgs["$($cur.Name) $($cur.Version)"] = $cur
        }
    }
    foreach ($raw in $Lines) {
        $line = $raw.Trim().Trim([char]0xFEFF) # a byte order mark is not content
        if ($line -eq '' -or $line.StartsWith('#')) { continue }
        if ($line -eq '[[package]]') {
            . $finish
            $cur = @{ Name = ''; Version = ''; Source = ''; Text = ''; Deps = (New-Object System.Collections.Generic.List[string]) }
            $inDeps = $false
            continue
        }
        if ($line.StartsWith('[')) { . $finish; $cur = $null; $head.Add($line); continue } # e.g. [metadata]
        if ($null -eq $cur) { $head.Add($line); continue }
        $cur.Text += $line + "`n"
        if ($inDeps) {
            if ($line -eq ']') { $inDeps = $false }
            elseif ($line -match '^"([^"]+)",?$') { $cur.Deps.Add($Matches[1]) }
            continue
        }
        if ($line -match '^name = "(.*)"$') { $cur.Name = $Matches[1] }
        elseif ($line -match '^version = "(.*)"$') { $cur.Version = $Matches[1] }
        elseif ($line -match '^source = "(.*)"$') { $cur.Source = $Matches[1] }
        elseif ($line -match '^dependencies = \[(.*)$') {
            $rest = $Matches[1]
            foreach ($m in [regex]::Matches($rest, '"([^"]+)"')) { $cur.Deps.Add($m.Groups[1].Value) }
            if (-not $rest.Contains(']')) { $inDeps = $true }
        }
    }
    . $finish
    $pkgs[''] = @{ Name = ''; Text = ($head -join "`n"); Deps = @(); Member = $false }
    return $pkgs
}

# Cargo.lock (docs/tools/ci.md "affected"): the workspace packages whose resolved dependency closure
# (in the new lock) contains a package entry that is new or changed against the base lock.
function Get-CargoLockPlan {
    param($Graph)
    $old = Get-BaseLines 'Cargo.lock'
    if ($null -eq $old -or -not (Test-Path 'Cargo.lock' -PathType Leaf)) { return @{ All = $true; Add = @(); Detail = 'Cargo.lock added or removed' } }
    $o = Read-CargoLock $old
    $n = Read-CargoLock @(Get-Content -Encoding UTF8 'Cargo.lock')
    if ($o[''].Text -cne $n[''].Text) { return @{ All = $true; Add = @(); Detail = 'lock file header changed' } }
    $changed = @{}
    foreach ($k in $n.Keys) {
        if ($k -and -not ($o.ContainsKey($k) -and $o[$k].Text -ceq $n[$k].Text)) { $changed[$k] = $true }
    }
    $byName = @{}
    foreach ($k in $n.Keys) { if ($k) { $nm = $n[$k].Name; if (-not $byName.ContainsKey($nm)) { $byName[$nm] = $k } } }
    $add = @()
    foreach ($k in ($n.Keys | Sort-Object)) {
        if (-not $k -or -not $n[$k].Member -or -not $Graph.Dirs.ContainsKey($n[$k].Name)) { continue }
        $seen = @{ $k = $true }
        $queue = New-Object System.Collections.Queue
        $queue.Enqueue($k)
        $hit = $false
        while ($queue.Count -gt 0 -and -not $hit) {
            $c = $queue.Dequeue()
            if ($changed.ContainsKey($c)) { $hit = $true; break }
            foreach ($d in $n[$c].Deps) {
                $parts = $d -split ' '
                $dk = if ($parts.Count -ge 2) { "$($parts[0]) $($parts[1])" } else { $byName[$parts[0]] }
                if ($dk -and $n.ContainsKey($dk) -and -not $seen.ContainsKey($dk)) { $seen[$dk] = $true; $queue.Enqueue($dk) }
            }
        }
        if ($hit) { $add += $n[$k].Name }
    }
    $names = @($changed.Keys | Sort-Object)
    $shown = ($names | Select-Object -First 6) -join ', '
    if ($names.Count -gt 6) { $shown += ", ... ($($names.Count) in all)" }
    $detail = if ($names.Count) { "lock entries new or changed: $shown" } else { 'no lock entry new or changed' }
    return @{ All = $false; Add = $add; Detail = $detail }
}

# Whether a line `// covers: <record id>` was added or removed in a source file (G-K36-12): the
# implementation matrix is built from these markers, and its test lives in ro-codegen.
function Test-CoversChanged([string]$Path, [string]$MergeBase) {
    $lines = @(& git diff --no-color -U0 $MergeBase -- $Path)
    if (@(& git ls-files --others --exclude-standard -- $Path).Count) { $lines += @(Get-Content -Encoding UTF8 $Path | ForEach-Object { "+$_" }) }
    return @($lines | Where-Object { $_ -match '^[+-]\s*//\s*covers:' }).Count -gt 0
}

# The mapping table is documented in docs/tools/ci.md ("affected"); ci.sh has the same rules.
function Get-AffectedPlan {
    $graph = Get-WorkspaceGraph
    $mergeBase = & git merge-base $Base HEAD
    if ($LASTEXITCODE -ne 0) { Stop-Ci "git merge-base $Base HEAD failed" 1 }
    $plan = @{ All = $false; Packages = @(); Wide = @(); Reasons = @() }
    $pkgs = @{}
    foreach ($path in (Get-ChangedPaths)) {
        $add = @()      # packages (reverse dependencies are added below)
        $wide = @()     # categories run for the whole workspace
        $all = $false
        $note = ''      # why a manifest change maps the way it does
        if ($path -match '^tools/ro-uexport/') { $wide += 'uexport' } # .NET tool, not a cargo package
        elseif ($path -match '^tools/(gathering-stats|capture-content|monster-calibration)/') { $wide += 'codegen' } # Python generators (audit C-4, K400)
        elseif ($path -match '^(crates|tools)/([^/]+)/') {
            $dir = "$($Matches[1])/$($Matches[2])"
            $name = $null
            foreach ($k in $graph.Dirs.Keys) { if ($graph.Dirs[$k] -eq $dir) { $name = $k } }
            if ($null -eq $name) { $all = $true }
            else {
                $add += $name
                if (@('crates/ro-protocol', 'crates/ro-db', 'tools/ro-codegen', 'tools/ro-import') -contains $dir) { $wide += 'codegen' }
            }
            if ($path -match '\.rs$' -and (Test-CoversChanged $path $mergeBase)) { $add += 'ro-codegen'; $note = 'covers marker' }
        }
        elseif ($path -match '^catalog/') { $wide += @('codegen', 'golden'); $add += @('ro-codegen', 'ro-net-ue') }
        elseif ($path -match '^migrations/content/9\d{3}_') { $wide += @('db', 'codegen'); $add += 'ro-db' } # the generators' block
        elseif ($path -match '^migrations/') { $wide += 'db'; $add += 'ro-db' }
        elseif ($path -match '^\.sqlx/') { $wide += 'codegen'; $add += @('ro-db', 'ro-import', 'ro-content') }
        elseif ($path -match '^docs/data/mapping/') { $wide += 'codegen'; $add += @('ro-import', 'ro-server') } # ro-server/build.rs stamps them
        elseif ($path -match '^scripts/db/') { $add += @('ro-db', 'ro-server') } # grants.sql is built into ro-db
        elseif ($path -match '^(scripts/ops/|ops/|scripts/deploy\.sh$|docs/tools/monitoring\.md$)') { $add += 'ro-server' } # compared with the code by its tests
        elseif ($path -match '^docs/protocol/') { $wide += 'codegen' }
        elseif ($path -match '^tests/golden/') { $wide += 'golden' }
        elseif ($path -match '^config/') { $add += 'ro-server' }
        elseif ($path -match '^data/builds/') { $wide += 'codegen'; $add += @('ro-import', 'ro-server') }
        elseif ($path -match '^data/official-values/') { $wide += 'codegen' } # the generators' tracked values
        elseif ($path -eq 'deny.toml') { $wide += 'deny' }
        elseif ($path -eq '.config/nextest.toml') { } # a new test binary: its crate is affected and the category guard runs
        elseif ($path -eq 'Cargo.toml' -or $path -eq 'Cargo.lock') {
            $m = if ($path -eq 'Cargo.toml') { Get-CargoTomlPlan $graph } else { Get-CargoLockPlan $graph }
            if ($m.All) { $all = $true } else { $add += $m.Add }
            $note = $m.Detail
        }
        elseif ($NoDependents -and $path -match '^scripts/(ci\.(ps1|sh)|tests/test_ci_affected\.py)$') { $wide += 'ciscripts' } # K315
        elseif ($path -match '^(rust-toolchain\.toml|clippy\.toml|\.config/|\.cargo/|scripts/ci\.(ps1|sh)$)') { $all = $true }
        elseif ($path -match '^(docs/|graphify-out/|\.claude/|release/|scripts/lua/|scripts/(build|start)\.(bat|sh)$|scripts/release\.sh$|[^/]+\.md$|\.gitignore$|\.gitattributes$|\.env\.example$)') { }
        else { $all = $true } # unknown paths fail safe
        $what = @()
        if ($all) { $what += 'all' }
        if ($add.Count) { $what += "crates: $($add -join ' ')" }
        if ($wide.Count) { $what += "categories: $($wide -join ' ')" }
        if (-not $what.Count) { $what += 'fmt/clippy only' }
        if ($note) { $what[$what.Count - 1] += " ($note)" }
        $plan.Reasons += "$path -> $($what -join '; ')"
        if ($all) { $plan.All = $true }
        foreach ($w in $wide) { if ($plan.Wide -notcontains $w) { $plan.Wide += $w } }
        foreach ($a in $add) { $pkgs[$a] = $true }
    }
    # Reverse dependencies, transitively (all dependency kinds); none with -NoDependents (K315: the
    # rounds test only the changed crates, clippy still compiles the dependents, the phase close tests them).
    $queue = New-Object System.Collections.Queue
    if (-not $NoDependents) { foreach ($k in @($pkgs.Keys)) { $queue.Enqueue($k) } }
    while ($queue.Count -gt 0) {
        $p = $queue.Dequeue()
        foreach ($r in $graph.RDeps[$p]) {
            if (-not $pkgs.ContainsKey($r)) { $pkgs[$r] = $true; $queue.Enqueue($r) }
        }
    }
    $plan.Packages = @($pkgs.Keys | Sort-Object)
    return $plan
}

# ---------------------------------------------------------------- steps

function Invoke-Fmt { Invoke-Step 'cargo fmt' { cargo fmt --all --check } }
# The tests of the `affected` mapping of ci.ps1 and ci.sh (K315): Python, Windows PowerShell and the bash
# of Git for Windows; nothing is built (a fake `cargo` answers `cargo metadata`).
function Invoke-CiScriptTests {
    Invoke-Step 'ci script tests' { python scripts/tests/test_ci_affected.py }
    $script:CategoriesRun += 'ciscripts'
}
function Invoke-Clippy { Invoke-Step 'cargo clippy' { cargo clippy --workspace --all-targets -- -D warnings } }
function Invoke-Deny {
    Invoke-Step 'cargo deny' { cargo deny check }
    $script:CategoriesRun += 'deny'
}
function Invoke-SqlxOffline {
    # Proc macros are not re-run when an env var changes, so force the crates with `query!` macros to expand them offline (G-P8-05).
    # In a build directory of its own: a clean in the main one made every later step rebuild ro-db and
    # all crates that depend on it. There the crates with `query!` macros are cleaned only when the
    # offline data differs from the data of the last run, because cargo does not track `.sqlx/`.
    Invoke-Step 'sqlx offline data usable' {
        $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
        $stampFile = Join-Path $target 'sqlx-data.stamp'
        $stamp = (@(Get-ChildItem '.sqlx' -Filter '*.json' | Sort-Object Name | ForEach-Object { "$($_.Name) $((Get-FileHash $_.FullName).Hash)" }) -join "`n")
        $last = if (Test-Path $stampFile) { [IO.File]::ReadAllText((Resolve-Path $stampFile).Path) } else { $null }
        if ($stamp -cne $last) {
            cargo clean -p ro-db -p ro-content -p ro-import; if ($LASTEXITCODE -ne 0) { return }
            New-Item -ItemType Directory -Force $target | Out-Null
            [IO.File]::WriteAllText((Join-Path (Resolve-Path $target).Path 'sqlx-data.stamp'), $stamp)
        }
        $check = Join-Path $target 'sqlx-check'
        cargo clean -p ro-db -p ro-content -p ro-import --target-dir $check; if ($LASTEXITCODE -ne 0) { return }
        cargo check -p ro-db -p ro-content -p ro-import --all-targets --target-dir $check
    }
}
# The client build we serve: the one setting is client_build in config/*.toml.
function Get-ServedBuild {
    return (Select-String -Path config/production.toml -Pattern '^client_build = "(.+)"').Matches[0].Groups[1].Value
}
function Invoke-CodegenChecks {
    $build = Get-ServedBuild
    Invoke-Step 'ro-codegen validate' { cargo run -p ro-codegen -- validate --catalog catalog --build $build }
    # Generated code and documents must match the catalog (R-PROTO-4).
    Invoke-Step 'ro-codegen check' { cargo run -p ro-codegen -- check --catalog catalog --build $build }
    # Every mapping file obeys docs/data/mapping/_format.md, and every source file it names is in the
    # committed manifest of the snapshot (files of the asset exporter, Task 14E, are listed as pending).
    Invoke-Step 'ro-import check-mappings' { cargo run -p ro-import -- check-mappings --build $build }
    # The generators of the official values (K288, audit C-4): their tests, and `--check` that the tracked
    # files and migrations are what a run would write (gathering-stats reads the build snapshot).
    Invoke-Step 'gathering-stats tests' { python -m unittest discover -s tools/gathering-stats }
    Invoke-Step 'gathering-stats check' { python tools/gathering-stats/generate.py --check }
    Invoke-Step 'capture-content tests' { python -m unittest discover -s tools/capture-content }
    Invoke-Step 'capture-content check' { python tools/capture-content/generate.py --check }
    # K400: the monster calibration's tests, and that its tracked outputs are what a run would write.
    Invoke-Step 'monster-calibration tests' { python -m unittest discover -s tools/monster-calibration }
    Invoke-Step 'monster-calibration check' { python tools/monster-calibration/calibrate.py --check }
}
# The goldens of the recordings of client build 2026-12-04 (K272 (2), docs/tools/switch-build.md section 5): the
# protocol code is generated for 2026-12-04, the category runs (with `full` also its ignored tests), and the
# served build's code is generated again, so the tree is left as committed (also when a step fails: Stop-Ci).
# Refused while the generated folders hold changes, which the generation would overwrite.
function Invoke-OlderBuildGoldens {
    $served = Get-ServedBuild
    if ($served -eq $OlderBuild) { Stop-Ci "-Scope ${OlderBuildCategory}: config/production.toml serves $OlderBuild already; run -Scope golden" 2 }
    $dirty = @(git status --porcelain -- crates/ro-protocol/src/generated docs/protocol)
    if ($LASTEXITCODE -ne 0) { Stop-Ci 'git status failed' 1 }
    if ($dirty.Count) { Stop-Ci "-Scope ${OlderBuildCategory}: crates/ro-protocol/src/generated or docs/protocol has changes the generation would overwrite: $($dirty -join '; ')" 1 }
    $script:RestoreBuild = $served
    Invoke-Step "ro-codegen generate ($OlderBuild)" { cargo run -q -p ro-codegen -- generate --catalog catalog --build $OlderBuild }
    Invoke-TestCategory $OlderBuildCategory $null
    if ($want['full']) { Invoke-TestCategory $OlderBuildCategory $null -IgnoredOnly }
    $script:RestoreBuild = $null
    Invoke-Step "ro-codegen generate ($served)" { cargo run -q -p ro-codegen -- generate --catalog catalog --build $served }
    $left = @(git status --porcelain -- crates/ro-protocol/src/generated docs/protocol)
    if ($left.Count) { Stop-Ci "the generated folders differ from the commit after the generation of ${served}: $($left -join '; ')" 1 }
}

function Invoke-Uexport {
    # ro-uexport (.NET, tools/ro-uexport, task 14E): restore from the lock files (the only network step),
    # then build and run the unit tests offline. The tests never read the client paks. Windows only
    # (scripts/ci.sh has no .NET step, docs/tools/ro-uexport.md section 1).
    Push-Location tools/ro-uexport
    Invoke-Step 'ro-uexport restore' { dotnet restore --locked-mode }
    Invoke-Step 'ro-uexport build' { dotnet build --no-restore -c Release }
    Invoke-Step 'ro-uexport test' { dotnet test --no-build -c Release }
    Pop-Location
    $script:CategoriesRun += 'uexport'
}

function Invoke-UexportFull {
    # ro-uexport full tests (tools/ro-uexport/tests/RoUexport.FullTests, Phase 4 Task 4a): the committed
    # ground heights (data/zones) and navmeshes against a client of build 2026-12-23 and the build snapshot.
    # Not in the solution, so the `uexport` scope never runs them. They need RO_CLIENT_PAKS_DIR_2026_12_23
    # (else RO_CLIENT_PAKS_DIR when its program is of that build, K337, K341), RO_PAK_AES_KEY and
    # RO_USMAP_PATH_2026_12_23 or RO_USMAP_PATH (environment or .env; docs/tools/ro-uexport.md section 2a)
    # and fail without them: never skipped (R-TEST-2). Windows only.
    Push-Location tools/ro-uexport
    Invoke-Step 'ro-uexport full restore' { dotnet restore --locked-mode tests/RoUexport.FullTests }
    Invoke-Step 'ro-uexport full build' { dotnet build --no-restore -c Release tests/RoUexport.FullTests }
    Invoke-Step 'ro-uexport full test' { dotnet test --no-build -c Release tests/RoUexport.FullTests }
    Pop-Location
}

# ---------------------------------------------------------------- main

$script:ScopeList = @()
foreach ($s in $Scope) { foreach ($part in ($s -split ',')) { if ($part.Trim()) { $script:ScopeList += $part.Trim().ToLower() } } }
if ($script:ScopeList.Count -eq 0) { $script:ScopeList = @('all') }
$script:CategoriesRun = @()
foreach ($s in $script:ScopeList) {
    if ($KnownScopes -notcontains $s) {
        Write-Host "unknown scope '$s'; known: $($KnownScopes -join ', ')"
        exit 2
    }
}

$want = @{}
foreach ($s in $script:ScopeList) { $want[$s] = $true }
$affectedPackages = $null
if ($want['affected']) {
    Write-Host "==> affected (base $Base)"
    $plan = Get-AffectedPlan
    foreach ($r in $plan.Reasons) { Write-Host "    $r" }
    if (-not $plan.Reasons.Count) { Write-Host '    no changed file' }
    if ($plan.All) { $want['all'] = $true }
    foreach ($w in $plan.Wide) { $want[$w] = $true }
    $affectedPackages = $plan.Packages
    $mode = if ($NoDependents) { 'changed only, no reverse dependencies' } else { 'with reverse dependencies' }
    Write-Host "    affected crates ($mode): $(if ($affectedPackages.Count) { $affectedPackages -join ' ' } else { 'none' })"
}
if ($DryRun) {
    if (-not $want['affected']) { Write-Host 'dry run: -DryRun only prints the affected mapping; add -Scope affected'; exit 2 }
    $wide = @($want.Keys | Where-Object { @('affected', 'all') -notcontains $_ } | Sort-Object)
    Write-Host ("dry run: workspace={0} wide categories={1} crates={2}" -f `
            $(if ($want['all']) { 'all' } else { 'no' }), $(if ($wide.Count) { $wide -join ',' } else { 'none' }), `
            $(if ($affectedPackages.Count) { $affectedPackages -join ',' } else { 'none' }))
    exit 0
}

# `all` is exactly the pre-K72 gate (plus the category guard); it already covers quick/db/heavy/golden/codegen/deny.
if ($want['all']) {
    $script:CategoriesRun += @('quick', 'db', 'heavy', 'golden', 'codegen', 'deny')
    Invoke-Fmt
    Invoke-SqlxOffline
    Invoke-Clippy
    Invoke-CategoryGuard
    Assert-TestDbConfigured
    Invoke-TestCategory 'all' $null
    Invoke-Deny
    Invoke-CodegenChecks
    Invoke-Uexport
    Invoke-CiScriptTests
    if ($want['full']) { Invoke-TestCategory 'full' $null; Invoke-UexportFull }
    # `all` leaves out the parity category (the default profile's filter); a requested `parity`
    # still runs, after `full`: never dropped silently (R-TEST-2; acceptance: -Scope all,full,parity).
    if ($want['parity']) { Invoke-TestCategory 'parity' $null }
    # Likewise the goldens of 2026-12-04 (the default profile leaves them out too).
    if ($want[$OlderBuildCategory]) { Invoke-OlderBuildGoldens }
    $script:CategoriesRun = @($script:CategoriesRun | Select-Object -Unique)
    Write-Summary 'OK'
    exit 0
}

if ($want['quick'] -or $want['affected']) { Invoke-Fmt }
if ($want['codegen']) { Invoke-SqlxOffline }
if ($want['quick'] -or $want['affected']) { Invoke-Clippy }
$runsTests = $want['quick'] -or $want['db'] -or $want['heavy'] -or $want['golden'] -or ($null -ne $affectedPackages -and $affectedPackages.Count -gt 0)
if ($want['quick'] -or ($want['affected'] -and $runsTests)) { Invoke-CategoryGuard }
foreach ($cat in $TestCategories) {
    if ($cat -eq $OlderBuildCategory) { continue } # its own step below, around a generation
    if ($want[$cat]) { Invoke-TestCategory $cat $null }
    elseif ($null -ne $affectedPackages -and $affectedPackages.Count -gt 0 -and $NotAffectedCategories -notcontains $cat) {
        Invoke-TestCategory $cat $affectedPackages -AllowEmpty
    }
}
if ($want['full']) { Invoke-TestCategory 'full' $null; Invoke-UexportFull }
if ($want[$OlderBuildCategory]) { Invoke-OlderBuildGoldens }
if ($want['deny']) { Invoke-Deny }
if ($want['codegen']) {
    Invoke-CodegenChecks
    $script:CategoriesRun += 'codegen'
}
if ($want['uexport']) { Invoke-Uexport }
if ($want['ciscripts']) { Invoke-CiScriptTests }
if ($want['quick'] -or $want['affected']) { if ($script:CategoriesRun -notcontains 'quick') { $script:CategoriesRun = @('fmt+clippy') + $script:CategoriesRun } }
$script:CategoriesRun = @($script:CategoriesRun | Select-Object -Unique)
Write-Summary 'OK'
exit 0
