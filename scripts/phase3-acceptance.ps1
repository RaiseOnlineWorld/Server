# Phase 3 acceptance (plan Phase 3 Task 42, spec section 17 "Phase 3", decisions K112, K117, K134,
# K141, K171, K174).
# Windows PowerShell 5.1; scripts/phase3-acceptance.sh runs the same steps with the same report format.
#
# Runs the nine acceptance steps and writes docs/phase-3/acceptance-report.md (one line per step with
# result, duration and key numbers, then the details, the guessed-value register and the links to the
# end-to-end records and the user approvals):
#   1  scripts/ci.ps1 -Scope all, then the `full` tests (cargo nextest run --workspace --run-ignored only)
#   2  ro-codegen check; the K112 implementation matrix gate: Phase 3 closed in the phase table and
#      "phase 3: 0 open" (every Phase 3 row implemented and tested)
#   3  golden tests (nextest profile golden): Phase 3 records with captures — NPC wire and the
#      BP_NPC_Base_C opens, death, equipment, loot, progression, buffs, regeneration, the Phase 3 TCP
#      and UDP records; compared sample counts per area; an area without a golden test fails
#   4  parity (Task 34): the pre-registered tests (ro-game::parity, ro-game::parity_acceptance) and
#      their statistics against docs/phase-3/parity.md and observation-protocol.md section 8
#   5  anti-dupe suite (Task 33): ro-game::anti_dupe green
#   6  replay guard green (ro-server::replay_guard; its crates/*/src walk covers ro-social)
#   7  ro-server development boot against a scratch database with the imported content, on free
#      loopback ports: /health, the spawn tables scheduled (the admin /cmd/spawn command needs an
#      online character, so with no client online the boot log line `npc spawns scheduled ... points`
#      is checked instead), admin `shutdown`, persistence drained and shutdown complete
#   8  guessed-value register (R-PROTO-10): every row printed for approval; the counts that can be
#      computed from the catalog and the docs cross-checked, the DB-backed counts named for a query
#   9  links: e2e-a.md, e2e-b.md, e2e-c.md, observation-protocol.md, official-session-a.md,
#      official-session-b.md, drop-sample.md, parity.md, the approvals of Tasks 9, 35, 36, 37a, 37 and
#      the gap-list approval; a missing file fails the step
#
# It BUILDS and TESTS, so it runs only through the test queue (ruling P72), from a worktree:
#   tq-submit.ps1 -Worktree <wt> -Name <task> -Command "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/phase3-acceptance.ps1"
# Single steps while iterating: -Command "& '.\scripts\phase3-acceptance.ps1' -Steps 2,8" (with -File the
# list arrives as one string). A run of a subset writes
# tmp/acceptance/phase3-acceptance-report.partial.md instead of the committed report.
# -SelfTest checks the script's parsers on fixed text (no build, no database) and exits.
#
# Secrets (R-SEC-1): RO_TEST_DB_URL is read from the environment, this checkout's .env or the main
# checkout's .env; only its database name is replaced by the per-run scratch database
# `rizeonline_acceptance_p3_<pid>`. The URL reaches the tools only as RO_DB_URL / DATABASE_URL inside
# this process; it is never printed, every captured line is masked for the URLs and the password (as
# `:<password>@`), and at the end every stored file is checked for them. The scratch database is dropped
# at the end, also after a failure; scratch databases of runs whose process is gone are dropped first.
# The admin API stays on loopback (no token needed there, ro-admin guard rule 2).
#
# Exit code: 0 when every step passed (or the self-test passed), 1 otherwise, 2 on wrong arguments.
param(
    # The steps to run (1-9). A subset writes the partial report.
    [ValidateRange(1, 9)][int[]]$Steps = @(1, 2, 3, 4, 5, 6, 7, 8, 9),
    # The client build of the snapshot, the catalog and the configuration.
    [string]$Build = '2026-12-04',
    # The report file. Default: docs/phase-3/acceptance-report.md for all steps, else the partial file.
    [string]$ReportPath = '',
    # Checks the parsers on fixed text and exits (no build, no database).
    [switch]$SelfTest
)

$ErrorActionPreference = 'Continue' # native exit codes are checked explicitly

# ---------------------------------------------------------------- setup

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$Utf8 = New-Object System.Text.UTF8Encoding $false
$AllSteps = @(1, 2, 3, 4, 5, 6, 7, 8, 9)
$Selected = @($Steps | Sort-Object -Unique)
$Complete = ($Selected.Count -eq $AllSteps.Count)
$OutDir = Join-Path $Root 'tmp\acceptance'
New-Item -ItemType Directory -Force $OutDir | Out-Null
if (-not $ReportPath) {
    $ReportPath = if ($Complete) { Join-Path $Root 'docs\phase-3\acceptance-report.md' } else { Join-Path $OutDir 'phase3-acceptance-report.partial.md' }
}

# Documented criteria and inputs (not magic numbers):
# The full-data tests read the Node prototype checkout named by RO_LEGACY_ROOT (G-P8-04).
$LegacyRoot = if ($env:RO_LEGACY_ROOT) { $env:RO_LEGACY_ROOT } else { 'C:/riseonlinepoc' }
# Step 7: how long the boot may take until /health answers, and the clean stop after the shutdown
# command (persistence drain_deadline_s = 30 in config/development.toml, plus the admin API's 5 s).
$BootTimeout = [TimeSpan]::FromSeconds(180)
$StopTimeout = [TimeSpan]::FromSeconds(60)
$ScratchPrefix = 'rizeonline_acceptance_p3_'
# Step 7: the host name the client resolves for the login API (catalog/http, spec 7.2); the TLS check
# sends it as SNI and checks the served certificate against it.
$LoginHost = 'login.riseonlineworld.com'

$DecisionLog = 'docs/brainstorm/2026-12-06-decision-log.md'
# The gap list: the Phase 3 list (Task 41).
$GapList = 'docs/phase-3/gap-list.md'
$Register = 'docs/phase-3/guessed-values.md'
$Coverage = 'docs/protocol/coverage.md'
$MatrixDoc = 'docs/protocol/implementation-matrix.md'
$TcpFacts = 'catalog/tcp/facts.toml'

# Step 3: the Phase 3 golden test binaries (nextest profile golden). An area without a binary fails
# the step: no golden test covers it yet. Combat golden prints its own `compared N combat records`
# line (not `golden compared: ...`), so it is named as an area with a binary but checked through the
# generic golden-profile pass count; every area below prints the fixture compared count.
$GoldenAreas = [ordered]@{
    'NPC wire, monster entries and BP_NPC_Base_C opens' = @('ro-game::npc_wire_golden')
    'Death and respawn records'                         = @('ro-game::death_golden')
    'Equipment and damage'                              = @('ro-game::equipment_golden')
    'Loot answers'                                      = @('ro-game::loot_golden')
    'Progression records'                               = @('ro-game::progression_golden')
    'Buffs'                                             = @('ro-game::buffs_golden')
    'Regeneration'                                      = @('ro-game::regen_golden')
    'Phase 3 TCP records'                               = @('ro-protocol::tcp_phase3_golden')
    'Phase 3 UDP records and loot boxes'                = @('ro-protocol::udp_phase3_golden')
}
# Step 7: the Phase 3 channels, one zone endpoint each (K113 Q6: Dorion with two channels,
# Lunaskar, Protean, Death Valley).
$ZoneChannels = @(
    @{ Zone = 7000; Channel = 1; Name = 'Dorion 1' },
    @{ Zone = 7000; Channel = 2; Name = 'Dorion 2' },
    @{ Zone = 2000; Channel = 1; Name = 'Lunaskar 1' },
    @{ Zone = 1000; Channel = 1; Name = 'Protean 1' },
    @{ Zone = 6000; Channel = 1; Name = 'Death Valley 1' }
)

# Step 8: the approval decision the register will name once the user accepts it (Task 42).


# Step 9: the records the acceptance links (each decision is checked against the decision log). An
# entry with `Approval` (a regular expression, the same in phase3-acceptance.sh) is a user approval:
# its file must hold a line matching it, as recorded with that decision. A linked file that does not
# exist yet fails the step (never skipped).
$Links = @(
    @{ What = 'E2E-A: shop, inventory and equipment (Task 38)'; File = 'docs/phase-3/e2e-a.md'; Decisions = @('K120', 'K134') },
    @{ What = 'E2E-B: monsters, combat, skills, death, experience, regeneration (Task 39)'; File = 'docs/phase-3/e2e-b.md'; Decisions = @('K120', 'K131', 'K141') },
    @{ What = 'E2E-C: drop, loot, gold, two clients, thirty minutes (Task 40)'; File = 'docs/phase-3/e2e-c.md'; Decisions = @('K120', 'K134') },
    @{ What = 'Observation protocol (Phase 3 sessions; Task 34)'; File = 'docs/phase-3/observation-protocol.md'; Decisions = @('K134') },
    @{ What = 'Official session A (Task 12a)'; File = 'docs/phase-3/official-session-a.md'; Decisions = @('K134') },
    @{ What = 'Official session B (Task 12b)'; File = 'docs/phase-3/official-session-b.md'; Decisions = @('K134') },
    @{ What = 'Drop sample (Task 12a/12b)'; File = 'docs/phase-3/drop-sample.md'; Decisions = @('K134', 'K167') },
    @{ What = 'Parity results against the pre-registration (Task 34)'; File = 'docs/phase-3/parity.md'; Decisions = @('K134', 'K141', 'K167') },
    @{ What = 'Task 9 Phase 3 tables approved (K133)'; File = 'docs/data/tables/_approvals.md'; Decisions = @('K133')
        Approval = '^## Phase 3 \(Task 9\)'; Short = 'Task 9 tables (K133)' },
    @{ What = 'Task 35 npc_stat rows approved (K161)'; File = 'docs/data/tables/_approvals.md'; Decisions = @('K161')
        Approval = '^## Phase 3 \(Task 35, K161\)'; Short = 'Task 35 npc_stat (K161)' },
    @{ What = 'Task 36 drop chances approved'; File = 'docs/data/tables/_approvals.md'; Decisions = @('K167', 'K169')
        Approval = 'Task 36'; Short = 'Task 36 drop chances' },
    @{ What = 'Task 37a mechanic key seeds approved (K146)'; File = 'docs/data/tables/_approvals.md'; Decisions = @('K146')
        Approval = 'Task 37a'; Short = 'Task 37a keys (K146)' },
    @{ What = 'Task 37 mechanic key final values approved'; File = 'docs/data/tables/_approvals.md'; Decisions = @('K146', 'K151')
        Approval = '^## Phase 3 \(Task 37 \('; Short = 'Task 37 values' },
    @{ What = 'Gap list with its Phase 3 approval (Task 41)'; File = 'docs/phase-3/gap-list.md'; Decisions = @('K134', 'K171')
        Approval = '^Approved by the user on [0-9]{4}-[0-9]{2}-[0-9]{2} \(decision K'; Short = 'gap list Phase 3' },
    @{ What = 'Guessed-value register presented for approval (R-PROTO-10; step 8)'; File = $Register; Decisions = @('K134') },
    @{ What = 'Implementation matrix: every record tracked to full implementation, Phase 3 closed'; File = $MatrixDoc; Decisions = @('K112') }
)
# ---------------------------------------------------------------- secrets

