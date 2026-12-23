# Phase 0 acceptance (plan Task 22, spec section 17 "Phase 0", decisions K84-K87).
# Windows PowerShell 5.1; the Linux equivalent is added in Phase 1.
#
# Runs the eight acceptance steps and writes docs/phase-0/acceptance-report.md (one line per step with
# result, duration and key numbers, then the details and the links to the user approval records):
#   1  scripts/ci.ps1 (scope all)
#   2  cargo nextest run --workspace --run-ignored all (the `full` tests, full_counts included)
#   3  ro-import import + report --build <build> into a scratch database (diff 0 per table, schema-only
#      tables listed apart), then the seed tools level-spawner (K78) and copy-drops (K61, K79)
#   4  ro-codegen check
#   5  coverage report: records "required for Phase 1" that are not verified (spec section 17 wants 0)
#   6  ro-zlib oracle vectors (at least 432, all byte-exact)
#   7  NMT and TCP golden round trips (compared sample counts against fixtures.toml min_samples)
#   8  ro-server development boot against the scratch database, GET /health on loopback, Ctrl+C stop
#
# It BUILDS and TESTS, so it runs only through the test queue (ruling P72), from a worktree:
#   tq-submit.ps1 -Worktree <wt> -Name <task> -Command "& '.\scripts\phase0-acceptance.ps1'"
# Single steps while iterating: -Command "& '.\scripts\phase0-acceptance.ps1' -Steps 3,8". A run of a
# subset writes tmp/acceptance/acceptance-report.partial.md instead of the committed report.
#
# Secrets (R-SEC-1): RO_TEST_DB_URL is read from the .env of this checkout or of the main checkout (as
# scripts/sqlx-prepare.ps1 does) and only its database name is replaced by the per-run scratch database
# `rizeonline_acceptance_<pid>`. The URL reaches the tools only as RO_DB_URL / DATABASE_URL inside this
# process; it is never printed, and every captured output line is masked for the URLs and the password
# (as `:<password>@`) before it is shown or stored; at the end every stored file is checked for them. The scratch database is dropped at the end, also after a failure; scratch
# databases of runs whose process is gone are dropped first.
#
# Exit code: 0 when every step passed or is accepted by a recorded user decision, 1 otherwise, 2 on wrong
# arguments or a missing precondition of the script itself.
param(
    # The steps to run (1-8). A subset writes the partial report.
    [ValidateRange(1, 8)][int[]]$Steps = @(1, 2, 3, 4, 5, 6, 7, 8),
    # The client build of the snapshot, the catalog and the configuration.
    [string]$Build = '2026-12-04',
    # The report file. Default: docs/phase-0/acceptance-report.md for all steps, else the partial file.
    [string]$ReportPath = '',
    # Step 5: the user decision that accepts a count of not-verified Phase 1 records above the spec's 0
    # (K86, 2026-12-08: the remaining Phase 1 blockers are resolved in Phase 1). Empty: no acceptance.
    [string]$CoverageAcceptedBy = 'K86',
    # Internal: send Ctrl+C to the console of this process id and exit (used by step 8).
    [int]$SendCtrlC = 0
)

$ErrorActionPreference = 'Continue' # native exit codes are checked explicitly

# ---------------------------------------------------------------- Ctrl+C helper mode
# A console process gets Ctrl+C only from its own console. The server runs in a console of its own (step 8);
# this helper detaches from the caller's console, attaches to the server's, ignores the event itself and
# sends CTRL_C_EVENT to every process of that console (the server only).
function Add-ConsoleApi {
    if ('RoAcceptance.Console' -as [type]) { return }
    Add-Type -Namespace RoAcceptance -Name Console -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError = true)]
public static extern bool FreeConsole();
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError = true)]
public static extern bool AttachConsole(uint processId);
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError = true)]
public static extern bool SetConsoleCtrlHandler(System.IntPtr handler, bool add);
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError = true)]
public static extern bool GenerateConsoleCtrlEvent(uint ctrlEvent, uint processGroupId);
'@
}
if ($SendCtrlC -gt 0) {
    Add-ConsoleApi
    $CtrlCEvent = 0     # CTRL_C_EVENT
    $AllOfConsole = 0   # process group 0: every process attached to the console
    [void][RoAcceptance.Console]::FreeConsole()
    if (-not [RoAcceptance.Console]::AttachConsole([uint32]$SendCtrlC)) { [Environment]::Exit(3) }
    [void][RoAcceptance.Console]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
    if (-not [RoAcceptance.Console]::GenerateConsoleCtrlEvent($CtrlCEvent, $AllOfConsole)) { [Environment]::Exit(4) }
    Start-Sleep -Milliseconds 500 # stay attached until the event is delivered
    [void][RoAcceptance.Console]::FreeConsole()
    [Environment]::Exit(0)
}

# ---------------------------------------------------------------- setup

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$Utf8 = New-Object System.Text.UTF8Encoding $false
$AllSteps = @(1, 2, 3, 4, 5, 6, 7, 8)
$Selected = @($Steps | Sort-Object -Unique)
$Complete = ($Selected.Count -eq $AllSteps.Count)
$OutDir = Join-Path $Root 'tmp\acceptance'
New-Item -ItemType Directory -Force $OutDir | Out-Null
if (-not $ReportPath) {
    $ReportPath = if ($Complete) { Join-Path $Root 'docs\phase-0\acceptance-report.md' } else { Join-Path $OutDir 'acceptance-report.partial.md' }
}

# Documented criteria (not magic numbers):
# spec section 17 Phase 0 "Golden": ro-zlib is byte-exact on 432/432 samples.
$ZlibMinCases = 432
# spec section 17 Phase 0 "Catalog": every record required for Phase 1 is verified, i.e. 0 not verified.
$CoverageRequiredMax = 0
# The full-data tests read the Node prototype at this fixed path (tools/ro-codegen/tests/legacy_tcp.rs).
$LegacyRoot = 'C:/riseonlinepoc'
# Step 8: how long the dev boot may take until /health answers, and the clean stop after Ctrl+C
# (the admin API gets 5 s, ADMIN_SHUTDOWN_LIMIT in crates/ro-server/src/boot.rs, then the pool closes).
$BootTimeout = [TimeSpan]::FromSeconds(180)
$StopTimeout = [TimeSpan]::FromSeconds(30)
$ScratchPrefix = 'rizeonline_acceptance_'

$DecisionLog = 'docs/brainstorm/2026-12-06-decision-log.md'
$GapList = 'docs/phase-0/gap-list.md'
$Coverage = 'docs/protocol/coverage.md'
$Fixtures = "tests/golden/$Build/fixtures.toml"
$ZlibVectors = "tests/golden/$Build/vectors/zlib.json"

