# Moves the local server and its database to another client build (Phase 5 Task 1c, K248, K242 (1), K261).
# Procedure and going back: docs/tools/switch-build.md. Windows, PowerShell 5.1. Run from anywhere.
#
#   scripts\switch-build.ps1 -Build 2026-12-17 -Release <folder with ro-server.exe and ro-import.exe of that build>
#                            [-ContentIsOf 2026-12-04] [-WithoutListChances]
#   scripts\switch-build.ps1 -Back -Build 2026-12-04 -Release <folder of that build> -Restore <dump made by a switch>
#
# Forward, in this order (each step stops the script when it fails):
#   1 checks: no ro-server runs, the release folder, the snapshot files against their manifest, no migration of the
#     build left outside migrations/content, the list chances of the build merged
#   2 backup of the database (pg_dump, custom format), checked to hold game.character
#   3 the migrations of the release: `ro-import import` of the build the content is of (-ContentIsOf when its mark was
#     moved ahead without an import, K261); reset.py needs the new schema
#   4 quest reset: tools/quest-reset/reset.py (it asks for the build once more; before the import, K242 (1))
#   5 the setting: a copy of config/development.toml with client_build (and the quest scripts of the build)
#   6 import of the build (migrations first), level-spawner, copy-drops --overwrite, the list chances of the build
#     run again on the new lists, then the chances compared with the build's chance file
#   7 start, and wait for "boot complete"
# Going back (-Back): backup of the present state, then the dump of the switch restored into a database made
# again, the setting of the older build, start. The progress made since the switch is in the first backup only.
#
# The database address (with its password) comes from .env and goes only into the environment of the programs.
param(
    [Parameter(Mandatory)][string]$Build,
    [Parameter(Mandatory)][string]$Release,
    [string]$ContentIsOf = '',
    [switch]$WithoutListChances,
    [switch]$Back,
    [string]$Restore = '',
    [string]$PgBin = '',
    [string]$Python = 'python'
)
$ErrorActionPreference = 'Stop'
$Root = Split-Path $PSScriptRoot -Parent
$BackupDir = 'C:\rizeonline-private\db-backups'
# The migration of each build that measures drop chances on its own lists: it runs before the import, on the lists
# of the older build, so it is run again once the new lists are in (data/official-values/README.md).
$ListChances = @{
    '2026-12-17' = 'migrations\content\9004_measured_list_chances.sql'
    # 17.0.1 has the lists of 17.0.0 (but for monster 70037, which no chance names)
    '2026-12-23' = 'migrations\content\9004_measured_list_chances.sql'
}
# The chance file ro-import copy-drops reads for each build (tools/ro-import/src/drops/official.rs).
$ChanceFile = @{
    '2026-12-04' = 'data\official-values\drop-chances.csv'
    '2026-12-17' = 'data\official-values\build-2026-12-17\drop-chances.csv'
    '2026-12-23' = 'data\official-values\build-2026-12-17\drop-chances.csv'
}
# The quest scripts of each build (docs/phase-5/quests-17-diff.md section 6, step 5).
$QuestScripts = @{
    '2026-12-04' = 'scripts/lua/quests'
    '2026-12-17' = 'scripts/lua/quests-2026-12-17'
    '2026-12-23' = 'scripts/lua/quests-2026-12-23'
}

function Step([string]$Text) { Write-Host "== $Text" }
if ($Build -notmatch '^\d{4}-\d{2}-\d{2}$') { throw "-Build $Build is no client build" }
if ($ContentIsOf -and $ContentIsOf -notmatch '^\d{4}-\d{2}-\d{2}$') { throw "-ContentIsOf $ContentIsOf is no client build" }
if (-not $QuestScripts.ContainsKey($Build) -or -not $ChanceFile.ContainsKey($Build)) { throw "this script knows no build $Build" }
if (-not $PgBin) {
    $PgBin = Get-ChildItem 'C:\Program Files\PostgreSQL' -Directory -ErrorAction SilentlyContinue |
        Sort-Object { [int]($_.Name -replace '\D', '') } -Descending | Select-Object -First 1 |
        ForEach-Object { Join-Path $_.FullName 'bin' }
}
foreach ($tool in 'psql', 'pg_dump', 'pg_restore') {
    if (-not (Test-Path (Join-Path $PgBin "$tool.exe"))) { throw "$tool.exe not in '$PgBin' (name it with -PgBin)" }
}
$Release = (Resolve-Path $Release).Path
foreach ($exe in 'ro-server.exe', 'ro-import.exe') {
    if (-not (Test-Path (Join-Path $Release $exe))) { throw "no $exe in $Release (build it with scripts\release-for-build.ps1 -Build $Build)" }
}
if (Get-Process ro-server -ErrorAction SilentlyContinue) { throw 'a ro-server runs: stop it first (admin shutdown), so that every player is saved' }

