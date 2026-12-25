# The one trial of the quest reset (K242 (1), Phase 5 Task 1c) on a RESTORED COPY of a backup, in a scratch
# database. It never writes to the development database: it only reads it when no backup is named (pg_dump).
#
#   powershell -ExecutionPolicy Bypass -File tools\quest-reset\trial.ps1 -Release <folder with the ro-import.exe of this
#       tree> [-Backup <dump>] [-ContentIsOf 2026-12-04]
#
# Steps: restore the backup into the scratch database (dropped and made again; never the database of RO_DB_URL);
# bring it to the schema of this tree as the switch does before its reset: `ro-import import` of the build the
# content is of (the migrations first; it also puts back a mark moved ahead without an import, -ContentIsOf, K261);
# seed quest rows for two characters, so the reset deletes something real (the development database holds none);
# count the rows of every game table; dump the scratch database (reset.py checks a backup of the database it
# changes); run tools/quest-reset/reset.py on it with the build typed in; count again and compare. The scratch
# database stays for a look; the last line says how to drop it.
#
# Exit 0 = the reset deleted exactly the quest rows and nothing else; 1 = refused or a difference; 2 = could not run.
# The database address (with its password) comes from .env and goes only into the environment of the programs.
param(
    [string]$Backup = '',
    [string]$Build = '2026-12-17',
    [string]$ContentIsOf = '',
    [Parameter(Mandatory)][string]$Release,
    [string]$BuildsDir = 'C:\rizeonline\data\builds',
    [string]$ScratchDb = 'rizeonline_reset_trial',
    [string]$PgBin = '',
    [string]$Python = 'python'
)
$ErrorActionPreference = 'Stop'
$Root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$BackupDir = 'C:\rizeonline-private\db-backups'
$Quest = @{
    'quest_progress'        = 'true'
    'character_quest_reset' = 'true'
    'account_quest_reset'   = 'true'
    # tools/quest-reset/reset.py WHEEL: the quest wheel's rows of game.player_event_timing
    'player_event_timing'   = 'data_type = 1'
}

function Fail([int]$Code, [string]$Text) { Write-Host "TRIAL ${Text}"; exit $Code }

if ($Build -notmatch '^\d{4}-\d{2}-\d{2}$') { Fail 2 "FAILED: -Build $Build is no client build" }
if ($ContentIsOf -and $ContentIsOf -notmatch '^\d{4}-\d{2}-\d{2}$') { Fail 2 "FAILED: -ContentIsOf $ContentIsOf is no client build" }
if ($ScratchDb -notmatch '^[a-z][a-z0-9_]*(trial|scratch)[a-z0-9_]*$') { Fail 2 "FAILED: the scratch database name must contain 'trial' or 'scratch'" }
if (-not $PgBin) {
    $PgBin = Get-ChildItem 'C:\Program Files\PostgreSQL' -Directory -ErrorAction SilentlyContinue |
        Sort-Object { [int]($_.Name -replace '\D', '') } -Descending | Select-Object -First 1 |
        ForEach-Object { Join-Path $_.FullName 'bin' }
}
foreach ($tool in 'psql', 'pg_dump', 'pg_restore') {
    if (-not (Test-Path (Join-Path $PgBin "$tool.exe"))) { Fail 2 "FAILED: $tool.exe not in '$PgBin' (name it with -PgBin)" }
}