# The user approval records the report links (spec section 17 "Table design" and "Socket.IO spike",
# brief Step 2). Each decision id is checked against the decision log.
$TableGroups = @(
    @{ Group = '14a character and level'; Decisions = @('K68') },
    @{ Group = '14b items'; Decisions = @('K57', 'K58', 'K59') },
    @{ Group = '14c skills and magic'; Decisions = @('K53') },
    @{ Group = '14d quests'; Decisions = @('K59', 'K61') },
    @{ Group = '14e economy'; Decisions = @('K55', 'K56', 'K61') },
    @{ Group = '14f maps, NPCs, zones (world)'; Decisions = @('K63') },
    @{ Group = '14g pak DataTables'; Decisions = @('K65', 'K66') },
    @{ Group = '14h events and spawns'; Decisions = @('K64', 'K77', 'K78', 'K82', 'K83', 'K88', 'K89', 'K90') },
    @{ Group = '14i professions'; Decisions = @('K60', 'K70') }
)
$OtherApprovals = @(
    @{ What = 'Gap list approved'; Decisions = @('K84'); Link = "[gap-list.md](gap-list.md) section Approval" },
    @{ What = 'Phase 1 blockers lifted by decision (G-P1-03, -05, -07, -09)'; Decisions = @('K85'); Link = "[gap-list.md](gap-list.md) section 4" },
    @{ What = 'Phase 0 acceptance criterion (catalog coverage accepted with the gap list)'; Decisions = @('K86'); Link = "[gap-list.md](gap-list.md) C-33 (was G-P0-02)" },
    @{ What = 'Socket.IO spike (0.9d): continue with socketioxide =0.19.1, no Plan B'; Decisions = @('K54'); Link = "[socketio-spike.md](socketio-spike.md) section Decision; gap list C-20" },
    @{ What = 'History before push: Phase 0 squashed into one commit on main, branches kept local'; Decisions = @('K87'); Link = "[gap-list.md](gap-list.md) G-P0-07 (executed at the finish)" },
    @{ What = 'Phase 1 plan: answers to its open questions'; Decisions = @('K91'); Link = "[Phase 1 plan](../superpowers/plans/2026-12-08-phase-1-enter-world.md)" }
)

# ---------------------------------------------------------------- secrets

$Secrets = New-Object System.Collections.Generic.List[string]
function Hide-Secret([string]$Line) {
    foreach ($s in $Secrets) { if ($s) { $Line = $Line.Replace($s, '***') } }
    return $Line
}

# RO_TEST_DB_URL: this checkout's .env, else the main checkout's (scripts/sqlx-prepare.ps1 does the same).
function Get-TestDbUrl {
    $file = Join-Path $Root '.env'
    if (-not (Test-Path $file)) {
        $common = & git -C $Root rev-parse --path-format=absolute --git-common-dir
        if ($LASTEXITCODE -eq 0 -and $common) { $file = Join-Path (Split-Path -Parent $common.Trim()) '.env' }
    }
    if ($env:RO_TEST_DB_URL -and $env:RO_TEST_DB_URL.Trim()) { return $env:RO_TEST_DB_URL.Trim() }
    if (-not (Test-Path $file)) { return $null }
    $value = $null
    foreach ($line in Get-Content $file) {
        if ($line -match '^\s*RO_TEST_DB_URL\s*=\s*(.*?)\s*$') { $value = $Matches[1].Trim('"', "'") }
    }
    return $value
}

# ---------------------------------------------------------------- helpers

# Runs a native command, shows and keeps its output (stdout and stderr, masked), writes it to
# tmp/acceptance/<LogName>. Returns @{ Code; Lines; Log }.
function Invoke-Native {
    param([string]$LogName, [string]$Exe, [string[]]$Arguments)
    $log = Join-Path $OutDir $LogName
    $lines = New-Object System.Collections.Generic.List[string]
    Write-Host "==> $Exe $(Hide-Secret ($Arguments -join ' '))"
    & $Exe @Arguments 2>&1 | ForEach-Object {
        $line = Hide-Secret ([string]$_)
        $lines.Add($line)
        Write-Host $line
    }
    $code = $LASTEXITCODE
    [System.IO.File]::WriteAllLines($log, $lines, $Utf8)
    return [pscustomobject]@{ Code = $code; Lines = $lines.ToArray(); Log = $log }
}