# The address from .env, in variables only.
$line = Get-Content (Join-Path $Root '.env') -ErrorAction SilentlyContinue | Where-Object { $_ -match '^\s*RO_DB_URL\s*=' } | Select-Object -Last 1
if (-not $line) { throw 'RO_DB_URL is not in .env' }
$DbUrl = ($line -replace '^\s*RO_DB_URL\s*=\s*', '').Trim().Trim('"', "'")
$u = [UriBuilder]$DbUrl
$Db = $u.Path.TrimStart('/')
if (-not $Db) { throw 'RO_DB_URL names no database' }
$PgArgs = @('-h', $u.Host, '-p', "$(if ($u.Port -gt 0) { $u.Port } else { 5432 })", '-U', [Uri]::UnescapeDataString($u.UserName))
$PgPassword = [Uri]::UnescapeDataString($u.Password)

function Invoke-Tool([string]$Exe, [string[]]$Arguments, [int[]]$Ok = @(0), [hashtable]$Env = @{}) {
    $vars = @{ PGPASSWORD = $PgPassword; RO_DB_URL = $DbUrl } + $Env
    $old = @{}
    foreach ($k in $vars.Keys) { $old[$k] = [Environment]::GetEnvironmentVariable($k); [Environment]::SetEnvironmentVariable($k, $vars[$k]) }
    $pref = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    try {
        Push-Location $Root
        $out = & $Exe @Arguments 2>&1 | ForEach-Object { "$_" }
        $code = $LASTEXITCODE
    } finally {
        Pop-Location
        $ErrorActionPreference = $pref
        foreach ($k in $old.Keys) { [Environment]::SetEnvironmentVariable($k, $old[$k]) }
    }
    $script:LastCode = $code
    if ($Ok -notcontains $code) { $out | Select-Object -Last 30 | ForEach-Object { "    $_" } | Write-Host; throw "$(Split-Path $Exe -Leaf) ended with $code" }
    return $out
}
function Invoke-Sql([string]$Database, [string]$Sql) {
    $f = Join-Path $env:TEMP "switch-build-$PID.sql"
    [IO.File]::WriteAllText($f, $Sql)
    try { Invoke-Tool (Join-Path $PgBin 'psql.exe') ($PgArgs + @('-d', $Database, '-X', '-A', '-t', '-q', '-v', 'ON_ERROR_STOP=1', '-f', $f)) }
    finally { Remove-Item $f -Force -ErrorAction SilentlyContinue }
}
function Save-Backup([string]$Why) {
    New-Item -ItemType Directory -Force $BackupDir | Out-Null
    $dump = Join-Path $BackupDir "$Db-$(Get-Date -Format 'yyyy-MM-dd-HHmm')-$Why.dump"
    Invoke-Tool (Join-Path $PgBin 'pg_dump.exe') ($PgArgs + @('-d', $Db, '-Fc', '-f', $dump)) | Out-Null
    $toc = Invoke-Tool (Join-Path $PgBin 'pg_restore.exe') @('-l', $dump)
    if (-not ($toc -match 'TABLE DATA game character')) { throw "the backup $dump holds no game.character data" }
    Write-Host "    $dump, $([math]::Round((Get-Item $dump).Length / 1MB, 1)) MB"
    return $dump
}
# The configuration the server starts with: config/development.toml with the build's setting.
function Write-Config {
    $cfg = [IO.File]::ReadAllText((Join-Path $Root 'config\development.toml')).Replace("`r`n", "`n")
    $cfg = [regex]::Replace($cfg, '(?m)^client_build = "[^"]*"', "client_build = `"$Build`"")
    $cfg = [regex]::Replace($cfg, '(?m)^quest_scripts_dir = "[^"]*"', "quest_scripts_dir = `"$($QuestScripts[$Build])`"")
    if ($cfg -notmatch "(?m)^client_build = `"$Build`"") { throw 'config\development.toml has no client_build line' }
    if (-not (Test-Path (Join-Path $Root $QuestScripts[$Build]))) { throw "no quest scripts at $($QuestScripts[$Build])" }
    $file = Join-Path $Release "development-$Build.toml"
    [IO.File]::WriteAllText($file, $cfg, (New-Object Text.UTF8Encoding $false))
    Write-Host "    $file (client_build $Build, quest scripts $($QuestScripts[$Build]))"
    return $file
}
function Start-Server([string]$Config) {
    $logs = Join-Path $Root 'logs'
    New-Item -ItemType Directory -Force $logs | Out-Null
    $console = Join-Path $logs "console-$(Get-Date -Format 'yyyyMMdd-HHmm')-$Build.log"
    $old = $env:RO_DB_URL
    try {
        $env:RO_DB_URL = $DbUrl
        $p = Start-Process -FilePath (Join-Path $Release 'ro-server.exe') -ArgumentList '--config', "`"$Config`"" -WorkingDirectory $Root `
            -WindowStyle Hidden -PassThru -RedirectStandardOutput $console -RedirectStandardError "$console.err"
    } finally { $env:RO_DB_URL = $old }
    $null = $p.Handle
    foreach ($i in 1..300) {
        Start-Sleep -Milliseconds 1000
        if ($p.HasExited) { Get-Content "$console.err" -Tail 20 -ErrorAction SilentlyContinue; throw "the server ended at its start (exit $($p.ExitCode)); console $console" }
        if (Select-String -Path $console -SimpleMatch 'boot complete' -Quiet -ErrorAction SilentlyContinue) {
            Write-Host "RUNNING: pid $($p.Id), build $Build, database $Db; console $console"
            return
        }
    }
    throw "no 'boot complete' after 5 minutes; pid $($p.Id) still runs, see $console"
}

if ($Back) {
    if (-not $Restore -or -not (Test-Path $Restore)) { throw '-Back needs -Restore <the dump the switch made>' }
    Step "going back to ${Build}: 1/4 backup of the present state"
    $now = Save-Backup "before-back-to-$Build"
    Step "2/4 restore $Restore into $Db, made again (everything since that dump is only in $now)"
    $typed = Read-Host "Type the database name to drop and restore it ($Db)"
    if ($typed -ne $Db) { throw 'not confirmed; nothing was changed' }
    Invoke-Sql 'postgres' "DROP DATABASE `"$Db`";" | Out-Null
    Invoke-Sql 'postgres' "CREATE DATABASE `"$Db`";" | Out-Null
    $restored = Invoke-Tool (Join-Path $PgBin 'pg_restore.exe') ($PgArgs + @('-d', $Db, '--no-owner', $Restore)) @(0, 1)
    if ($script:LastCode -ne 0) { Write-Host '    pg_restore went past errors:'; $restored | Select-Object -Last 8 | ForEach-Object { "      $_" } | Write-Host }
    $mark = Invoke-Sql $Db 'SELECT client_build FROM content.build_info WHERE id = 1;' | Select-Object -First 1
    Write-Host "    content mark of the restored database: $mark"
    Step '3/4 the setting'
    $config = Write-Config
    Step '4/4 start'
    Start-Server $config
    exit 0
}

Step "switch to ${Build}: 1/7 checks"
$left = @(Get-ChildItem (Join-Path $Root "migrations\build-$Build") -Recurse -Filter '*.sql' -ErrorAction SilentlyContinue)
if ($left.Count) { throw "migrations of the build are not in migrations\content yet: $($left.Name -join ', ') (git mv them with the switch)" }
if ($ListChances.ContainsKey($Build) -and -not (Test-Path (Join-Path $Root $ListChances[$Build]))) {
    if (-not $WithoutListChances) { throw "$($ListChances[$Build]) is missing (branch phase-4/drop-rates-17 not merged?): the hand-set chances of moved slots would stay on the old slot numbers. -WithoutListChances goes on without it" }
    Write-Host "    WITHOUT $($ListChances[$Build]): moved chances are listed by the comparison of step 6"
}
$snap = Join-Path $Root "data\builds\$Build"
$path = ''; $files = @()
foreach ($l in Get-Content (Join-Path $snap 'manifest.toml')) {
    if ($l -match '^path = "(.+)"$') { $path = $Matches[1] }
    elseif ($l -match '^sha256 = "([0-9a-f]{64})"$') { $files += , @($path, $Matches[1]) }
}
if ($files.Count -lt 80) { throw "only $($files.Count) files in the manifest of $Build" }
foreach ($f in $files) {
    $file = Join-Path $snap $f[0]
    if (-not (Test-Path -LiteralPath $file)) { throw "snapshot file missing: $($f[0])" }
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $f[1]) { throw "snapshot file differs from its manifest: $($f[0])" }
}
Write-Host "    $($files.Count) snapshot files; release $Release"