# The development address from .env, in variables only.
$envFile = @((Join-Path $Root '.env'), 'C:\rizeonline\.env') | Where-Object { Test-Path $_ } | Select-Object -First 1
$line = Get-Content $envFile -ErrorAction SilentlyContinue | Where-Object { $_ -match '^\s*RO_DB_URL\s*=' } | Select-Object -Last 1
if (-not $line) { Fail 2 'FAILED: RO_DB_URL is not in .env' }
$devUrl = ($line -replace '^\s*RO_DB_URL\s*=\s*', '').Trim().Trim('"', "'")
$u = [UriBuilder]$devUrl
$DevDb = $u.Path.TrimStart('/')
if (-not $DevDb) { Fail 2 'FAILED: RO_DB_URL names no database' }
if ($DevDb -eq $ScratchDb) { Fail 2 'FAILED: the scratch database is the development database' }
$scratchUrl = $devUrl -replace '/[^/?]+(\?.*)?$', "/$ScratchDb`$1"
if (([UriBuilder]$scratchUrl).Path -ne "/$ScratchDb") { Fail 2 'FAILED: the scratch address could not be made' }
$PgArgs = @('-h', $u.Host, '-p', "$(if ($u.Port -gt 0) { $u.Port } else { 5432 })", '-U', [Uri]::UnescapeDataString($u.UserName))
$PgPassword = [Uri]::UnescapeDataString($u.Password)

# Runs a program with the password (and other values) in its environment only; returns its output lines.
function Invoke-Tool([string]$Exe, [string[]]$Arguments, [hashtable]$Env = @{}, [string]$InputText = $null, [int[]]$Ok = @(0)) {
    $vars = @{ PGPASSWORD = $PgPassword } + $Env
    $old = @{}
    foreach ($k in $vars.Keys) { $old[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $vars[$k]) }
    $pref = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try {
        if ($InputText) { $out = $InputText | & $Exe @Arguments 2>&1 | ForEach-Object { "$_" } }
        else { $out = & $Exe @Arguments 2>&1 | ForEach-Object { "$_" } }
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $pref
        foreach ($k in $old.Keys) { [Environment]::SetEnvironmentVariable($k, $old[$k]) }
    }
    if ($Ok -notcontains $code) { $out | ForEach-Object { "    $_" } | Write-Host; throw "$(Split-Path $Exe -Leaf) ended with $code" }
    $script:LastCode = $code
    return $out
}
function Invoke-Sql([string]$Db, [string]$Sql) {
    $f = Join-Path $env:TEMP "quest-reset-trial-$PID.sql"
    [IO.File]::WriteAllText($f, $Sql)
    try { Invoke-Tool (Join-Path $PgBin 'psql.exe') ($PgArgs + @('-d', $Db, '-X', '-A', '-t', '-q', '-v', 'ON_ERROR_STOP=1', '-f', $f)) }
    finally { Remove-Item $f -Force -ErrorAction SilentlyContinue }
}
# Row count of every table of the schema game, and the quest rows that go, as "name|count" lines.
function Get-Counts([string]$Db) {
    $going = ($Quest.Keys | Sort-Object | ForEach-Object { "SELECT 'going ' || '$_', count(*) FROM game.$_ WHERE $($Quest[$_])" }) -join "`nUNION ALL "
    $sql = @"
SELECT format('SELECT %L, count(*) FROM %I.%I', 'game.' || tablename, schemaname, tablename)
FROM pg_tables WHERE schemaname = 'game' ORDER BY tablename \gexec
$going;
"@
    $rows = @{}
    foreach ($l in (Invoke-Sql $Db $sql)) { if ($l -match '^(.+)\|(\d+)$') { $rows[$Matches[1]] = [long]$Matches[2] } }
    return $rows
}