$Secrets = New-Object System.Collections.Generic.List[string]
function Hide-Secret([string]$Line) {
    foreach ($s in $Secrets) { if ($s) { $Line = $Line.Replace($s, '***') } }
    return $Line
}

# The main checkout (the worktrees share its git directory): .env and certs/ live there.
function Get-MainCheckout {
    $common = & git -C $Root rev-parse --path-format=absolute --git-common-dir
    if ($LASTEXITCODE -eq 0 -and $common) { return (Split-Path -Parent $common.Trim()) }
    return $Root
}

# RO_TEST_DB_URL: the environment, this checkout's .env, else the main checkout's.
function Get-TestDbUrl {
    if ($env:RO_TEST_DB_URL -and $env:RO_TEST_DB_URL.Trim()) { return $env:RO_TEST_DB_URL.Trim() }
    $file = Join-Path $Root '.env'
    if (-not (Test-Path $file)) { $file = Join-Path (Get-MainCheckout) '.env' }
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

# A test either passed (listed) or did not; the names come from the brief and the gate tests.
function Test-Passed($Passed, [string]$Binary, [string]$Test) { return $Passed.ContainsKey("$Binary $Test") }

# Markdown code span text without escapes (`\_` -> `_`).
function ConvertFrom-MdEscapes([string]$Text) { return ($Text -replace '\\([\\`*_{}\[\]()#+\-.!|])', '$1') }

# ---------------------------------------------------------------- scratch database (step 7)

$script:TestDb = $null
$script:TestDbProblem = 'RO_TEST_DB_URL is not set (environment, this checkout''s .env or the main checkout''s .env); the scratch database needs it (R-TEST-2: no skip)'
function Initialize-Secrets {
    $base = Get-TestDbUrl
    if (-not $base) { return }
    $Secrets.Add($base)
    $pattern = '^(?<scheme>[A-Za-z][A-Za-z0-9+.-]*://)(?:(?<user>[^:@/]*)(?::(?<password>[^@/]*))?@)?' +
        '(?<host>[^:/?#]+)(?::(?<port>\d+))?(?:/[^?#]*)?(?<query>\?[^#]*)?$'
    if ($base -notmatch $pattern) { $script:TestDbProblem = 'RO_TEST_DB_URL is not a postgres URL of the form scheme://user@host/database'; return }
    $parts = @{}
    foreach ($k in 'scheme', 'user', 'password', 'host', 'port', 'query') { $parts[$k] = $Matches[$k] }
    $authority = $base.Substring($parts.scheme.Length).Split('/?#')[0]
    $name = $ScratchPrefix + $PID
    $script:TestDb = @{ Parts = $parts; Authority = $authority; Name = $name; Url = ($parts.scheme + $authority + '/' + $name + $parts.query) }
    $Secrets.Add($script:TestDb.Url)
    if ($parts.password) { $Secrets.Add(':' + $parts.password + '@') }
}

$script:Db = $null
function Initialize-ScratchDb {
    if ($null -ne $script:Db) { return }
    if ($null -eq $script:TestDb) { throw $script:TestDbProblem }
    $script:Db = $script:TestDb.Clone()
    Remove-StaleScratchDb
    $env:DATABASE_URL = $script:Db.Url
    $r = Invoke-Native 'p3-scratch-db-create.log' 'cargo' @('sqlx', 'database', 'create', '--no-dotenv')
    Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
    if ($r.Code -ne 0) { $script:Db.Created = $false; throw "creating the scratch database $($script:Db.Name) failed (exit code $($r.Code)); needs sqlx-cli 0.9.1" }
    $script:Db.Created = $true
    $env:RO_DB_URL = $script:Db.Url
}

function Get-DbUrl([string]$Name) { return $script:Db.Parts.scheme + $script:Db.Authority + '/' + $Name + $script:Db.Parts.query }

# Scratch databases of Phase 3 acceptance runs whose process is gone. psql gets the connection only
# through PG* variables; without psql they are left (warning).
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
        $names = & $psql -X -A -t -c "SELECT datname FROM pg_database WHERE datname LIKE 'rizeonline\_acceptance\_p3\_%'"
        if ($LASTEXITCODE -ne 0) { Write-Host "WARNING: listing scratch databases failed (exit code $LASTEXITCODE), not swept"; return }
    }
    finally {
        foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    }
    foreach ($n in @($names | ForEach-Object { "$_".Trim() } | Where-Object { $_ })) {
        if ($n -notmatch ('^' + $ScratchPrefix + '(\d+)$')) { continue }
        if (Get-Process -Id ([int]$Matches[1]) -ErrorAction SilentlyContinue) { continue } # still running
        $env:DATABASE_URL = Get-DbUrl $n
        $r = Invoke-Native 'p3-scratch-db-drop-stale.log' 'cargo' @('sqlx', 'database', 'drop', '-y', '--force', '--no-dotenv')
        Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
        if ($r.Code -ne 0) { Write-Host "WARNING: could not drop the stale scratch database $n" }
    }
}

function Remove-ScratchDb {
    if ($null -eq $script:Db -or -not $script:Db.Created) { return $true }
    $env:DATABASE_URL = $script:Db.Url
    $r = Invoke-Native 'p3-scratch-db-drop.log' 'cargo' @('sqlx', 'database', 'drop', '-y', '--force', '--no-dotenv')
    Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
    $script:Db.Created = ($r.Code -ne 0)
    return ($r.Code -eq 0)
}

# ---------------------------------------------------------------- step 1: CI all and full

function Invoke-Step1 {
    $ci = Invoke-Native 'p3-step1-ci.log' 'powershell.exe' @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Root 'scripts\ci.ps1'), '-Scope', 'all')
    $summary = $ci.Lines | Where-Object { $_ -match '^CI (OK|FAILED):' } | Select-Object -Last 1
    $ciSteps = @($ci.Lines | Where-Object { $_ -match '^\s{4}\S.*\s(ok|FAILED|none)\s+[\d.,]+s' } | ForEach-Object { $_.Trim() })
    $problems = @()
    if (-not ($ci.Code -eq 0 -and $summary -match '^CI OK:')) { $problems += "ci all failed (exit code $($ci.Code))" }
    $ciText = if ($summary) { ($summary -replace '^CI (OK|FAILED):\s*', '') } else { "no CI summary line, exit code $($ci.Code)" }

    # full: every #[ignore] test, none skipped (R-TEST-2).
    $fullText = ''
    $ignored = @(); $passed = @{}; $s = $null
    if (-not (Test-Path $LegacyRoot -PathType Container)) {
        $problems += "$LegacyRoot (RO_LEGACY_ROOT, the Node prototype) is missing; the full tests never skip (R-TEST-2)"
        $fullText = 'not run'
    }
    else {
        $env:RO_LEGACY_ROOT = $LegacyRoot
        $list = Invoke-Native 'p3-step1-full-list.log' 'cargo' @('nextest', 'list', '--workspace', '--run-ignored', 'only', '-T', 'oneline')
        if ($list.Code -ne 0) { $problems += "cargo nextest list failed (exit code $($list.Code))" }
        $ignored = @($list.Lines | Where-Object { $_ -cmatch '^[a-z0-9_-]+(::[A-Za-z0-9_/.-]+)? [A-Za-z0-9_:]+$' })
        $r = Invoke-Native 'p3-step1-full.log' 'cargo' @('nextest', 'run', '--workspace', '--run-ignored', 'only', '--no-fail-fast')
        $s = Get-NextestSummary $r.Lines
        $passed = Get-PassedTests $r.Lines
        $missing = @($ignored | Where-Object { -not $passed.ContainsKey($_) })
        if ($r.Code -ne 0) { $problems += "full: exit code $($r.Code)" }
        if ($ignored.Count -eq 0 -or $s.Run -eq 0) { $problems += 'full: no ignored test listed or run (vacuum guard, R-TEST-3)' }
        # `--run-ignored only` counts the non-ignored tests (they ran in ci all) as skipped; every
        # ignored test must run and pass (R-TEST-2).
        if ($s.Failed -gt 0 -or $s.Passed -ne $s.Run -or $s.Run -ne $ignored.Count) { $problems += "full: $($s.Run) of $($ignored.Count) ignored tests run, $($s.Failed) failed" }
        if ($missing.Count -gt 0) { $problems += "full: $($missing.Count) ignored test(s) without a PASS line" }
        $fullText = "$($s.Passed) of $($ignored.Count) ``#[ignore]`` (full) tests passed, $($s.Failed) failed (RO_LEGACY_ROOT ``$LegacyRoot``; the $($s.Skipped) other tests ran in ci all)"
    }
    $numbers = "ci all: $ciText; full: $fullText"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    $details = @('Steps of `scripts/ci.ps1 -Scope all`:', '', '```text') + $ciSteps + @('```', '', 'The `#[ignore]` (full) tests:', '')
    $details += @($ignored | ForEach-Object { "- ``$_``: $(if ($passed.ContainsKey($_)) { 'PASS' } else { 'NOT PASSED' })" })
    if ($s -and $s.Line) { $details += @('', "nextest: ``$($s.Line)``") }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