Step '2/7 backup'
$dump = Save-Backup "before-$Build"

Step '3/7 migrations of this release, on the content the database holds'
# reset.py needs the schema of this release (game.quest_progress.owed_experience, game 0220), so the migrations run
# before it: `ro-import import` of the build the content is of. It also puts back a mark moved ahead without an
# import (K261). The new build's content comes only after the reset (docs/phase-5/quests-17-diff.md section 6).
$mark = Invoke-Sql $Db 'SELECT client_build FROM content.build_info WHERE id = 1;' | Select-Object -First 1
$from = $mark
if ($mark -eq $Build) {
    if (-not $ContentIsOf) { throw "the content is marked $Build already. If the mark was moved ahead without an import (K261: content of 2026-12-04 marked 2026-12-17), name the build the content is of with -ContentIsOf" }
    $from = $ContentIsOf
}
if (-not (Test-Path (Join-Path $Root "data\builds\$from\manifest.toml"))) { throw "no snapshot of $from in data\builds" }
$import = Join-Path $Release 'ro-import.exe'
Invoke-Tool $import @('import', '--build', $from) | Select-Object -Last 3 | ForEach-Object { "    $_" } | Write-Host
$mark = Invoke-Sql $Db 'SELECT client_build FROM content.build_info WHERE id = 1;' | Select-Object -First 1
if ($mark -ne $from) { throw "the content mark is $mark after the import of $from" }
Write-Host "    content of $from again, with the migrations of this release"