try {
    $stamp = Get-Date -Format 'yyyy-MM-dd-HHmm'
    if (-not $Backup) {
        New-Item -ItemType Directory -Force $BackupDir | Out-Null
        $Backup = Join-Path $BackupDir "$DevDb-$stamp-for-reset-trial.dump"
        Write-Host "== 1/7 no backup named: dumping the development database (read only) -> $Backup"
        Invoke-Tool (Join-Path $PgBin 'pg_dump.exe') ($PgArgs + @('-d', $DevDb, '-Fc', '-f', $Backup)) | Out-Null
    } else {
        Write-Host "== 1/7 backup: $Backup"
    }
    if (-not (Test-Path $Backup)) { Fail 2 "FAILED: no backup at $Backup" }
    $toc = Invoke-Tool (Join-Path $PgBin 'pg_restore.exe') @('-l', $Backup)
    if (-not ($toc -match 'TABLE DATA game quest_progress')) { Fail 1 'REFUSED: the backup holds no game.quest_progress data' }

    Write-Host "== 2/7 restore into the scratch database $ScratchDb (made again)"
    Invoke-Sql 'postgres' "DROP DATABASE IF EXISTS `"$ScratchDb`";" | Out-Null
    Invoke-Sql 'postgres' "CREATE DATABASE `"$ScratchDb`";" | Out-Null
    # Exit 1 = errors the restore went past (an object the new database has already); the counts below show
    # whether the data came.
    $restored = Invoke-Tool (Join-Path $PgBin 'pg_restore.exe') ($PgArgs + @('-d', $ScratchDb, '--no-owner', $Backup)) @{} $null @(0, 1)
    if ($script:LastCode -ne 0) { Write-Host '    pg_restore went past errors:'; $restored | Select-Object -Last 8 | ForEach-Object { "      $_" } | Write-Host }

    $importer = Join-Path $Release 'ro-import.exe'
    if (-not (Test-Path $importer)) { Fail 2 "FAILED: no ro-import.exe in $Release (a release of this tree: scripts\release-for-build.ps1)" }
    $mark = (Invoke-Sql $ScratchDb 'SELECT client_build FROM content.build_info WHERE id = 1;') | Select-Object -First 1
    $of = $mark
    if ($mark -eq $Build) {
        if (-not $ContentIsOf) {
            Fail 1 "REFUSED: the content is marked $Build already. If that mark was moved ahead without an import (K261: content of 2026-12-04 marked 2026-12-17), name the build it is of with -ContentIsOf"
        }
        $of = $ContentIsOf
    }
    Write-Host "== 3/7 migrations of this tree and the content of $of again (content mark: $mark): ro-import import --build $of"
    $out = Invoke-Tool $importer @('import', '--build', $of, '--builds-dir', $BuildsDir,
        '--mapping-dir', (Join-Path $Root 'docs\data\mapping'), '--repository-root', $Root) @{ RO_DB_URL = $scratchUrl }
    $out | Select-Object -Last 4 | ForEach-Object { "    $_" } | Write-Host
    $mark = (Invoke-Sql $ScratchDb 'SELECT client_build FROM content.build_info WHERE id = 1;') | Select-Object -First 1
    if ($mark -ne $of) { Fail 1 "DIFFERENCE: the content mark is $mark after the import of $of" }

    Write-Host '== 4/7 quest rows for two characters (the scratch copy only)'
    # Two quests each, one in progress and one finished, their daily resets, the wheel's wait; and a timing row
    # of another kind, which the reset must keep.
    Invoke-Sql $ScratchDb @"
BEGIN;
DO `$`$ BEGIN IF current_database() <> '$ScratchDb' THEN RAISE EXCEPTION 'wrong database'; END IF; END `$`$;
CREATE TEMPORARY TABLE trial_character ON COMMIT DROP AS
    SELECT character_id, account_id FROM game.character ORDER BY character_id LIMIT 2;
INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4, task5,
        accepted_at, completed_at, count)
    SELECT c.character_id, q.quest_id, q.quest_id, q.done, q.done, 0, 0, 0, 0, now() - interval '1 day',
        CASE WHEN q.done = 1 THEN now() END, q.done
    FROM trial_character AS c
    CROSS JOIN (SELECT quest_id, (row_number() OVER (ORDER BY quest_id) = 2)::int AS done
                FROM content.quest_map ORDER BY quest_id LIMIT 2) AS q
ON CONFLICT DO NOTHING;
INSERT INTO game.character_quest_reset (character_id, reset_at)
    SELECT character_id, now() FROM trial_character ON CONFLICT DO NOTHING;
INSERT INTO game.account_quest_reset (account_id, reset_at)
    SELECT DISTINCT account_id, now() FROM trial_character ON CONFLICT DO NOTHING;