# ---------------------------------------------------------------- step 2: codegen check, gates

# The totals row of phase $Phase in the matrix document's phase table (`| 2 (closed) | rows | none |
# stub | implemented | tested | implemented and tested |`), or $null.
function Get-PhaseRow([string[]]$MatrixLines, [int]$Phase) {
    foreach ($l in $MatrixLines) {
        if ($l -match ('^\| ' + $Phase + '( \(closed\))? \| (\d+) \| (\d+) \| (\d+) \| (\d+) \| (\d+) \| (\d+) \|')) {
            return @{ Closed = [bool]$Matches[1]; Rows = [int]$Matches[2]; None = [int]$Matches[3]; Stub = [int]$Matches[4]; Impl = [int]$Matches[5]; Tested = [int]$Matches[6]; Both = [int]$Matches[7]; Line = $l }
        }
    }
    return $null
}

# The highest closed phase named by the matrix document's `Closed phases:` line, which ro-codegen
# writes as `none.`, `1.` or `1 to <n>.` (`closed_text` in tools/ro-codegen/src/matrix.rs); -1 when the
# line is missing or of another form.
function Get-ClosedPhase([string]$Line) {
    if ($Line -match '^Closed phases: none\.$') { return 0 }
    if ($Line -match '^Closed phases: 1\.$') { return 1 }
    if ($Line -match '^Closed phases: 1 to (\d+)\.$') { return [int]$Matches[1] }
    return -1
}

# The record rows of phase $Phase in the matrix document that are not implemented and tested (what the
# gate test `closed_phase_records_are_implemented_and_tested` lists once the phase is closed):
# `<id> (impl <impl>, tested <tested>)`.
function Get-OpenRows([string[]]$MatrixLines, [int]$Phase) {
    $out = @()
    foreach ($l in $MatrixLines) {
        if ($l -match ('^\| `([^`]+)` \| [^|]+ \| ' + $Phase + ' \| ([^|]+?) \| [^|]+ \| ([^|]+?) \|\s*$')) {
            if ($Matches[2] -ne 'implemented' -or $Matches[3] -eq 'no') { $out += "$($Matches[1]) (impl $($Matches[2]), tested $($Matches[3]))" }
        }
    }
    return $out
}

function Invoke-Step2 {
    $problems = @()
    $check = Invoke-Native 'p3-step3-codegen-check.log' 'cargo' @('run', '-q', '-p', 'ro-codegen', '--', 'check', '--catalog', 'catalog', '--build', $Build)
    $line = $check.Lines | Where-Object { $_ -match '^generated files are (current|not current)' } | Select-Object -Last 1
    if (-not ($check.Code -eq 0 -and $line -match '^generated files are current')) { $problems += "ro-codegen check: $(if ($line) { $line } else { 'no result line' }), exit code $($check.Code)" }

    # K112 implementation matrix (generated, current after the check above): phase 3 closed, 0 open.
    $matrix = @(Get-Content -Encoding UTF8 $MatrixDoc)
    $closed = $matrix | Where-Object { $_ -match '^Closed phases: ' } | Select-Object -First 1
    $all = $matrix | Where-Object { $_ -match '^\| all \|' } | Select-Object -First 1
    $m = Get-PhaseRow $matrix 3
    $open = $null
    if ($null -eq $m) { $problems += "no phase 3 row in $MatrixDoc" }
    else {
        $open = $m.Rows - $m.Both
        if ($m.Rows -eq 0) { $problems += 'matrix: phase 3 owns no row (vacuum guard)' }
        if (-not $m.Closed) { $problems += 'matrix: phase 3 is not closed in the phase table (plan Task 34 Step 2)' }
        if ($m.None -ne 0 -or $m.Stub -ne 0 -or $open -ne 0) { $problems += "matrix: phase 3 rows $($m.Rows), implemented and tested $($m.Both), $open open" }
    }
    $closedN = ($closed -replace '^Closed phases: ', '') -replace '\.$', ''
    if ((Get-ClosedPhase $closed) -lt 3) { $problems += "matrix: $closed (phase 3 not among the closed phases)" }
    $records = if ($all -match '^\| all \| (\d+) \|') { [int]$Matches[1] } else { 0 }

    # The gate tests: every record has a phase; the closed phases' rows are implemented and tested,
    # with no unknown, misplaced or duplicate coverage marker.
    $gateTests = @(
        @('ro-codegen::implementation_matrix', 'every_record_has_a_phase'),
        @('ro-codegen::implementation_matrix', 'closed_phase_records_are_implemented_and_tested')
    )
    $t = Invoke-Native 'p3-step3-gate-tests.log' 'cargo' @('nextest', 'run', '-p', 'ro-codegen', '--test', 'implementation_matrix', '--no-fail-fast')
    $passed = Get-PassedTests $t.Lines
    if ($t.Code -ne 0) { $problems += "gate tests: exit code $($t.Code)" }
    $notPassed = @($gateTests | Where-Object { -not (Test-Passed $passed $_[0] $_[1]) } | ForEach-Object { "$($_[0]) $($_[1])" })
    if ($notPassed.Count) { $problems += "not passed: $($notPassed -join ', ')" }

    $numbers = "``$line``; K112 matrix: $records records, closed phases $closedN, phase 3 rows $($m.Rows), implemented $($m.Impl), tested $($m.Tested), implemented and tested $($m.Both), **phase 3: $open open**; gate tests $($gateTests.Count - $notPassed.Count)/$($gateTests.Count) passed"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    $details = @('Gate tests (`cargo nextest run -p ro-codegen --test implementation_matrix`):', '')
    $details += @($gateTests | ForEach-Object { "- ``$($_[0]) $($_[1])``: $(if (Test-Passed $passed $_[0] $_[1]) { 'PASS' } else { 'NOT PASSED' })" })
    $details += @('', "Matrix phase 3 row: ``$(if ($m) { $m.Line } else { 'none' })``")
    $openRows = @(Get-OpenRows $matrix 3)
    if ($openRows.Count) {
        $details += @('', "Phase 3 rows not implemented and tested ($($openRows.Count); a fix round or a user decision, never a reassignment without one):", '')
        $details += @($openRows | ForEach-Object { "- ``$_``" })
    }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}


# ---------------------------------------------------------------- step 3: golden