Step "4/7 quest reset (K242 (1)): type the build when asked"
$reset = Join-Path $Root 'tools\quest-reset\reset.py'
$pref = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
$old = $env:RO_DB_URL
try { $env:RO_DB_URL = $DbUrl; & $Python -I $reset --build $Build --backup $dump --pg-bin $PgBin; $code = $LASTEXITCODE }
finally { $env:RO_DB_URL = $old; $ErrorActionPreference = $pref }
if ($code -ne 0) { throw "reset.py ended with $code; nothing was imported. The backup: $dump" }

Step '5/7 the setting'
$config = Write-Config

Step "6/7 import of $Build"
Invoke-Tool $import @('import', '--build', $Build) | Select-Object -Last 5 | ForEach-Object { "    $_" } | Write-Host
$logDir = Join-Path $Root 'logs'
New-Item -ItemType Directory -Force $logDir | Out-Null
foreach ($run in @(@('level-spawner', '--build', $Build), @('copy-drops', '--overwrite'))) {
    $log = Join-Path $logDir "switch-$Build-$($run[0]).log"
    # exit 1 = rows listed (differences left as they are); 2 = an error
    Invoke-Tool $import $run @(0, 1) | Set-Content -Encoding utf8 $log
    Write-Host "    ro-import $($run -join ' '): exit $($script:LastCode), report $log"
}
if ($ListChances.ContainsKey($Build) -and (Test-Path (Join-Path $Root $ListChances[$Build]))) {
    $sql = [IO.File]::ReadAllText((Join-Path $Root $ListChances[$Build]))
    Invoke-Sql $Db "BEGIN;`n$sql`nCOMMIT;" | Out-Null
    Write-Host "    $($ListChances[$Build]) run again on the lists of $Build"
}
# The chance of every slot against the build's chance file: a fresh copy would hold these (data/official-values).
$rows = Import-Csv (Join-Path $Root $ChanceFile[$Build])
$values = ($rows | ForEach-Object {
    $item = if ($_.item_id) { $_.item_id } else { 'NULL' }
    $group = if ($_.drop_group_id) { $_.drop_group_id } else { 'NULL' }
    "($($_.drop_table_id), $($_.slot_number), $item, $group, $($_.chance))"
}) -join ",`n"
$differ = Invoke-Sql $Db @"
WITH f (drop_table_id, slot_number, item_id, drop_group_id, chance) AS (VALUES $values)
SELECT s.drop_table_id || ' slot ' || s.slot_number || ': ' || coalesce(s.drop_rate::text, 'NULL') || ', the file ' || coalesce(f.chance, 0)
FROM content.monster_drop_slot AS s
LEFT JOIN f ON f.drop_table_id = s.drop_table_id AND f.slot_number = s.slot_number
    AND f.item_id IS NOT DISTINCT FROM s.item_id AND f.drop_group_id IS NOT DISTINCT FROM s.drop_group_id
WHERE s.drop_rate IS DISTINCT FROM coalesce(f.chance, 0)
ORDER BY s.drop_table_id, s.slot_number;
"@
$chanceLog = Join-Path $logDir "switch-$Build-chances.log"
$differ | Set-Content -Encoding utf8 $chanceLog
Write-Host "    slots whose chance is not the one of $($ChanceFile[$Build]): $(@($differ).Count) (an operator's value, or moved; list $chanceLog)"
$mark = Invoke-Sql $Db 'SELECT client_build FROM content.build_info WHERE id = 1;' | Select-Object -First 1
if ($mark -ne $Build) { throw "the content mark is $mark after the import, not $Build" }

Step '7/7 start'
Start-Server $config
Write-Host "Back: scripts\switch-build.ps1 -Back -Build $from -Release <a release of $from> -Restore $dump"