function Get-RelativePath([string]$Path) {
    $full = [System.IO.Path]::GetFullPath($Path)
    if ($full.StartsWith($Root, [System.StringComparison]::OrdinalIgnoreCase)) { $full = $full.Substring($Root.Length).TrimStart('\') }
    return ($full -replace '\\', '/')
}

# The decision log row of one decision (`| K85 | title | text |`), or $null.
$script:DecisionRows = $null
function Get-Decision([string]$Id) {
    if ($null -eq $script:DecisionRows) {
        $script:DecisionRows = @{}
        foreach ($line in Get-Content -Encoding UTF8 $DecisionLog) {
            if ($line -match '^\|\s*(K\d+)\s*\|\s*([^|]*?)\s*\|') { $script:DecisionRows[$Matches[1]] = @{ Title = $Matches[2]; Row = $line } }
        }
    }
    return $script:DecisionRows[$Id]
}

# nextest's final line: `Summary [ 12.345s] 10 tests run: 10 passed, 0 skipped`.
function Get-NextestSummary([string[]]$Lines) {
    $summary = $Lines | Where-Object { $_ -match '^\s*Summary \[' } | Select-Object -Last 1
    $r = @{ Run = 0; Passed = 0; Failed = 0; Skipped = 0; Line = '' }
    if (-not $summary) { return $r }
    $r.Line = $summary.Trim()
    if ($summary -match '(\d+) tests? run: (\d+) passed') { $r.Run = [int]$Matches[1]; $r.Passed = [int]$Matches[2] }
    if ($summary -match '(\d+) failed') { $r.Failed = [int]$Matches[1] }
    if ($summary -match '(\d+) skipped') { $r.Skipped = [int]$Matches[1] }
    return $r
}

# `<binary-id> <test name>` of every PASS line of a nextest run.
function Get-PassedTests([string[]]$Lines) {
    $set = @{}
    foreach ($l in $Lines) {
        if ($l -match '^\s*PASS \[[^\]]*\]\s+(?:\(\s*\d+/\d+\)\s+)?(\S+)\s+(.+?)\s*$') { $set["$($Matches[1]) $($Matches[2])"] = $true }
    }
    return $set
}

function Get-TargetDir {
    if ($env:CARGO_TARGET_DIR) { return $env:CARGO_TARGET_DIR }
    $json = & cargo metadata --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
    return (($json -join "`n") | ConvertFrom-Json).target_directory
}

# A value from `[section]` of a small TOML file (fixtures.toml): `key = <integer>`.
function Get-TomlInt([string]$Path, [string]$Section, [string]$Key) {
    $in = $false
    foreach ($line in Get-Content $Path) {
        if ($line -match '^\s*\[([^\]]+)\]\s*$') { $in = ($Matches[1] -eq $Section); continue }
        if ($in -and $line -match ('^\s*' + [regex]::Escape($Key) + '\s*=\s*(\d+)\s*$')) { return [int]$Matches[1] }
    }
    throw "$Path has no integer $Key in [$Section]"
}

# ---------------------------------------------------------------- scratch database (steps 3 and 8)

# The test database URL, read and parsed ONCE at setup, before any step runs, so the output of every step
# (also the CI gate and the test run of steps 1 and 2) is masked. $null when RO_TEST_DB_URL is not set or
# not a URL: steps 1 and 2 then fail on their own (no skip), steps 3 and 8 refuse to start.
$script:TestDb = $null
$script:TestDbProblem = 'RO_TEST_DB_URL is not set (environment, this checkout''s .env or the main checkout''s .env); the scratch database needs it (R-TEST-2: no skip)'
function Initialize-Secrets {
    $base = Get-TestDbUrl
    if (-not $base) { return }
    # The raw value is a secret even when it does not parse.
    $Secrets.Add($base)
    # scheme://[user[:password]@]host[:port][/database][?query]: only the database name is replaced.
    $pattern = '^(?<scheme>[A-Za-z][A-Za-z0-9+.-]*://)(?:(?<user>[^:@/]*)(?::(?<password>[^@/]*))?@)?' +
        '(?<host>[^:/?#]+)(?::(?<port>\d+))?(?:/[^?#]*)?(?<query>\?[^#]*)?$'
    if ($base -notmatch $pattern) { $script:TestDbProblem = 'RO_TEST_DB_URL is not a postgres URL of the form scheme://user@host/database'; return }
    $parts = @{}
    foreach ($k in 'scheme', 'user', 'password', 'host', 'port', 'query') { $parts[$k] = $Matches[$k] }
    $authority = $base.Substring($parts.scheme.Length).Split('/?#')[0]
    $name = $ScratchPrefix + $PID
    $script:TestDb = @{ Parts = $parts; Authority = $authority; Name = $name; Url = ($parts.scheme + $authority + '/' + $name + $parts.query) }
    $Secrets.Add($script:TestDb.Url)
    # The password is masked in its URL form (`:<password>@`): alone it may be a short string that also
    # occurs in ordinary output.
    if ($parts.password) { $Secrets.Add(':' + $parts.password + '@') }
}

$script:Db = $null
function Initialize-ScratchDb {
    if ($null -ne $script:Db) { return }
    if ($null -eq $script:TestDb) { throw $script:TestDbProblem }
    $script:Db = $script:TestDb.Clone()
    $name = $script:Db.Name
    Remove-StaleScratchDb
    $env:DATABASE_URL = $script:Db.Url
    $r = Invoke-Native 'scratch-db-create.log' 'cargo' @('sqlx', 'database', 'create', '--no-dotenv')
    Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
    if ($r.Code -ne 0) { $script:Db.Created = $false; throw "creating the scratch database $name failed (exit code $($r.Code)); needs sqlx-cli 0.9.1" }
    $script:Db.Created = $true
    $env:RO_DB_URL = $script:Db.Url
}

function Get-DbUrl([string]$Name) { return $script:Db.Parts.scheme + $script:Db.Authority + '/' + $Name + $script:Db.Parts.query }

# Scratch databases of acceptance runs whose process is gone. psql gets the connection only through PG*
# variables; without psql they are left (warning).
function Remove-StaleScratchDb {
    $psql = Get-Command psql -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
    if (-not $psql) {
        $psql = Get-ChildItem 'C:\Program Files\PostgreSQL\*\bin\psql.exe' -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $psql) { Write-Host 'WARNING: psql not found, stale scratch databases are not swept'; return }
    $saved = @{}
    foreach ($k in 'PGHOST', 'PGPORT', 'PGUSER', 'PGPASSWORD', 'PGDATABASE') { $saved[$k] = [Environment]::GetEnvironmentVariable($k) }
    try {
        $p = $script:Db.Parts
        $env:PGHOST = $p.host
        $env:PGPORT = if ($p.port) { $p.port } else { '5432' }
        $env:PGUSER = [System.Uri]::UnescapeDataString([string]$p.user)
        $env:PGPASSWORD = [System.Uri]::UnescapeDataString([string]$p.password)
        $env:PGDATABASE = 'postgres'
        $names = & $psql -X -A -t -c "SELECT datname FROM pg_database WHERE datname LIKE 'rizeonline\_acceptance\_%'"
        if ($LASTEXITCODE -ne 0) { Write-Host "WARNING: listing scratch databases failed (exit code $LASTEXITCODE), not swept"; return }
    }
    finally {
        foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    }
    foreach ($n in @($names | ForEach-Object { "$_".Trim() } | Where-Object { $_ })) {
        if ($n -notmatch ('^' + $ScratchPrefix + '(\d+)$')) { continue }
        if (Get-Process -Id ([int]$Matches[1]) -ErrorAction SilentlyContinue) { continue } # still running
        $env:DATABASE_URL = Get-DbUrl $n
        $r = Invoke-Native "scratch-db-drop-stale.log" 'cargo' @('sqlx', 'database', 'drop', '-y', '--force', '--no-dotenv')
        Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
        if ($r.Code -ne 0) { Write-Host "WARNING: could not drop the stale scratch database $n" }
    }
}

function Remove-ScratchDb {
    if ($null -eq $script:Db -or -not $script:Db.Created) { return $true }
    $env:DATABASE_URL = $script:Db.Url
    $r = Invoke-Native 'scratch-db-drop.log' 'cargo' @('sqlx', 'database', 'drop', '-y', '--force', '--no-dotenv')
    Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
    # Still "created" (so the caller reports it and nothing claims it is gone) when the drop failed.
    $script:Db.Created = ($r.Code -ne 0)
    return ($r.Code -eq 0)
}

# ---------------------------------------------------------------- steps
# Each step returns @{ Status = 'pass' | 'fail' | 'accepted'; Numbers = '<key numbers>'; Details = @(<md lines>) }.

function Invoke-Step1 {
    $r = Invoke-Native 'step1-ci.log' 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Root 'scripts\ci.ps1'), '-Scope', 'all')
    $summary = $r.Lines | Where-Object { $_ -match '^CI (OK|FAILED):' } | Select-Object -Last 1
    $steps = @($r.Lines | Where-Object { $_ -match '^\s{4}\S.*\s(ok|FAILED|none)\s+[\d.,]+s' } | ForEach-Object { $_.Trim() })
    $ok = ($r.Code -eq 0 -and $summary -match '^CI OK:')
    $numbers = if ($summary) { ($summary -replace '^CI (OK|FAILED):\s*', '') } else { "no CI summary line, exit code $($r.Code)" }
    $details = @('Steps of `scripts/ci.ps1 -Scope all`:', '', '```text') + $steps + @('```')
    return @{ Status = $(if ($ok) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

function Invoke-Step2 {
    if (-not (Test-Path $LegacyRoot -PathType Container)) {
        return @{ Status = 'fail'; Numbers = "$LegacyRoot (the Node prototype) is missing; the full tests never skip (R-TEST-2)"; Details = @() }
    }
    $list = Invoke-Native 'step2-ignored-list.log' 'cargo' @('nextest', 'list', '--workspace', '--run-ignored', 'only', '-T', 'oneline')
    if ($list.Code -ne 0) { return @{ Status = 'fail'; Numbers = "cargo nextest list failed (exit code $($list.Code))"; Details = @() } }
    # `<binary-id> <test name>` lines (stdout); build progress and warnings on stderr do not match.
    $ignored = @($list.Lines | Where-Object { $_ -cmatch '^[a-z0-9_-]+(::[A-Za-z0-9_/.-]+)? [A-Za-z0-9_:]+$' })
    $r = Invoke-Native 'step2-nextest-all.log' 'cargo' @('nextest', 'run', '--workspace', '--run-ignored', 'all')
    $s = Get-NextestSummary $r.Lines
    $passed = Get-PassedTests $r.Lines
    $missing = @($ignored | Where-Object { -not $passed.ContainsKey($_) })
    $fullCounts = @($ignored | Where-Object { $_ -match ' (\S+::)?full_counts$' })
    $problems = @()
    if ($r.Code -ne 0) { $problems += "exit code $($r.Code)" }
    if ($s.Run -eq 0) { $problems += 'no test ran (vacuum guard, R-TEST-3)' }
    if ($s.Failed -gt 0 -or $s.Passed -ne $s.Run) { $problems += "$($s.Failed) failed" }
    if ($ignored.Count -eq 0) { $problems += 'no ignored (full) test listed' }
    if ($fullCounts.Count -eq 0) { $problems += 'no full_counts test listed' }
    if ($missing.Count -gt 0) { $problems += "$($missing.Count) ignored test(s) without a PASS line" }
    $numbers = "$($s.Run) tests run, $($s.Passed) passed, $($s.Failed) failed, $($s.Skipped) skipped; of them $($ignored.Count) ``#[ignore]`` (full) tests, $($ignored.Count - $missing.Count) passed, $($fullCounts.Count) ``full_counts``"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    $details = @('The `#[ignore]` (full) tests of the run:', '') + @($ignored | ForEach-Object { "- ``$_``: $(if ($passed.ContainsKey($_)) { 'PASS' } else { 'NOT PASSED' })" })
    if ($s.Line) { $details += @('', "nextest: ``$($s.Line)``") }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

$script:Exes = $null
function Get-Exes {
    if ($null -ne $script:Exes) { return $script:Exes }
    $b = Invoke-Native 'build-tools.log' 'cargo' @('build', '-p', 'ro-import', '-p', 'ro-server')
    if ($b.Code -ne 0) { throw "cargo build -p ro-import -p ro-server failed (exit code $($b.Code))" }
    $target = Get-TargetDir
    $script:Exes = @{ Import = (Join-Path $target 'debug\ro-import.exe'); Server = (Join-Path $target 'debug\ro-server.exe') }
    foreach ($e in $script:Exes.Values) { if (-not (Test-Path $e)) { throw "missing $e after the build" } }
    return $script:Exes
}

function Invoke-Step3 {
    Initialize-ScratchDb
    $exes = Get-Exes
    $problems = @()
    $details = @()

    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $imp = Invoke-Native 'step3-import.log' $exes.Import @('import', '--build', $Build)
    $importSeconds = [int]$clock.Elapsed.TotalSeconds
    $imported = $imp.Lines | Where-Object { $_ -match '^\d+ tables imported$' } | Select-Object -Last 1
    if ($imp.Code -ne 0) { $problems += "import exit code $($imp.Code)" }

    $rep = Invoke-Native 'step3-report.log' $exes.Import @('report', '--build', $Build)
    $tables = @()
    $section = ''
    $schemaOnly = @()
    foreach ($l in $rep.Lines) {
        if ($l -match '^(\S+)\s+(-?\d+)\s+(-?\d+)\s+(-?\d+)\s+(-?\d+)\s+(-?\d+)\s+(-?\d+)\s+(-?\d+)\s+(\S+)(\s+DIFFERENT)?\s*$') {
            $tables += [pscustomobject]@{ Table = $Matches[1]; Source = [long]$Matches[2]; Collapsed = [long]$Matches[3]; Db = [long]$Matches[4]; Diff = [long]$Matches[5]
                Missing = [long]$Matches[6]; Extra = [long]$Matches[7]; Changed = [long]$Matches[8]; Build = $Matches[9]; Different = [bool]$Matches[10] }
            continue
        }
        if ($l -match '^(\S.*):$') { $section = $Matches[1]; continue }
        if ($section -eq 'schema only, no rows expected' -and $l -match '^\s{2}(\S+)\s*$') { $schemaOnly += $Matches[1] }
    }
    $nonZero = @($tables | Where-Object { $_.Diff -ne 0 -or $_.Missing -ne 0 -or $_.Extra -ne 0 -or $_.Changed -ne 0 -or $_.Different -or $_.Build -ne $Build })
    $parity = $rep.Lines | Where-Object { $_ -match '^(parity with|DIFFERENT from) build' } | Select-Object -Last 1
    if ($rep.Code -ne 0) { $problems += "report exit code $($rep.Code)" }
    if ($tables.Count -eq 0) { $problems += 'the report lists no table (vacuum guard, R-TEST-3)' }
    if ($nonZero.Count -gt 0) { $problems += "$($nonZero.Count) table(s) differ" }
    if ($parity -notmatch '^parity with build') { $problems += 'no parity line' }
    $sourceRows = ($tables | Measure-Object -Property Source -Sum).Sum
    $dbRows = ($tables | Measure-Object -Property Db -Sum).Sum

    $seed = Invoke-Native 'step3-level-spawner.log' $exes.Import @('level-spawner', '--build', $Build)
    if ($seed.Code -ne 0) { $problems += "level-spawner exit code $($seed.Code)" }
    $drops = Invoke-Native 'step3-copy-drops.log' $exes.Import @('copy-drops')
    if ($drops.Code -ne 0) { $problems += "copy-drops exit code $($drops.Code)" }

    $numbers = "$($tables.Count) imported tables, diff 0 in $($tables.Count - $nonZero.Count) of them ($sourceRows source rows, $dbRows db rows); $($schemaOnly.Count) schema-only tables; import $importSeconds s; level-spawner exit $($seed.Code), copy-drops exit $($drops.Code)"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }

    $details += "``ro-import import --build $Build`` (exit $($imp.Code)): $(if ($imported) { $imported } else { 'no summary line' }). ``ro-import report --build $Build`` (exit $($rep.Code)): $(if ($parity) { $parity } else { 'no parity line' })."
    $details += ''
    $details += '| Table | Source rows | Collapsed | DB rows | Diff | Missing | Extra | Changed | Imported build |'
    $details += '|---|---:|---:|---:|---:|---:|---:|---:|---|'
    foreach ($t in $tables) {
        $mark = if ($nonZero -contains $t) { ' **DIFFERENT**' } else { '' }
        $details += "| ``$($t.Table)`` | $($t.Source) | $($t.Collapsed) | $($t.Db) | $($t.Diff) | $($t.Missing) | $($t.Extra) | $($t.Changed) | $($t.Build)$mark |"
    }
    $details += ''
    $details += "Schema-only tables (K27, no rows expected, excluded from parity): $($schemaOnly.Count)"
    $details += ''
    $details += @($schemaOnly | ForEach-Object { "- ``$_``" })
    $details += ''
    $details += "``ro-import level-spawner --build $Build`` (K78, exit $($seed.Code)):"
    $details += ''
    $details += '```text'
    $details += @($seed.Lines | Where-Object { $_ -match '^\S+: \d+ seed row\(s\)|^(dropped|excluded|blocked|removed): |^the tables hold|^rows differ' })
    $details += '```'
    $details += ''
    $details += "``ro-import copy-drops`` (K61, K79, exit $($drops.Code)):"
    $details += ''
    $details += '```text'
    $details += @($drops.Lines | Where-Object { $_ -match '^\S+: \d+ row\(s\) from the client lists|^the operator tables|^rows differ|^blocked rows' })
    $details += '```'
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

function Invoke-Step4 {
    $r = Invoke-Native 'step4-codegen-check.log' 'cargo' @('run', '-q', '-p', 'ro-codegen', '--', 'check', '--catalog', 'catalog', '--build', $Build)
    $line = $r.Lines | Where-Object { $_ -match '^generated files are (current|not current)' } | Select-Object -Last 1
    $ok = ($r.Code -eq 0 -and $line -match '^generated files are current')
    $numbers = if ($line) { "``$line``" } else { "no result line, exit code $($r.Code)" }
    if (-not $ok -and $line) { $numbers += ", exit code $($r.Code)" }
    return @{ Status = $(if ($ok) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = @() }
}

function Invoke-Step5 {
    # The "Required for phase 1" section of the generated coverage report: one top-level item per record,
    # `- <kind> `<name>`: complete` or `- <kind> `<name>`:` followed by its open points.
    $items = @()
    $current = $null
    $in = $false
    foreach ($l in Get-Content -Encoding UTF8 $Coverage) {
        if ($l -match '^## ') { $in = ($l -match '^## Required for phase 1\s*$'); continue }
        if (-not $in) { continue }
        if ($l -match '^- (\S+) `([^`]+)`:\s*(complete)?\s*$') {
            $current = [pscustomobject]@{ Kind = $Matches[1]; Name = $Matches[2]; Complete = [bool]$Matches[3]; Points = 0 }
            $items += $current
        }
        elseif ($l -match '^\s+- ' -and $null -ne $current) { $current.Points++ }
    }
    $open = @($items | Where-Object { -not $_.Complete })
    # Phase 1 blockers of the gap list (section 4, column P1 = B) and those lifted by decision K85.
    $blockers = @()
    foreach ($l in Get-Content -Encoding UTF8 $GapList) {
        if ($l -match '^\|\s*(G-P1-\d+)\s*\|.*?\|\s*1\s*\|\s*B\s*\|') { $blockers += $Matches[1] }
    }
    if ($blockers.Count -eq 0) {
        # Vacuum guard: the gap list always had Phase 1 blockers; none parsed means its table layout changed.
        return @{ Status = 'fail'; Numbers = "no Phase 1 blocker (P1 = B) parsed from $GapList section 4: its table layout changed (vacuum guard)"; Details = @() }
    }
    $k85 = Get-Decision 'K85'
    $lifted = @()
    if ($k85) { $lifted = @([regex]::Matches($k85.Row, 'G-P1-\d+') | ForEach-Object { $_.Value } | Sort-Object -Unique) }
    $remaining = @($blockers | Where-Object { $lifted -notcontains $_ })
    $byKind = ($open | Group-Object Kind | Sort-Object Name | ForEach-Object { "$($_.Count) $($_.Name)" }) -join ', '
    $numbers = "$($open.Count) of $($items.Count) records required for Phase 1 not verified ($byKind; criterion $CoverageRequiredMax, spec section 17); gap list Phase 1 blockers: $($blockers.Count), lifted by K85: $($lifted -join ', '), open: $($remaining -join ', ')"
    if ($items.Count -eq 0) {
        return @{ Status = 'fail'; Numbers = "the coverage report lists no record required for Phase 1 (vacuum guard)"; Details = @() }
    }
    $status = 'fail'
    if ($open.Count -le $CoverageRequiredMax) { $status = 'pass' }
    elseif ($CoverageAcceptedBy) {
        $d = Get-Decision $CoverageAcceptedBy
        if ($d) { $status = 'accepted'; $numbers += "; accepted by $CoverageAcceptedBy ($($d.Title))" }
        else { $numbers += "; decision $CoverageAcceptedBy not found in the decision log" }
    }
    $details = @("Records of ``$Coverage`` section ""Required for phase 1"" that are not verified (open points per record):", '')
    $details += @($open | ForEach-Object { "- $($_.Kind) ``$($_.Name)``: $($_.Points) open point(s)" })
    $details += ''
    $details += "Phase 1 blockers of the gap list (P1 = B): $($blockers -join ', ')."
    $details += "Lifted by decision K85: $($lifted -join ', '). Still open$(if ($status -eq 'accepted') { ", accepted for Phase 0 by $CoverageAcceptedBy" }): $($remaining -join ', ')."
    return @{ Status = $status; Numbers = $numbers; Details = $details }
}

function Invoke-Step6 {
    # The oracle's cases: one `input_hex` per case (the file is too large for ConvertFrom-Json of PowerShell 5.1).
    $cases = ([regex]::Matches([System.IO.File]::ReadAllText((Join-Path $Root $ZlibVectors)), '"input_hex"\s*:')).Count
    $r = Invoke-Native 'step6-zlib.log' 'cargo' @('nextest', 'run', '--workspace', '-E', 'binary_id(ro-zlib::vectors)')
    $s = Get-NextestSummary $r.Lines
    $problems = @()
    if ($r.Code -ne 0) { $problems += "exit code $($r.Code)" }
    if ($cases -lt $ZlibMinCases) { $problems += "only $cases cases, need $ZlibMinCases (spec section 17)" }
    if ($s.Run -eq 0 -or $s.Failed -gt 0 -or $s.Passed -ne $s.Run) { $problems += "$($s.Failed) of $($s.Run) tests failed" }
    $numbers = "$cases vectors (at least $ZlibMinCases), byte-exact compress and inflate of all of them: ``ro-zlib::vectors`` $($s.Passed)/$($s.Run) tests passed"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = @() }
}

function Invoke-Step7 {
    $nmtMin = Get-TomlInt $Fixtures 'nmt' 'min_samples'
    $tcpMin = Get-TomlInt $Fixtures 'tcp-frames' 'min_samples'
    $r = Invoke-Native 'step7-golden.log' 'cargo' @('nextest', 'run', '--workspace', '--success-output', 'final', '-E', 'binary_id(ro-net-ue::nmt_golden) | binary_id(ro-protocol::tcp_roundtrip)')
    $s = Get-NextestSummary $r.Lines
    # The counts the tests print (R-TEST-3); -1 when a line is missing.
    $nmtOk = -1; $nmtAll = -1; $cuts = -1; $tcpOk = -1; $tcpAll = -1; $noLayout = -1
    foreach ($l in $r.Lines) {
        if ($l -match 'nmt round trip: (\d+) bit-exact of (\d+) records, (\d+) failures') { $nmtOk = [int]$Matches[1]; $nmtAll = [int]$Matches[2] }
        elseif ($l -match 'nmt truncation: (\d+) cuts rejected, (\d+) failures') { $cuts = [int]$Matches[1] }
        elseif ($l -match 'tcp round trip: (\d+) byte-exact of (\d+) records, (\d+) failures, (\d+) without layout') { $tcpOk = [int]$Matches[1]; $tcpAll = [int]$Matches[2]; $noLayout = [int]$Matches[4] }
    }
    $problems = @()
    if ($r.Code -ne 0) { $problems += "exit code $($r.Code)" }
    if ($s.Run -eq 0 -or $s.Failed -gt 0 -or $s.Passed -ne $s.Run) { $problems += "$($s.Failed) of $($s.Run) tests failed" }
    if ($nmtOk -lt $nmtMin) { $problems += "NMT compared $nmtOk, lower bound $nmtMin" }
    if ($tcpOk -lt $tcpMin) { $problems += "TCP compared $tcpOk, lower bound $tcpMin" }
    $numbers = "NMT $nmtOk of $nmtAll records bit-exact (lower bound $nmtMin), $cuts truncations rejected; TCP $tcpOk of $tcpAll payloads byte-exact (lower bound $tcpMin), $noLayout without layout; $($s.Passed)/$($s.Run) tests passed"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = @() }
}

# GET on loopback without any proxy. Returns @{ Status; Body } or $null when nothing answers.
function Invoke-LoopbackGet([string]$Url) {
    try {
        $req = [System.Net.HttpWebRequest]::Create($Url)
        $req.Proxy = $null
        $req.Timeout = 5000
        $resp = $req.GetResponse()
        try {
            $reader = New-Object System.IO.StreamReader($resp.GetResponseStream())
            return @{ Status = [int]$resp.StatusCode; Body = $reader.ReadToEnd() }
        }
        finally { $resp.Close() }
    }
    catch {
        # PowerShell may wrap the WebException of a method call in a MethodInvocationException.
        $ex = $_.Exception
        while ($null -ne $ex -and -not ($ex -is [System.Net.WebException])) { $ex = $ex.InnerException }
        if ($null -ne $ex -and $null -ne $ex.Response) { return @{ Status = [int]$ex.Response.StatusCode; Body = '' } }
        return $null
    }
}

function Invoke-Step8 {
    Initialize-ScratchDb
    $exes = Get-Exes
    # A free loopback port for the admin API.
    $listener = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback, 0)
    $listener.Start(); $port = $listener.LocalEndpoint.Port; $listener.Stop()
    # The development configuration with the admin bind and the log directory of this run. The database
    # URL comes from RO_DB_URL (the scratch database), the token (if any) from the environment.
    $text = [System.IO.File]::ReadAllText((Join-Path $Root 'config\development.toml'))
    if ($text -notmatch '(?m)^mode\s*=\s*"development"\s*$') { throw 'config/development.toml is not in mode "development"' }
    if ($text -notmatch ('(?m)^client_build\s*=\s*"' + [regex]::Escape($Build) + '"\s*$')) { throw "config/development.toml is not of build $Build" }
    $logDir = Join-Path $OutDir 'server-logs'
    Remove-Item -Recurse -Force $logDir -ErrorAction SilentlyContinue
    $bind = [regex]::Matches($text, '(?m)^bind\s*=\s*"[^"]*"\s*$')
    $dir = [regex]::Matches($text, '(?m)^dir\s*=\s*"[^"]*"\s*$')
    if ($bind.Count -ne 1 -or $dir.Count -ne 1) { throw 'config/development.toml: expected one admin `bind` and one log `dir` line' }
    $text = $text.Replace($bind[0].Value, "bind = ""127.0.0.1:$port""").Replace($dir[0].Value, "dir = '$logDir'")
    # The rows of this run serve Dorion channel 1 only: the development seats of Dorion's channels
    # ([[channel_capacity]], Task 24) would name a channel row the run does not have.
    $text = [regex]::Replace($text, '(?ms)^\[\[channel_capacity\]\].*?(?=^\[|\z)', '')
    $config = Join-Path $OutDir 'development.acceptance.toml'
    [System.IO.File]::WriteAllText($config, $text, $Utf8)

    # K116: the listeners are game-server rows. The scratch database gets the rows of this run, replacing
    # what is there (the development seed of step 3): every listener on loopback with a port the system
    # chooses (0), the zone endpoint on a free UDP/TCP pair (TCP = UDP + the catalog fact tcp.port_offset).
    $offset = $null
    $inFact = $false
    foreach ($l in Get-Content (Join-Path $Root 'catalog\tcp\facts.toml')) {
        if ($l -match '^key\s*=\s*"tcp\.port_offset"') { $inFact = $true; continue }
        if ($inFact -and $l -match '^value\s*=\s*(\d+)') { $offset = [int]$Matches[1]; break }
        if ($l -match '^\[\[') { $inFact = $false }
    }
    if ($null -eq $offset) { throw 'no tcp.port_offset fact in catalog/tcp/facts.toml' }
    $zoneUdp = $null
    $rng = New-Object System.Random
    for ($try = 0; $try -lt 200 -and $null -eq $zoneUdp; $try++) {
        $p = $rng.Next(20000, [math]::Min(49151, 65535 - $offset))
        try {
            $u = New-Object System.Net.Sockets.UdpClient ([System.Net.IPEndPoint]::new([System.Net.IPAddress]::Loopback, $p)); $u.Close()
            $t = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback, ($p + $offset)); $t.Start(); $t.Stop()
            $zoneUdp = $p
        }
        catch { }
    }
    if ($null -eq $zoneUdp) { throw 'no free zone port pair found' }
    $rows = @('[server]', 'id = 1', 'name = "Rizeonline"', 'shard_name = "Rizeonline"')
    foreach ($service in 'login_tls', 'chat_auction', 'clan', 'subevent', 'game_events') {
        $rows += @('', '[[listener]]', "service = ""$service""", 'listen_ip = "127.0.0.1"', 'port = 0')
    }
    $rows += @('', '[[zone_endpoint]]', 'endpoint_id = 1', 'listen_ip = "127.0.0.1"', 'advertised_ip = "127.0.0.1"', "udp_port = $zoneUdp",
        'channels = [{ zone_id = 7000, channel = 1 }]')
    $rowsFile = Join-Path $OutDir 'game-server-rows.acceptance.toml'
    [System.IO.File]::WriteAllLines($rowsFile, [string[]]$rows, $Utf8)
    $rowsRun = Invoke-Native 'step8-game-server-rows.log' $exes.Import @('game-server-rows', '--replace', '--file', $rowsFile)
    if ($rowsRun.Code -ne 0) { throw "ro-import game-server-rows failed (exit code $($rowsRun.Code))" }

    $problems = @()
    $health = $null
    # A process inherits "ignore Ctrl+C" from its creator (SetConsoleCtrlHandler(NULL, TRUE), also implied
    # by CREATE_NEW_PROCESS_GROUP, which the queue runner's processes may carry); with it set, the server's
    # Ctrl+C handler is never called. Restore normal Ctrl+C processing in this process before the start so
    # the server inherits it. This process stays safe: the event goes only to the server's own console.
    Add-ConsoleApi
    [void][RoAcceptance.Console]::SetConsoleCtrlHandler([IntPtr]::Zero, $false)
    $proc = Start-Process -FilePath $exes.Server -ArgumentList @('--config', "`"$config`"") -WorkingDirectory $Root -WindowStyle Hidden -PassThru
    $null = $proc.Handle # keeps the exit code readable after the process ends
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed -lt $BootTimeout -and -not $proc.HasExited) {
        $health = Invoke-LoopbackGet "http://127.0.0.1:$port/health"
        if ($null -ne $health) { break }
        Start-Sleep -Milliseconds 500
    }
    $bootSeconds = [math]::Round($clock.Elapsed.TotalSeconds, 1)
    $exitCode = $null
    if ($proc.HasExited) {
        $exitCode = $proc.ExitCode
        $problems += "the server exited during boot (exit code $exitCode)"
    }
    else {
        if ($null -eq $health) { $problems += "/health did not answer within $($BootTimeout.TotalSeconds) s" }
        $h = Invoke-Native 'step8-ctrl-c.log' 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-SendCtrlC', "$($proc.Id)")
        if ($h.Code -ne 0) { $problems += "sending Ctrl+C failed (helper exit code $($h.Code))" }
        if ($proc.WaitForExit([int]$StopTimeout.TotalMilliseconds)) { $exitCode = $proc.ExitCode }
        else {
            $problems += "no clean stop within $($StopTimeout.TotalSeconds) s after Ctrl+C (killed)"
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        }
        if ($null -ne $exitCode -and $exitCode -ne 0) { $problems += "exit code $exitCode after Ctrl+C" }
    }
    # The server's JSON log (file layer): boot and shutdown messages, masked like every other output.
    $log = @()
    foreach ($f in Get-ChildItem $logDir -File -ErrorAction SilentlyContinue) { $log += @(Get-Content -Encoding UTF8 $f.FullName | ForEach-Object { Hide-Secret $_ }) }
    [System.IO.File]::WriteAllLines((Join-Path $OutDir 'step8-server.log'), [string[]]$log, $Utf8)
    $booted = @($log | Where-Object { $_ -match '"boot complete"' }).Count -gt 0
    $stopped = @($log | Where-Object { $_ -match '"shutdown complete"' }).Count -gt 0
    $notImported = @($log | Where-Object { $_ -match 'content not imported yet' }).Count -gt 0
    if ($null -ne $health -and ($health.Status -ne 200 -or $health.Body -notmatch '"status"\s*:\s*"ok"')) { $problems += "/health answered $($health.Status) $($health.Body)" }
    if (-not $booted) { $problems += 'no "boot complete" log line' }
    if (-not $stopped) { $problems += 'no "shutdown complete" log line' }
    # After step 3 the scratch database holds the imported content: the build check must have compared it.
    if ($notImported -and $Selected -contains 3) { $problems += 'the server found no imported content after step 3' }
    $bodyText = if ($null -ne $health) { "$($health.Status) ``$($health.Body)``" } else { 'no answer' }
    $content = if ($notImported) { 'content not imported (warning)' } else { "content build check passed (config, catalog and database $Build)" }
    $numbers = "development boot to /health $bootSeconds s; GET /health on 127.0.0.1: $bodyText; $content; Ctrl+C stop exit code $exitCode, ""shutdown complete"" logged: $stopped"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = @() }
}

# ---------------------------------------------------------------- main

$StepNames = @{
    1 = 'CI gate: `scripts/ci.ps1` (scope `all`)'
    2 = 'All tests including `#[ignore]` (full): `cargo nextest run --workspace --run-ignored all`'
    3 = "Import parity: ``ro-import import`` + ``report --build $Build`` (scratch DB), seeds ``level-spawner``, ``copy-drops``"
    4 = '`ro-codegen check`'
    5 = 'Coverage: records required for Phase 1 not verified (spec: 0)'
    6 = 'zlib oracle vectors (spec: >= 432, all byte-exact)'
    7 = 'NMT and TCP golden round trips'
    8 = '`ro-server` development boot + admin `/health`, Ctrl+C stop'
}
$Mark = @{ pass = [char]::ConvertFromUtf32(0x2705); fail = [char]::ConvertFromUtf32(0x274C) }

$savedEnv = @{}
foreach ($k in 'DATABASE_URL', 'SQLX_OFFLINE', 'RO_DB_URL') { $savedEnv[$k] = [Environment]::GetEnvironmentVariable($k) }
Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
$env:SQLX_OFFLINE = 'true' # checked sqlx macros compile from the committed .sqlx/ data (K81), as in ci.ps1
Initialize-Secrets

$commit = (& git rev-parse --short HEAD).Trim()
$branch = (& git rev-parse --abbrev-ref HEAD).Trim()
# Uncommitted changes besides the report itself and graphify's query stamp (rewritten by every graph query).
$dirty = @(& git status --porcelain -- . ':(exclude)docs/phase-0/acceptance-report.md' ':(exclude)graphify-out/cache').Count
$started = Get-Date
$results = New-Object System.Collections.ArrayList
$total = [System.Diagnostics.Stopwatch]::StartNew()
try {
    foreach ($n in $Selected) {
        Write-Host ''
        Write-Host "==> acceptance step $n`: $($StepNames[$n])"
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        # The step's result is its last output object (anything a helper let slip into the pipeline is ignored).
        try { $res = @(& "Invoke-Step$n")[-1] }
        catch { $res = @{ Status = 'fail'; Numbers = "error: $(Hide-Secret $_.Exception.Message)"; Details = @() } }
        $clock.Stop()
        $res.Seconds = [int]$clock.Elapsed.TotalSeconds
        $res.Number = $n
        [void]$results.Add($res)
        Write-Host "==> acceptance step $n`: $($res.Status) ($($res.Seconds) s): $($res.Numbers)"
    }
}
finally {
    $dropped = Remove-ScratchDb
    foreach ($k in $savedEnv.Keys) { [Environment]::SetEnvironmentVariable($k, $savedEnv[$k]) }
}
$total.Stop()
if (-not $dropped) { Write-Host "WARNING: the scratch database $($script:Db.Name) could not be dropped" }

# ---------------------------------------------------------------- report

function Format-Status($r) {
    switch ($r.Status) {
        'pass' { return "$($Mark.pass)" }
        'accepted' { return "accepted ($CoverageAcceptedBy)" }
        default { return "$($Mark.fail)" }
    }
}
$failed = @($results | Where-Object { $_.Status -eq 'fail' }).Count
$accepted = @($results | Where-Object { $_.Status -eq 'accepted' }).Count
$outcome = if ($failed -gt 0) { "$failed step(s) failed" } elseif ($accepted -gt 0) { "all steps passed; $accepted accepted by a recorded user decision" } else { 'all steps passed' }

$md = New-Object System.Collections.Generic.List[string]
$md.Add('<!-- Generated by scripts/phase0-acceptance.ps1; do not edit by hand except the "User acceptance" section. -->')
$md.Add('')
$md.Add('# Phase 0 acceptance report')
$md.Add('')
$md.Add("Generated $($started.ToString('yyyy-MM-dd HH:mm')) on commit ``$commit`` (branch ``$branch``$(if ($dirty) { ", $dirty uncommitted change(s)" } else { ', clean working tree' })), client build ``$Build``, total $([int]$total.Elapsed.TotalSeconds) s. Steps run: $($Selected -join ', ')$(if (-not $Complete) { ' (partial run)' }).")
$md.Add('')
$md.Add("**Result: $outcome.** Criteria: spec section 17 Phase 0 ([spec](../superpowers/specs/2026-12-06-rust-server-design.md)); the decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md). Logs of the run: ``tmp/acceptance/`` (git-ignored).")
$md.Add('')
$md.Add('| # | Step | Result | Time | Key numbers |')
$md.Add('|---|---|---|---:|---|')
foreach ($r in $results) {
    $n = $r.Number
    $md.Add("| $n | $($StepNames[$n]) | $(Format-Status $r) | $($r.Seconds) s | $($r.Numbers -replace '\|', '\|') |")
}
$md.Add('')
$md.Add('## Step details')
foreach ($r in $results) {
    $n = $r.Number
    if (-not $r.Details -or $r.Details.Count -eq 0) { continue }
    $md.Add('')
    $md.Add("### Step $n")
    $md.Add('')
    foreach ($l in $r.Details) { $md.Add($l) }
}
$md.Add('')
$md.Add('## User approval records')
$md.Add('')
$md.Add('Table design, one approval per domain group (spec section 17 "Table design"; the plan''s groups 14a-14i). Every decision named here was found in [the decision log](../brainstorm/2026-12-06-decision-log.md) unless marked MISSING.')
$md.Add('')
$md.Add('| Group | Decisions |')
$md.Add('|---|---|')
$missingDecisions = 0
function Format-Decisions([string[]]$Ids) {
    $parts = foreach ($id in $Ids) {
        $d = Get-Decision $id
        if ($d) { "$id ($($d.Title))" } else { $script:missingDecisions++; "$id **MISSING**" }
    }
    return ($parts -join '; ')
}
foreach ($g in $TableGroups) { $md.Add("| $($g.Group) | $(Format-Decisions $g.Decisions) |") }
$md.Add('')
$md.Add('| Approval | Decision | Record |')
$md.Add('|---|---|---|')
foreach ($o in $OtherApprovals) { $md.Add("| $($o.What) | $(Format-Decisions $o.Decisions) | $($o.Link) |") }
# The Phase 0 remainder of the gap list (section 3): the items still open at this acceptance.
$remainder = @()
$inRemainder = $false
foreach ($l in Get-Content -Encoding UTF8 $GapList) {
    if ($l -match '^## ') { $inRemainder = ($l -match '^## 3\. Phase 0 remainder'); continue }
    if ($inRemainder -and $l -match '^\|\s*(G-P0-\d+)\s*\|') { $remainder += $Matches[1] }
}
$md.Add('')
$md.Add("Phase 0 remainder still open in [the gap list](gap-list.md) section 3: $(if ($remainder.Count) { $remainder -join ', ' } else { 'none' }).")
$md.Add('')
$md.Add('## User acceptance')
$md.Add('')
$md.Add('Status: **pending user acceptance.** (After the acceptance: the date and the approval note go here, and the Phase 0 items of spec section 17 are marked completed.)')
New-Item -ItemType Directory -Force (Split-Path -Parent $ReportPath) | Out-Null
[System.IO.File]::WriteAllText($ReportPath, (($md.ToArray() -join "`n") + "`n"), $Utf8)

# R-SEC-1: no stored output may hold the database password or URL.
$leaks = @()
foreach ($f in @(Get-ChildItem $OutDir -File -Recurse) + @(Get-Item $ReportPath)) {
    $t = [System.IO.File]::ReadAllText($f.FullName)
    $hit = $false
    foreach ($s in $Secrets) { if ($s -and $t.Contains($s)) { $hit = $true } }
    if ($hit) {
        # Redact the file in place (the report too), say so, and fail the run below.
        $leaks += (Get-RelativePath $f.FullName)
        [System.IO.File]::WriteAllText($f.FullName, (Hide-Secret $t), $Utf8)
    }
}

Write-Host ''
Write-Host '==> Phase 0 acceptance summary'
foreach ($r in $results) { Write-Host ('    {0} {1,-8} {2,6} s  {3}' -f $r.Number, $r.Status, $r.Seconds, $r.Numbers) }
if ($missingDecisions -gt 0) { Write-Host "    approval records: $missingDecisions decision(s) MISSING in the decision log" }
if ($leaks.Count -gt 0) { Write-Host "    SECRET LEAK in: $(($leaks | Sort-Object -Unique) -join ', ') (these files were redacted in place; the run fails)" }
Write-Host "report: $(Get-RelativePath $ReportPath)"
$ok = ($failed -eq 0 -and $missingDecisions -eq 0 -and $leaks.Count -eq 0 -and $dropped)
Write-Host "PHASE 0 ACCEPTANCE $(if ($ok) { 'OK' } else { 'FAILED' }): $outcome"
if ($ok) { exit 0 } else { exit 1 }