function Invoke-Step3 {
    $r = Invoke-Native 'p3-step3-golden.log' 'cargo' @('nextest', 'run', '--workspace', '--profile', 'golden', '--success-output', 'immediate', '--test-threads', '1', '--no-fail-fast')
    $s = Get-NextestSummary $r.Lines
    # Every `golden compared: <n> samples, lower bound <m>` line (ro_pcap::assert_non_vacuous) belongs
    # to the test whose status line precedes it (one test at a time, output right after its line).
    $byBinary = @{}
    $tests = @{}
    $current = $null
    foreach ($l in $r.Lines) {
        if ($l -match '^\s*(PASS|FAIL|SIGSEGV|SIGABRT|TIMEOUT|LEAK)\s+\[[^\]]*\]\s+(?:\(\s*\d+/\d+\)\s+)?(\S+)\s+(.+?)\s*$') {
            $current = $Matches[2]
            if (-not $tests.ContainsKey($current)) { $tests[$current] = @{ Pass = 0; Fail = 0 } }
            if ($Matches[1] -eq 'PASS') { $tests[$current].Pass++ } else { $tests[$current].Fail++ }
            continue
        }
        if ($null -ne $current -and $l -match 'golden compared: (\d+) samples, lower bound (\d+)') {
            if (-not $byBinary.ContainsKey($current)) { $byBinary[$current] = New-Object System.Collections.ArrayList }
            [void]$byBinary[$current].Add(@{ Compared = [int]$Matches[1]; Bound = [int]$Matches[2] })
        }
    }
    $problems = @()
    if ($r.Code -ne 0) { $problems += "exit code $($r.Code)" }
    if ($s.Run -eq 0 -or $s.Failed -gt 0 -or $s.Passed -ne $s.Run) { $problems += "$($s.Failed) of $($s.Run) tests failed" }
    $areaText = @()
    $details = @('| Area | Test binary | Tests passed | Compared samples (lower bound) |', '|---|---|---:|---|')
    foreach ($area in $GoldenAreas.Keys) {
        $areaCompared = 0
        $areaChecks = 0
        if (@($GoldenAreas[$area]).Count -eq 0) {
            $problems += "$area`: no golden test yet"
            $details += "| $area | none yet | 0 | none |"
        }
        foreach ($bin in $GoldenAreas[$area]) {
            $t = $tests[$bin]
            $c = $byBinary[$bin]
            $pass = if ($t) { $t.Pass } else { 0 }
            if (-not $t -or $t.Pass -eq 0 -or $t.Fail -gt 0) { $problems += "$area`: $bin has no passing test" }
            if (-not $c -or $c.Count -eq 0) { $problems += "$area`: $bin printed no compared count" }
            $cells = if ($c) { (@($c | ForEach-Object { "$($_.Compared) (>= $($_.Bound))" }) -join ', ') } else { 'none' }
            if ($c) { foreach ($x in $c) { $areaCompared += $x.Compared; $areaChecks++; if ($x.Compared -lt $x.Bound) { $problems += "$bin compared $($x.Compared) < $($x.Bound)" } } }
            $details += "| $area | ``$bin`` | $pass | $cells |"
        }
        $areaText += "$area $areaCompared in $areaChecks comparison(s)"
    }
    $others = @($tests.Keys | Where-Object { $b = $_; -not ($GoldenAreas.Values | ForEach-Object { $_ } | Where-Object { $_ -eq $b }) } | Sort-Object)
    foreach ($bin in $others) {
        $c = $byBinary[$bin]
        $cells = if ($c) { (@($c | ForEach-Object { "$($_.Compared) (>= $($_.Bound))" }) -join ', ') } else { 'no fixture count' }
        $details += "| other golden | ``$bin`` | $($tests[$bin].Pass) | $cells |"
    }
    $numbers = "samples compared per area, summed over its comparisons (a fixture compared by several tests counts once per test; per-test counts and lower bounds in the details): $($areaText -join '; '); golden profile $($s.Passed)/$($s.Run) tests passed"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

# ---------------------------------------------------------------- step 4: parity (Task 34)

function Invoke-Step4 {
    $problems = @()
    # The pre-registered parity tests on today's recordings: the db category binary `parity` (P-LB,
    # P-EXP death check) and, when it exists, the acceptance binary `parity_acceptance` (the tests that
    # wait for a registered sample; they fail at their vacuum guard until the sample is recorded).
    $runs = @(
        @{ Binary = 'ro-game::parity'; Args = @('nextest', 'run', '-p', 'ro-game', '--test', 'parity', '--no-fail-fast'); Log = 'p3-step4-parity.log' }
    )
    if (Test-Path (Join-Path $Root 'crates\ro-game\tests\parity_acceptance.rs')) {
        # The parity category runs only under its own profile (docs/tools/ci.md; `ci.ps1 -Scope parity`).
        $runs += @{ Binary = 'ro-game::parity_acceptance'; Args = @('nextest', 'run', '--profile', 'parity', '-p', 'ro-game', '--test', 'parity_acceptance', '--no-fail-fast'); Log = 'p3-step4-parity-acceptance.log' }
    }
    else { $problems += 'parity_acceptance binary not found in crates/ro-game/tests' }
    $details = @('Parity results: `docs/phase-3/parity.md`; pre-registration: `docs/phase-3/observation-protocol.md` section 8.', '')
    $texts = @()
    foreach ($run in $runs) {
        $r = Invoke-Native $run.Log 'cargo' $run.Args
        $s = Get-NextestSummary $r.Lines
        if ($r.Code -ne 0 -or $s.Run -eq 0 -or $s.Failed -gt 0) { $problems += "$($run.Binary): exit code $($r.Code), $($s.Failed) of $($s.Run) failed" }
        $texts += "$($run.Binary) $($s.Passed)/$($s.Run) passed, $($s.Failed) failed, $($s.Skipped) skipped"
        $details += @("### $($run.Binary)", '', '```text')
        $details += @($r.Lines | Where-Object { $_ -match '^\s*(PASS|FAIL|SIGSEGV|SIGABRT|TIMEOUT|LEAK)\s+\[' -or $_ -match '^\s*Summary \[' -or $_ -match 'vacuum|threshold|pre-registered|waits for' } | Select-Object -First 80)
        $details += @('```', '')
    }
    $reportPath = Join-Path $Root 'docs\phase-3\parity.md'
    if (-not (Test-Path $reportPath)) { $problems += 'docs/phase-3/parity.md is missing' }
    else {
        $parityLines = @(Get-Content -Encoding UTF8 $reportPath)
        $details += @('Parity results document (`docs/phase-3/parity.md`) rows:', '')
        $details += @($parityLines | Where-Object { $_ -match '^\| P-' } | Select-Object -First 20)
    }
    $numbers = "parity (pre-registered tests; results `docs/phase-3/parity.md`): $($texts -join '; ')"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

# ---------------------------------------------------------------- step 5: anti-dupe suite (Task 33)

function Invoke-Step5 {
    $problems = @()
    $r = Invoke-Native 'p3-step5-anti-dupe.log' 'cargo' @('nextest', 'run', '-p', 'ro-game', '--test', 'anti_dupe', '--no-fail-fast')
    $s = Get-NextestSummary $r.Lines
    if ($r.Code -ne 0) { $problems += "anti_dupe: exit code $($r.Code)" }
    if ($s.Run -eq 0 -or $s.Failed -gt 0 -or $s.Passed -ne $s.Run) { $problems += "anti_dupe: $($s.Failed) of $($s.Run) failed (vacuum guard)" }
    $details = @('Anti-dupe suite (`crates/ro-game/tests/anti_dupe.rs`, Task 33):', '', '```text')
    $details += @($r.Lines | Where-Object { $_ -match '^\s*(PASS|FAIL)\s+\[' -or $_ -match '^\s*Summary \[' })
    $details += @('```')
    $numbers = "anti-dupe suite $($s.Passed)/$($s.Run) tests passed, $($s.Failed) failed (Task 33; `ro-game::anti_dupe`)"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}
# ---------------------------------------------------------------- step 6: replay guard

# The `[[constant]]` records of one catalog file: @{ Name; Source } (source '' when missing).
function Get-ConstantRecords([string]$Path) {
    $out = @()
    $cur = $null
    foreach ($l in Get-Content -Encoding UTF8 $Path) {
        if ($l -match '^\s*\[\[') {
            if ($null -ne $cur) { $out += $cur }
            $cur = if ($l -match '^\s*\[\[constant\]\]\s*$') { [pscustomobject]@{ Name = ''; Source = '' } } else { $null }
            continue
        }
        if ($null -eq $cur) { continue }
        if ($l -match '^name\s*=\s*"([^"]*)"') { $cur.Name = $Matches[1] }
        elseif ($l -match '^source\s*=\s*"(.*)"\s*$') { $cur.Source = $Matches[1] }
    }
    if ($null -ne $cur) { $out += $cur }
    return $out
}

function Invoke-Step6 {
    $problems = @()
    $r = Invoke-Native 'p3-step6-replay-guard.log' 'cargo' @('nextest', 'run', '-p', 'ro-server', '--test', 'replay_guard', '--no-fail-fast')
    $s = Get-NextestSummary $r.Lines
    $passed = Get-PassedTests $r.Lines
    if ($r.Code -ne 0 -or $s.Run -eq 0 -or $s.Failed -gt 0) { $problems += "replay guard: exit code $($r.Code), $($s.Failed) of $($s.Run) failed" }
    if (-not (Test-Passed $passed 'ro-server::replay_guard' 'production_code_holds_no_capture_copy')) { $problems += 'production_code_holds_no_capture_copy did not pass' }
    # The guard walks every crates/*/src; the Phase 3 crate ro-social must be one of them.
    $social = @(Get-ChildItem -Recurse -File -Filter '*.rs' (Join-Path $Root 'crates\ro-social\src') -ErrorAction SilentlyContinue)
    if ($social.Count -eq 0) { $problems += 'crates/ro-social/src holds no Rust source for the guard to scan (vacuum guard)' }
    $files = @(Get-ChildItem -Recurse -File -Filter '*.toml' (Join-Path $Root 'catalog') | Sort-Object FullName)
    $constants = @()
    foreach ($f in $files) { foreach ($c in (Get-ConstantRecords $f.FullName)) { $constants += [pscustomobject]@{ File = (Get-RelativePath $f.FullName); Name = $c.Name; Source = $c.Source } } }
    $inConstantsToml = @($constants | Where-Object { $_.File -eq 'catalog/udp/constants.toml' })
    $noSource = @($constants | Where-Object { -not $_.Source.Trim() })
    if ($constants.Count -eq 0) { $problems += 'no [[constant]] record found in catalog/ (vacuum guard)' }
    if ($noSource.Count) { $problems += "$($noSource.Count) constant(s) without source: $(@($noSource | ForEach-Object { "$($_.File) $($_.Name)" }) -join ', ')" }
    $perFile = ($constants | Group-Object File | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ', '
    $numbers = "replay guard $($s.Passed)/$($s.Run) tests passed (no literal over 16 bytes and no fixture path in ``crates/*/src`` outside the allow-list; $($social.Count) files of ``crates/ro-social/src`` among them); ``catalog/udp/constants.toml``: $($inConstantsToml.Count) records; every one of the $($constants.Count) ``[[constant]]`` records of ``catalog/`` has a source ($($constants.Count - $noSource.Count)/$($constants.Count): $perFile)"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    $details = @('The replay guard''s allow-list (`crates/ro-server/tests/replay_guard.rs` `ALLOWED`) names each accepted literal with its reason; `catalog/udp/constants.toml` holds no record because the constants importer finds no build-independent constant in `static-actor-classes.json` (build values live in the build layer, R-PROTO-11); the hand-written constants of the packet layer and the TCP frame kinds carry their provenance.')
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

# ---------------------------------------------------------------- step 7: boot, /check, /health, stop

# Loopback HTTP without any proxy. Returns @{ Status; Body } or $null when nothing answers.
# A [string] parameter turns `$null into '', so the body is sent only when it is non-empty (never on GET).
function Invoke-LoopbackHttp([string]$Method, [string]$Url, [string]$Body = '') {
    try {
        $req = [System.Net.HttpWebRequest]::Create($Url)
        $req.Proxy = $null
        $req.Timeout = 5000
        $req.Method = $Method
        if ($Body) {
            $req.ContentType = 'application/json'
            $bytes = [System.Text.Encoding]::UTF8.GetBytes($Body)
            $req.ContentLength = $bytes.Length
            $stream = $req.GetRequestStream(); $stream.Write($bytes, 0, $bytes.Length); $stream.Close()
        }
        $resp = $req.GetResponse()
        try {
            $reader = New-Object System.IO.StreamReader($resp.GetResponseStream())
            return @{ Status = [int]$resp.StatusCode; Body = $reader.ReadToEnd() }
        }
        finally { $resp.Close() }
    }
    catch {
        $ex = $_.Exception
        while ($null -ne $ex -and -not ($ex -is [System.Net.WebException])) { $ex = $ex.InnerException }
        if ($null -ne $ex -and $null -ne $ex.Response) { return @{ Status = [int]$ex.Response.StatusCode; Body = '' } }
        return $null
    }
}

# GET <path> over TLS 1.2 to 127.0.0.1:<port> with SNI <host>; the served certificate must name the
# host and chain to the CA file (the development CA of certs/). Returns @{ Status; Body; Problem }.
function Invoke-TlsGet([int]$Port, [string]$HostName, [string]$Path, [string]$CaFile) {
    $ca = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 -ArgumentList $CaFile
    $script:TlsVerdict = 'not checked'
    $callback = [System.Net.Security.RemoteCertificateValidationCallback] {
        param($sender, $certificate, $chain, $errors)
        $nameOrMissing = [System.Net.Security.SslPolicyErrors]::RemoteCertificateNameMismatch -bor [System.Net.Security.SslPolicyErrors]::RemoteCertificateNotAvailable
        if (($errors -band $nameOrMissing) -ne 0) { $script:TlsVerdict = "certificate refused: $errors"; return $false }
        $own = New-Object System.Security.Cryptography.X509Certificates.X509Chain
        $own.ChainPolicy.RevocationMode = [System.Security.Cryptography.X509Certificates.X509RevocationMode]::NoCheck
        $own.ChainPolicy.VerificationFlags = [System.Security.Cryptography.X509Certificates.X509VerificationFlags]::AllowUnknownCertificateAuthority
        [void]$own.ChainPolicy.ExtraStore.Add($ca)
        $leaf = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 -ArgumentList $certificate
        $built = $own.Build($leaf)
        $root = $own.ChainElements[$own.ChainElements.Count - 1].Certificate
        if ($built -and $root.Thumbprint -eq $ca.Thumbprint) { $script:TlsVerdict = 'certificate names the host and chains to the development CA'; return $true }
        $script:TlsVerdict = 'certificate does not chain to the development CA'
        return $false
    }
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $client.Connect([System.Net.IPAddress]::Loopback, $Port)
        $client.ReceiveTimeout = 5000; $client.SendTimeout = 5000
        $ssl = New-Object System.Net.Security.SslStream($client.GetStream(), $false, $callback)
        $ssl.AuthenticateAsClient($HostName, $null, [System.Security.Authentication.SslProtocols]::Tls12, $false)
        $request = "GET $Path HTTP/1.1`r`nHost: $HostName`r`nConnection: close`r`n`r`n"
        $bytes = [System.Text.Encoding]::ASCII.GetBytes($request)
        $ssl.Write($bytes, 0, $bytes.Length)
        $ssl.Flush()
        $buffer = New-Object byte[] 8192
        $ms = New-Object System.IO.MemoryStream
        while (($n = $ssl.Read($buffer, 0, $buffer.Length)) -gt 0) { $ms.Write($buffer, 0, $n) }
        $text = [System.Text.Encoding]::UTF8.GetString($ms.ToArray())
        $status = if ($text -match '^HTTP/1\.[01] (\d{3})') { [int]$Matches[1] } else { 0 }
        $split = $text.IndexOf("`r`n`r`n")
        $body = if ($split -ge 0) { $text.Substring($split + 4) } else { '' }
        return @{ Status = $status; Body = $body; Protocol = "$($ssl.SslProtocol)"; Problem = $null }
    }
    catch { return @{ Status = 0; Body = ''; Protocol = ''; Problem = "$($_.Exception.Message) ($script:TlsVerdict)" } }
    finally { $client.Close() }
}

# Free loopback TCP ports, all distinct: opened together, then released.
function Get-FreeTcpPorts([int]$Count) {
    $listeners = @()
    try {
        for ($i = 0; $i -lt $Count; $i++) {
            $l = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback, 0)
            $l.Start(); $listeners += $l
        }
        return @($listeners | ForEach-Object { $_.LocalEndpoint.Port })
    }
    finally { foreach ($l in $listeners) { $l.Stop() } }
}

function Test-PortFree([int]$Port, [switch]$Udp) {
    try {
        if ($Udp) { $u = New-Object System.Net.Sockets.UdpClient ([System.Net.IPEndPoint]::new([System.Net.IPAddress]::Loopback, $Port)); $u.Close() }
        else { $l = New-Object System.Net.Sockets.TcpListener ([System.Net.IPAddress]::Loopback, $Port); $l.Start(); $l.Stop() }
        return $true
    }
    catch { return $false }
}

# The zone port pair: UDP P and TCP P + tcp.port_offset (catalog fact), both free, not in $Taken.
function Get-FreeZonePort([int[]]$Taken) {
    $offset = $null
    $inFact = $false
    foreach ($l in Get-Content $TcpFacts) {
        if ($l -match '^key\s*=\s*"tcp\.port_offset"') { $inFact = $true; continue }
        if ($inFact -and $l -match '^value\s*=\s*(\d+)') { $offset = [int]$Matches[1]; break }
        if ($l -match '^\[\[') { $inFact = $false }
    }
    if ($null -eq $offset) { throw "no tcp.port_offset fact in $TcpFacts" }
    $rng = New-Object System.Random
    for ($try = 0; $try -lt 200; $try++) {
        # Registered-port range below the ephemeral range, so the pair stays below 65536.
        $p = $rng.Next(20000, [math]::Min(49151, 65535 - $offset))
        $t = $p + $offset
        if ($Taken -contains $p -or $Taken -contains $t) { continue }
        if ((Test-PortFree $p -Udp) -and (Test-PortFree $p) -and (Test-PortFree $t)) { return @{ Udp = $p; Tcp = $t; Offset = $offset } }
    }
    throw 'no free zone port pair found'
}

$script:Exes = $null
function Get-Exes {
    if ($null -ne $script:Exes) { return $script:Exes }
    $b = Invoke-Native 'p3-build-tools.log' 'cargo' @('build', '-p', 'ro-import', '-p', 'ro-server')
    if ($b.Code -ne 0) { throw "cargo build -p ro-import -p ro-server failed (exit code $($b.Code))" }
    $target = Get-TargetDir
    $script:Exes = @{ Import = (Join-Path $target 'debug\ro-import.exe'); Server = (Join-Path $target 'debug\ro-server.exe') }
    foreach ($e in $script:Exes.Values) { if (-not (Test-Path $e)) { throw "missing $e after the build" } }
    return $script:Exes
}

# Replaces exactly one line matching $Pattern (multiline regex) in $Text.
function Set-ConfigLine([string]$Text, [string]$Pattern, [string]$Line) {
    $found = [regex]::Matches($Text, $Pattern)
    if ($found.Count -ne 1) { throw "config/development.toml: expected one line matching $Pattern, found $($found.Count)" }
    return $Text.Replace($found[0].Value, $Line)
}

# True when something accepts a TCP connection on 127.0.0.1:$Port within 2 s.
function Test-TcpListening([int]$Port) {
    $c = New-Object System.Net.Sockets.TcpClient
    try { return $c.ConnectAsync([System.Net.IPAddress]::Loopback, $Port).Wait(2000) -and $c.Connected }
    catch { return $false }
    finally { $c.Close() }
}

function Invoke-Step7 {
    Initialize-ScratchDb
    $exes = Get-Exes
    $problems = @()

    # The imported content of the build (the boot loads it from the database).
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $imp = Invoke-Native 'p3-step7-import.log' $exes.Import @('import', '--build', $Build)
    $importSeconds = [int]$clock.Elapsed.TotalSeconds
    if ($imp.Code -ne 0) { throw "ro-import import --build $Build failed (exit code $($imp.Code))" }
    $imported = $imp.Lines | Where-Object { $_ -match '^\d+ tables imported$' } | Select-Object -Last 1
    # The spawn points of the levels come from the seed command, as on the dev DB (K78; without it
    # the server logs `npc spawns scheduled ... points=0` and the monster check below fails).
    $seed = Invoke-Native 'p3-step7-level-spawner.log' $exes.Import @('level-spawner', '--build', $Build)
    if ($seed.Code -ne 0) { throw "ro-import level-spawner --build $Build failed (exit code $($seed.Code))" }

    # Free loopback ports for every listener: admin, login TLS, login plain, chat/auction (2),
    # clan (2) and clan HTTP, subevent, game events; and one zone UDP/TCP pair per Phase 3 channel.
    $ports = Get-FreeTcpPorts 10
    $taken = @($ports)
    $pairs = @()
    foreach ($zc in $ZoneChannels) {
        $pair = Get-FreeZonePort $taken
        $taken += @($pair.Udp, $pair.Tcp)
        $pairs += [pscustomobject]@{ Zone = $zc.Zone; Channel = $zc.Channel; Name = $zc.Name; Udp = $pair.Udp; Tcp = $pair.Tcp }
    }
    $certs = Join-Path $Root 'certs'
    if (-not (Test-Path (Join-Path $certs 'server-cert.pem'))) { $certs = Join-Path (Get-MainCheckout) 'certs' }
    foreach ($f in 'server-cert.pem', 'server-key.pem', 'ca-cert.pem') {
        if (-not (Test-Path (Join-Path $certs $f))) { throw "the development certificates are missing ($certs\$f, K91 item 11)" }
    }
    $certsUrl = ($certs -replace '\\', '/')
    $logDir = Join-Path $OutDir 'p3-server-logs'
    Remove-Item -Recurse -Force $logDir -ErrorAction SilentlyContinue

    $text = [System.IO.File]::ReadAllText((Join-Path $Root 'config\development.toml'))
    if ($text -notmatch '(?m)^mode\s*=\s*"development"\s*$') { throw 'config/development.toml is not in mode "development"' }
    if ($text -notmatch ('(?m)^client_build\s*=\s*"' + [regex]::Escape($Build) + '"\s*$')) { throw "config/development.toml is not of build $Build" }
    $text = Set-ConfigLine $text '(?m)^bind\s*=\s*"[^"]*:9130"\s*$' "bind = ""127.0.0.1:$($ports[0])"""
    $text = Set-ConfigLine $text '(?m)^dir\s*=\s*"[^"]*"\s*$' "dir = '$logDir'"
    # The development seats of Dorion's channels ([[channel_capacity]], Task 24) name channels 1 and 2:
    # this run serves both, so they stay.
    # K116: every listener and every zone endpoint is a game-server row. The scratch database gets the
    # rows of this run (loopback, free ports; the plain-HTTP listener enabled), replacing the
    # development seed `ro-import import` wrote: one endpoint per Phase 3 channel.
    $rowsFile = Join-Path $OutDir 'game-server-rows.phase3-acceptance.toml'
    $rows = @(
        '[server]', 'id = 1', 'name = "Rizeonline"', 'shard_name = "Rizeonline"', '',
        '[[listener]]', 'service = "login_tls"', 'listen_ip = "127.0.0.1"', "port = $($ports[1])", '',
        '[[listener]]', 'service = "login_dev"', 'listen_ip = "127.0.0.1"', "port = $($ports[2])", '',
        '[[listener]]', 'service = "chat_auction"', 'listen_ip = "127.0.0.1"', "port = $($ports[3])", '',
        '[[listener]]', 'service = "chat_auction"', 'listen_ip = "127.0.0.1"', "port = $($ports[4])", 'sort_order = 1', '',
        '[[listener]]', 'service = "clan"', 'listen_ip = "127.0.0.1"', "port = $($ports[5])", '',
        '[[listener]]', 'service = "clan"', 'listen_ip = "127.0.0.1"', "port = $($ports[6])", 'sort_order = 1', '',
        '[[listener]]', 'service = "clan_http"', 'listen_ip = "127.0.0.1"', "port = $($ports[7])", '',
        '[[listener]]', 'service = "subevent"', 'listen_ip = "127.0.0.1"', "port = $($ports[8])", '',
        '[[listener]]', 'service = "game_events"', 'listen_ip = "127.0.0.1"', "port = $($ports[9])"
    )
    $id = 0
    foreach ($p in $pairs) {
        $id++
        $rows += @('', '[[zone_endpoint]]', "endpoint_id = $id", 'listen_ip = "127.0.0.1"', 'advertised_ip = "127.0.0.1"', "udp_port = $($p.Udp)",
            "channels = [{ zone_id = $($p.Zone), channel = $($p.Channel) }]")
    }
    [System.IO.File]::WriteAllLines($rowsFile, [string[]]$rows, $Utf8)
    $rowsRun = Invoke-Native 'p3-step7-game-server-rows.log' $exes.Import @('game-server-rows', '--replace', '--file', $rowsFile)
    if ($rowsRun.Code -ne 0) { throw "ro-import game-server-rows failed (exit code $($rowsRun.Code))" }

    $text = $text.Replace('"certs/', """$certsUrl/")
    $config = Join-Path $OutDir 'development.phase3-acceptance.toml'
    [System.IO.File]::WriteAllText($config, $text, $Utf8)
    $zoneText = (@($pairs | ForEach-Object { "$($_.Name) UDP $($_.Udp) / TCP $($_.Tcp)" }) -join ', ')
    $portText = "admin $($ports[0]), login TLS $($ports[1]), login plain $($ports[2]), chat/auction $($ports[3])/$($ports[4]), clan $($ports[5])/$($ports[6])/$($ports[7]), subevent $($ports[8]), game events $($ports[9]); zones: $zoneText"

    $health = $null; $check = $null; $stop = $null; $exitCode = $null; $listening = @()
    $stdout = Join-Path $OutDir 'p3-step7-server.stdout.log'
    $stderr = Join-Path $OutDir 'p3-step7-server.stderr.log'
    $proc = Start-Process -FilePath $exes.Server -ArgumentList @('--config', "`"$config`"") -WorkingDirectory $Root -WindowStyle Hidden -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    # The server never outlives this step, also when something below throws.
    try {
        $null = $proc.Handle # keeps the exit code readable after the process ends
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
        while ($clock.Elapsed -lt $BootTimeout -and -not $proc.HasExited) {
            $health = Invoke-LoopbackHttp 'GET' "http://127.0.0.1:$($ports[0])/health"
            if ($null -ne $health) { break }
            Start-Sleep -Milliseconds 500
        }
        $bootSeconds = [math]::Round($clock.Elapsed.TotalSeconds, 1)
        if ($proc.HasExited) {
            $exitCode = $proc.ExitCode
            $problems += "the server exited during boot (exit code $exitCode)"
        }
        else {
            if ($null -eq $health) { $problems += "/health did not answer within $($BootTimeout.TotalSeconds) s" }
            # Every Phase 3 endpoint accepts its zone TCP connection.
            $listening = @($pairs | Where-Object { Test-TcpListening $_.Tcp })
            $check = Invoke-TlsGet $ports[1] $LoginHost '/check' (Join-Path $certs 'ca-cert.pem')
            # The admin `shutdown` command (K94 P8: the same path as Ctrl+C and the service stop).
            $stop = Invoke-LoopbackHttp 'POST' "http://127.0.0.1:$($ports[0])/cmd/shutdown" '{}'
            if ($null -eq $stop -or $stop.Status -ne 200) { $problems += "admin shutdown command answered $(if ($stop) { $stop.Status } else { 'nothing' })" }
            if ($proc.WaitForExit([int]$StopTimeout.TotalMilliseconds)) { $exitCode = $proc.ExitCode }
            else {
                $problems += "no clean stop within $($StopTimeout.TotalSeconds) s after the shutdown command (killed)"
                Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            }
            if ($null -ne $exitCode -and $exitCode -ne 0) { $problems += "exit code $exitCode after the shutdown command" }
        }
    }
    finally {
        if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue; $problems += 'the server was still running at the end of the step (killed)' }
    }
    # The server's JSON log (file layer), masked like every other output.
    $log = @()
    foreach ($f in Get-ChildItem $logDir -File -ErrorAction SilentlyContinue) { $log += @(Get-Content -Encoding UTF8 $f.FullName | ForEach-Object { Hide-Secret $_ }) }
    [System.IO.File]::WriteAllLines((Join-Path $OutDir 'p3-step7-server.log'), [string[]]$log, $Utf8)
    foreach ($f in $stdout, $stderr) { if (Test-Path $f) { [System.IO.File]::WriteAllText($f, (Hide-Secret ([System.IO.File]::ReadAllText($f))), $Utf8) } }
    $booted = @($log | Where-Object { $_ -match '"boot complete"' }).Count -gt 0
    $drained = @($log | Where-Object { $_ -match '"persistence drained"' }).Count -gt 0
    $stopped = @($log | Where-Object { $_ -match '"shutdown complete"' }).Count -gt 0
    $notImported = @($log | Where-Object { $_ -match 'content not imported yet' }).Count -gt 0
    $running = @($log | Where-Object { $_ -match '"msg"\s*:\s*"instance .+ running"' }).Count
    # Phase 3: the spawn tables loaded (the admin spawn command needs an online character, so with no
    # client online the spawn scheduling is verified from the boot log instead).
    $spawnPoints = 0
    foreach ($l in $log) {
        if ($l -match '"msg"\s*:\s*"npc spawns scheduled"' -and $l -match '"points"\s*:\s*(\d+)') { if ([int]$Matches[1] -gt 0) { $spawnPoints += [int]$Matches[1] } }
    }
    if ($null -ne $health -and ($health.Status -ne 200 -or $health.Body -notmatch '"status"\s*:\s*"ok"')) { $problems += "/health answered $($health.Status) $($health.Body)" }
    if ($null -ne $check -and ($check.Status -ne 200 -or $check.Problem)) { $problems += "/check over TLS: status $($check.Status) $($check.Problem)" }
    if (-not $booted) { $problems += 'no "boot complete" log line' }
    if (-not $drained) { $problems += 'no "persistence drained" log line' }
    if (-not $stopped) { $problems += 'no "shutdown complete" log line' }
    if ($notImported) { $problems += 'the server found no imported content' }
    if ($running -ne $pairs.Count) { $problems += "$running of $($pairs.Count) instances logged ""running""" }
    if ($listening.Count -ne $pairs.Count) { $problems += "$($listening.Count) of $($pairs.Count) zone TCP ports accepted a connection" }
    if ($spawnPoints -le 0) { $problems += 'no "npc spawns scheduled" log line with points > 0 (spawn tables not loaded, or no spawn points)' }
    $healthText = if ($null -ne $health) { "$($health.Status) ``$($health.Body)``" } else { 'no answer' }
    $checkText = if ($null -eq $check) { 'not sent' } elseif ($check.Problem) { "failed: $($check.Problem)" } else { "$($check.Status) over $($check.Protocol) (SNI $LoginHost; $script:TlsVerdict), body $($check.Body.Length) bytes" }
    $numbers = "import $importSeconds s ($imported); development boot to /health $bootSeconds s; Phase 3 endpoints from the game-server rows (K116): $($pairs.Count) channels, $running instances running, $($listening.Count)/$($pairs.Count) zone TCP ports accepting; GET /check over TLS: $checkText; admin GET /health: $healthText; admin ``shutdown``: $(if ($stop) { $stop.Status } else { 'no answer' }), exit code $exitCode, ""persistence drained"": $drained, ""shutdown complete"": $stopped, spawn points scheduled: $spawnPoints"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    $details = @("Ports of this run (loopback, chosen free at run time; the default ports of a running server are never used): $portText.", '', "Server log of the run: ``tmp/acceptance/p3-step7-server.log`` (git-ignored). Instance and shutdown lines:", '', '```text')
    $details += @($log | Where-Object { $_ -match '"(boot complete|stop requested|instances stopped|persistence drained|world stopped|shutdown complete)"|"instance .+ running"|"npc spawns scheduled"' } | ForEach-Object { if ($_ -match '"msg"\s*:\s*"([^"]+)"') { $Matches[1] } else { $_ } })
    $details += @('Admin `/cmd/spawn` was not called: the admin spawn command needs an online character, and no client is online in this run; the spawn tables are verified from the boot log (`npc spawns scheduled` with `points > 0`), and `/health` answers.')
    $details += '```'
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

# ---------------------------------------------------------------- step 8: guessed-value register

# True when $Name occurs in $Text as a whole name: not preceded or followed by a letter, digit or `_`.
function Test-WholeName([string]$Text, [string]$Name) {
    return [regex]::IsMatch($Text, '(?<![A-Za-z0-9_])' + [regex]::Escape($Name) + '(?![A-Za-z0-9_])')
}

# The guessed records of phase $Phase in the matrix document (`| `id` | dir | phase | impl | status |
# tested |`): @{ Id; Name; Impl } with the name a register row names it by (the last segment of the id).
function Get-GuessedRecords([string[]]$MatrixLines, [int]$Phase) {
    $out = @()
    foreach ($l in $MatrixLines) {
        if ($l -match ('^\| `([^`]+)` \| [^|]+ \| ' + $Phase + ' \| ([^|]+?) \| guessed \|')) {
            $id = $Matches[1]
            $name = ($id -split '[:.]')[-1]
            $out += [pscustomobject]@{ Id = $id; Name = $name; Impl = $Matches[2] }
        }
    }
    return $out
}

# The row count the approval decision names (`<n> guessed rows`), or $null.
function Get-ApprovedRowCount([string]$DecisionRow) {
    if ($DecisionRow -match '(\d+) guessed rows') { return [int]$Matches[1] }
    return $null
}

function Invoke-Step8 {
    $problems = @()
    $regLines = @(Get-Content -Encoding UTF8 $Register)
    $rows = @($regLines | Where-Object { $_ -match '^\|' } | Select-Object -Skip 2)
    $resolved = @($rows | Where-Object { $_ -match '^\|\s*~~' })
    if ($rows.Count -eq 0) { $problems += 'the register has no row (vacuum guard)' }

    # The Phase 3 register is presented for approval at this step (Task 42 Step 4): no approval line
    # is required yet; one present is reported.
    $approvalLine = $regLines | Where-Object { $_ -match '^> \*\*Approved by the user on [0-9]{4}-[0-9]{2}-[0-9]{2}' } | Select-Object -First 1
    $approvalText = if ($approvalLine) { 'approval line present' } else { 'not yet approved (presented for approval)' }

    # Counts computable from the repository (no database):
    # - Phase 3 catalog records with status guessed (catalog/*.toml records: `phase = 3` + `status = "guessed"`).
    $catalogGuessed = 0
    $catalogRecords = 0
    foreach ($f in (Get-ChildItem -Recurse -File -Filter '*.toml' (Join-Path $Root 'catalog'))) {
        $recPhase = $null; $recStatus = $null
        foreach ($l in (Get-Content -Encoding UTF8 $f.FullName)) {
            if ($l -match '^\s*\[\[' -or ($l -match '^phase\s*=\s*(\d+)' -and $null -eq $recPhase) -or ($l -match '^status\s*=\s*"([^"]*)"' -and $null -eq $recStatus)) {
                if ($l -match '^\s*\[\[') {
                    if ($recPhase -eq '3') { $catalogRecords++; if ($recStatus -eq 'guessed') { $catalogGuessed++ } }
                    $recPhase = $null; $recStatus = $null
                }
                elseif ($l -match '^phase\s*=\s*(\d+)') { $recPhase = $Matches[1] }
                elseif ($l -match '^status\s*=\s*"([^"]*)"') { $recStatus = $Matches[1] }
            }
        }
        if ($recPhase -eq '3') { $catalogRecords++; if ($recStatus -eq 'guessed') { $catalogGuessed++ } }
    }
    if ($catalogRecords -eq 0) { $problems += 'no Phase 3 catalog record found (vacuum guard)' }

    # - mechanic_setting rows used by Phase 3, as documented in docs/data/tables/mechanic_setting.md.
    $mechDoc = Join-Path $Root 'docs\data\tables\mechanic_setting.md'
    $mechRows = 0; $mechGuessed = 0
    if (Test-Path $mechDoc) {
        foreach ($l in (Get-Content -Encoding UTF8 $mechDoc)) {
            if ($l -match '^\| `[^`]+` \|') { $mechRows++; if ($l -match '\|\s*guessed\s*\|') { $mechGuessed++ } }
        }
    }
    else { $problems += 'docs/data/tables/mechanic_setting.md is missing' }

    # - npc_stat and drop values: the counts the approvals state (K161/K162, K172); a count of the
    #   stored rows needs the database (scratch DB) and is not faked here.
    $k161 = Get-Decision 'K161'
    $npcText = if ($k161) {
        $m = [regex]::Match($k161.Row, '(\d+) monster types, (\d+) values: (\d+) observed')
        if ($m.Success) { "$($m.Groups[1].Value) monster types, $($m.Groups[2].Value) values, $($m.Groups[3].Value) observed, the rest guessed (K161 approval; stored status rows need the DB query)" } else { 'K161 count not parsed; see the decision log' }
    } else { $problems += 'decision K161 is not in the decision log'; 'K161 missing' }
    $k172 = Get-Decision 'K172'
    $dropText = if ($k172) { 'placeholder 50 % per K172 (monster_drop_slot.drop_rate 5000/10000, chest chance 5000 bp); the stored count of drop chance rows needs the DB query' } else { $problems += 'decision K172 is not in the decision log'; 'K172 missing' }

    $numbers = "register: $($rows.Count) rows ($($rows.Count - $resolved.Count) open guesses, $($resolved.Count) resolved and kept struck through; $approvalText); Phase 3 catalog records: $catalogRecords, of them status ``guessed``: $catalogGuessed; ``mechanic_setting`` rows documented for Phase 3: $mechRows, guessed: $mechGuessed; ``npc_stat`` values: $npcText; drop chances: $dropText (register rows that name no catalog record, server-design and configuration guesses, are not cross-checked)"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    $details = @('Counts computable from the repository and the approvals (no database):', '',
        "- Phase 3 catalog records: $catalogRecords; status ``guessed``: $catalogGuessed (catalog/*.toml records with ``phase = 3``)",
        "- ``content.mechanic_setting`` rows documented for Phase 3: $mechRows; guessed: $mechGuessed (``docs/data/tables/mechanic_setting.md`` table rows)",
        "- ``content.npc_stat`` values: $npcText",
        "- Drop chances: $dropText",
        '', 'Counts that need the database (the scratch DB of step 7, when run):',
        '- ``SELECT count(*) FROM content.npc_stat_value_status WHERE value_status = ''guessed''``',
        '- ``SELECT count(*) FROM content.monster_drop_slot WHERE drop_rate <> 10000`` and the group/chest tables; the placeholder chances are approved in K172',
        '- ``SELECT count(*) FROM content.mechanic_setting WHERE status = ''guessed''``',
        '', "The register ``$Register``, every row, for the user's approval (R-PROTO-10):", '')
    $details += @($regLines | Where-Object { $_ -match '^\|' })
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}
# ---------------------------------------------------------------- step 9: links

# True when the file holds a line matching $Pattern.
function Test-FileLine([string]$Path, [string]$Pattern) {
    return @(Get-Content -Encoding UTF8 $Path | Where-Object { $_ -match $Pattern }).Count -gt 0
}

function Invoke-Step9 {
    $problems = @()
    $details = @('| Record | File | Decisions | Approval line |', '|---|---|---|---|')
    $approvals = @()
    $present = 0
    foreach ($l in $Links) {
        $exists = Test-Path (Join-Path $Root $l.File)
        if ($exists) { $present++ } else { $problems += "missing $($l.File)" }
        $ds = @()
        foreach ($id in $l.Decisions) {
            $d = Get-Decision $id
            if ($d) { $ds += "$id ($($d.Title))" } else { $ds += "$id **MISSING**"; $problems += "decision $id not in the decision log" }
        }
        # A user approval: the file records it in a line of the documented form.
        $approvalCell = '-'
        if ($l.Approval) {
            $ok = $exists -and (Test-FileLine (Join-Path $Root $l.File) $l.Approval)
            $approvals += "$($l.Short) $(if ($ok) { 'recorded' } else { 'MISSING' })"
            $approvalCell = if ($ok) { 'recorded' } else { '**MISSING**' }
            if (-not $ok) { $problems += "$($l.File) has no approval line for $($l.Short)" }
        }
        $rel = $l.File -replace '^docs/phase-3/', ''
        $link = if ($l.File -like 'docs/phase-3/*') { "[$rel]($rel)" } else { "[$($l.File)](../$($l.File -replace '^docs/', ''))" }
        $details += "| $($l.What) | $link$(if (-not $exists) { ' **MISSING**' }) | $(if ($ds.Count) { $ds -join '; ' } else { '-' }) | $approvalCell |"
    }
    $recorded = @($approvals | Where-Object { $_ -like '* recorded' }).Count
    $numbers = "$($Links.Count) records linked ($present present); user approvals recorded $recorded/$($approvals.Count): $($approvals -join ', ')"
    if ($problems.Count) { $numbers += '; ' + ($problems -join '; ') }
    return @{ Status = $(if ($problems.Count -eq 0) { 'pass' } else { 'fail' }); Numbers = $numbers; Details = $details }
}

# ---------------------------------------------------------------- self-test

# The parsers of the steps on fixed text (no build, no database): nextest summary and PASS lines, the
# matrix phase row and the guessed records, the whole-name lookup. Exit code 0 when every check holds.
function Invoke-SelfTest {
    $fails = @()
    function Check([bool]$Ok, [string]$What) { if (-not $Ok) { $script:SelfFails += $What } }
    $script:SelfFails = @()
    $nx = @(
        '        PASS [   0.012s] ( 1/2) ro-game::town_return town_return_lands_within_the_random_radius',
        '        FAIL [   0.020s] ( 2/2) ro-game::town_return refused_town_return_sends_0x38_with_the_reason',
        '     Summary [   0.031s] 2 tests run: 1 passed, 1 failed, 3 skipped'
    )
    $s = Get-NextestSummary $nx
    Check ($s.Run -eq 2 -and $s.Passed -eq 1 -and $s.Failed -eq 1 -and $s.Skipped -eq 3) 'Get-NextestSummary'
    $p = Get-PassedTests $nx
    Check ((Test-Passed $p 'ro-game::town_return' 'town_return_lands_within_the_random_radius') -and -not (Test-Passed $p 'ro-game::town_return' 'refused_town_return_sends_0x38_with_the_reason')) 'Get-PassedTests'
    $matrix = @(
        'Closed phases: 1 to 3.',
        '| 1 (closed) | 62 | 0 | 0 | 62 | 62 | 62 |',
        '| 2 (closed) | 36 | 1 | 0 | 35 | 35 | 35 |',
        '| 3 (closed) | 111 | 0 | 0 | 111 | 111 | 111 |',
        '| 4 | 2 | 0 | 0 | 0 | 0 | 0 |',
        '| `tcp:0x38:town_teleport_reject` | s2c | 2 | implemented | guessed | ro-game::town_return |',
        '| `tcp:0x27:chat_gm_message_28` | s2c | 2 | none | guessed | no |',
        '| `rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep` | s2c | 3 | none | guessed | no |',
        '| `tcp:0x05:town_return_request` | c2s | 2 | implemented | verified | ro-game::town_return |'
    )
    $row = Get-PhaseRow $matrix 3
    Check ($null -ne $row -and $row.Closed -and $row.Rows -eq 111 -and $row.Both -eq 111) 'Get-PhaseRow (closed phase 3)'
    $open3 = Get-PhaseRow $matrix 4
    Check ($null -ne $open3 -and -not $open3.Closed -and $open3.Rows - $open3.Both -eq 2) 'Get-PhaseRow (open phase 4)'
    Check ($null -eq (Get-PhaseRow $matrix 9)) 'Get-PhaseRow (no row)'
    Check ((Get-ClosedPhase $matrix[0]) -eq 3 -and (Get-ClosedPhase 'Closed phases: 1.') -eq 1 -and (Get-ClosedPhase 'Closed phases: none.') -eq 0 -and (Get-ClosedPhase 'Closed phases: 1, 2.') -eq -1) 'Get-ClosedPhase'
    $openRows = @(Get-OpenRows $matrix 3)
    Check ($openRows.Count -eq 1 -and $openRows[0] -eq 'rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep (impl none, tested no)') 'Get-OpenRows'
    $g = @(Get-GuessedRecords $matrix 3)
    Check ($g.Count -eq 1 -and $g[0].Id -eq 'rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep' -and $g[0].Name -eq 'Client_TeleportBlockStatusRep' -and $g[0].Impl -eq 'none') 'Get-GuessedRecords'
    Check ((Get-ApprovedRowCount '| K135 | t | (Task 33: 10 closed, 7 carried, 30 new, 102 guessed rows). |') -eq 102 -and $null -eq (Get-ApprovedRowCount '| K1 | t | no count |')) 'Get-ApprovedRowCount'
    Check ((Test-WholeName '| Frame kind of s2c 0x38 `town_teleport_reject`: cipher |' 'town_teleport_reject') -and -not (Test-WholeName '| town_teleport_reject_x |' 'town_teleport_reject')) 'Test-WholeName'
    $gapLink = $Links | Where-Object { $_.File -eq $GapList } | Select-Object -First 1
    Check (('Approved by the user on 2026-12-16 (decision K180): the Phase 3 gap list' -match $gapLink.Approval) -and -not ('Status: approved by the user 2026-12-09, K114' -match $gapLink.Approval)) 'link approval pattern'
    if ($script:SelfFails.Count) {
        Write-Host "SELF-TEST FAILED: $($script:SelfFails -join ', ')"
        return $false
    }
    Write-Host 'SELF-TEST OK: nextest summary and PASS lines, matrix phase row, closed phases, open rows, guessed records, approved row count, whole-name lookup, approval pattern'
    return $true
}

if ($SelfTest) {
    if (Invoke-SelfTest) { exit 0 } else { exit 1 }
}

# ---------------------------------------------------------------- main

$StepNames = @{
    1 = 'CI gate `scripts/ci.ps1 -Scope all` and the `full` tests'
    2 = '`ro-codegen check`; K112 implementation matrix: phase 3 closed, 0 open'
    3 = 'Golden: Phase 3 records with captures (NPC wire and BP_NPC_Base_C opens, death, equipment, loot, progression, buffs, regeneration, Phase 3 TCP and UDP records)'
    4 = 'Parity (Task 34): pre-registered tests and thresholds against `docs/phase-3/parity.md`'
    5 = 'Anti-dupe suite (Task 33) green'
    6 = 'Replay guard green'
    7 = 'Boot with spawned monsters and admin `/health`; shutdown drains persistence including pending item jobs'
    8 = 'Guessed-value register (R-PROTO-10) printed for approval; counts against the register'
    9 = 'Links: E2E-A/B/C, observation protocol, official sessions, drop sample, parity, Task 9/35/36/37a/37 approvals and the gap-list approval'
}
$Mark = @{ pass = [char]::ConvertFromUtf32(0x2705); fail = [char]::ConvertFromUtf32(0x274C) }

$savedEnv = @{}
foreach ($k in 'DATABASE_URL', 'SQLX_OFFLINE', 'RO_DB_URL', 'RO_LEGACY_ROOT') { $savedEnv[$k] = [Environment]::GetEnvironmentVariable($k) }
Remove-Item Env:DATABASE_URL -ErrorAction SilentlyContinue
$env:SQLX_OFFLINE = 'true' # checked sqlx macros compile from the committed .sqlx/ data (K81), as in ci.ps1
Initialize-Secrets

$commit = (& git rev-parse --short HEAD).Trim()
$branch = (& git rev-parse --abbrev-ref HEAD).Trim()
$dirty = @(& git status --porcelain -- . ':(exclude)docs/phase-3/acceptance-report.md' ':(exclude)graphify-out/cache').Count
$started = Get-Date
$results = New-Object System.Collections.ArrayList
$total = [System.Diagnostics.Stopwatch]::StartNew()
$dropped = $true
try {
    foreach ($n in $Selected) {
        Write-Host ''
        Write-Host "==> acceptance step $n`: $($StepNames[$n])"
        $clock = [System.Diagnostics.Stopwatch]::StartNew()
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

$failed = @($results | Where-Object { $_.Status -ne 'pass' }).Count
$outcome = if ($failed -gt 0) { "$failed step(s) failed" } else { 'all steps passed' }

$md = New-Object System.Collections.Generic.List[string]
$md.Add('<!-- Generated by scripts/phase3-acceptance.ps1 (or .sh); do not edit by hand except the "User acceptance" section. -->')
$md.Add('')
$md.Add('# Phase 3 acceptance report')
$md.Add('')
$md.Add("Generated $($started.ToString('yyyy-MM-dd HH:mm')) by ``scripts/phase3-acceptance.ps1`` on commit ``$commit`` (branch ``$branch``$(if ($dirty) { ", $dirty uncommitted change(s)" } else { ', clean working tree' })), client build ``$Build``, total $([int]$total.Elapsed.TotalSeconds) s. Steps run: $($Selected -join ', ')$(if (-not $Complete) { ' (partial run)' }).")
$md.Add('')
$md.Add("**Result: $outcome.** Criteria: spec section 17 Phase 3 ([spec](../superpowers/specs/2026-12-06-rust-server-design.md)), plan Phase 3 Task 42; the decisions in [the decision log](../brainstorm/2026-12-06-decision-log.md). The real-client criteria (two players in the world, channels, zone change, chat, teleports) are the end-to-end records of step 9. Logs of the run: ``tmp/acceptance/`` (git-ignored).")
$md.Add('')
$md.Add('| # | Step | Result | Time | Key numbers |')
$md.Add('|---|---|---|---:|---|')
foreach ($r in $results) {
    $n = $r.Number
    $md.Add("| $n | $($StepNames[$n]) | $(if ($r.Status -eq 'pass') { $Mark.pass } else { $Mark.fail }) | $($r.Seconds) s | $($r.Numbers -replace '\|', '\|') |")
}
$md.Add('')
$md.Add('## Step details')
foreach ($r in $results) {
    if (-not $r.Details -or $r.Details.Count -eq 0) { continue }
    $md.Add('')
    $md.Add("### Step $($r.Number)")
    $md.Add('')
    foreach ($l in $r.Details) { $md.Add($l) }
}
$md.Add('')
$md.Add('## User acceptance')
$md.Add('')
$md.Add('Status: **pending user acceptance** (plan Phase 3 Task 42 Step 4).')
$md.Add('')
$md.Add('- Date: _(placeholder, filled at the acceptance)_')
$md.Add('- Approval note and decision: _(placeholder: the K-decision that records the acceptance)_')
$md.Add('- Presented for approval: this report, the guessed-value register (step 8, R-PROTO-10), the end-to-end records (step 9) and the gap list additions made at the acceptance.')
New-Item -ItemType Directory -Force (Split-Path -Parent $ReportPath) | Out-Null
[System.IO.File]::WriteAllText($ReportPath, (($md.ToArray() -join "`n") + "`n"), $Utf8)

# R-SEC-1: no stored output may hold the database password or URL.
$leaks = @()
foreach ($f in @(Get-ChildItem $OutDir -File -Recurse) + @(Get-Item $ReportPath)) {
    $t = [System.IO.File]::ReadAllText($f.FullName)
    $hit = $false
    foreach ($s in $Secrets) { if ($s -and $t.Contains($s)) { $hit = $true } }
    if ($hit) {
        $leaks += (Get-RelativePath $f.FullName)
        [System.IO.File]::WriteAllText($f.FullName, (Hide-Secret $t), $Utf8)
    }
}

Write-Host ''
Write-Host '==> Phase 3 acceptance summary'
foreach ($r in $results) { Write-Host ('    {0} {1,-6} {2,6} s  {3}' -f $r.Number, $r.Status, $r.Seconds, $r.Numbers) }
if ($leaks.Count -gt 0) { Write-Host "    SECRET LEAK in: $(($leaks | Sort-Object -Unique) -join ', ') (these files were redacted in place; the run fails)" }
Write-Host "report: $(Get-RelativePath $ReportPath)"
$ok = ($failed -eq 0 -and $leaks.Count -eq 0 -and $dropped)
Write-Host "PHASE 3 ACCEPTANCE $(if ($ok) { 'OK' } else { 'FAILED' }): $outcome"
if ($ok) { exit 0 } else { exit 1 }