INSERT INTO game.player_event_timing (data_type, character_id, account_id, dynamic_wheel_time, random_anti_defence_time)
    SELECT 1, character_id, NULL, 3600, 0 FROM trial_character
ON CONFLICT (character_id, data_type) WHERE character_id IS NOT NULL DO NOTHING;
INSERT INTO game.player_event_timing (data_type, character_id, account_id, dynamic_wheel_time, random_anti_defence_time)
    SELECT 2, NULL, account_id, 0, 60 FROM trial_character LIMIT 1;
COMMIT;
"@ | Out-Null
    $before = Get-Counts $ScratchDb
    if (-not ($before['game.character'] -gt 0)) { Fail 1 'REFUSED: the restored copy holds no character' }
    Write-Host "    quest rows that go: $(($Quest.Keys | Sort-Object | ForEach-Object { "$_ $($before["going $_"])" }) -join ', ')"
    # vacuum guard: the reset has something to delete in each of its tables, and a timing row to keep
    foreach ($table in $Quest.Keys) { if (-not ($before["going $table"] -gt 0)) { Fail 1 "REFUSED: no seeded rows in game.$table" } }
    if (-not ($before['game.player_event_timing'] -gt $before['going player_event_timing'])) { Fail 1 'REFUSED: no timing row of another kind' }

    $scratchDump = Join-Path $BackupDir "$ScratchDb-$stamp.dump"
    Write-Host "== 5/7 backup of the scratch database for reset.py -> $scratchDump"
    New-Item -ItemType Directory -Force $BackupDir | Out-Null
    Invoke-Tool (Join-Path $PgBin 'pg_dump.exe') ($PgArgs + @('-d', $ScratchDb, '-Fc', '-f', $scratchDump)) | Out-Null

    Write-Host "== 6/7 python tools/quest-reset/reset.py --build $Build (the build typed in by this script)"
    $reset = Join-Path $Root 'tools\quest-reset\reset.py'
    $out = Invoke-Tool $Python @('-I', $reset, '--build', $Build, '--backup', $scratchDump, '--pg-bin', $PgBin) @{ RO_DB_URL = $scratchUrl } "$Build`n" @(0, 1, 2)
    $out | ForEach-Object { "    $_" } | Write-Host
    if ($script:LastCode -ne 0) { Fail $script:LastCode "ENDED: reset.py exit $($script:LastCode); the scratch database is as imported and seeded" }

    Write-Host '== 7/7 rows after, compared'
    $after = Get-Counts $ScratchDb
    $bad = @()
    foreach ($name in ($before.Keys | Where-Object { $_ -like 'game.*' } | Sort-Object)) {
        $table = $name.Substring(5)
        $want = $before[$name]
        if ($Quest.ContainsKey($table)) { $want = $before[$name] - $before["going $table"] }
        $line = "    {0,-40} {1,8} -> {2,8}" -f $name, $before[$name], $after[$name]
        if ($after[$name] -ne $want) { $bad += "$line (expected $want)"; Write-Host "$line   << expected $want" }
        elseif ($before[$name] -ne $after[$name]) { Write-Host $line }
    }
    foreach ($table in $Quest.Keys) { if ($after["going $table"] -ne 0) { $bad += "game.$table still holds $($after["going $table"]) quest rows" } }
    if ($bad.Count) { $bad | Write-Host; Fail 1 "DIFFERENCE: $($bad.Count) table(s) not as expected; scratch database $ScratchDb kept" }
    Write-Host "TRIAL OK: only the quest rows went ($(($Quest.Keys | Sort-Object | ForEach-Object { "$_ $($before["going $_"])" }) -join ', ')); every other game table is unchanged."
    Write-Host "Scratch database kept: drop it with   psql -d postgres -c 'DROP DATABASE `"$ScratchDb`"'"
    exit 0
} catch {
    Fail 2 "FAILED: $($_.Exception.Message)"
}
