# Regenerates the committed sqlx offline data (`.sqlx/`) of this checkout (decision K81).
# Run it in a worktree through the test queue (ruling P72), never as a parallel build of your own:
#   tq-submit.ps1 -Worktree <wt> -Name <task>-sqlx -Command "& '.\scripts\sqlx-prepare.ps1'"
# Then commit `.sqlx/`. Windows PowerShell 5.1; there is no Linux equivalent yet.
#
# Steps (docs/tools/ci.md "sqlx offline data"):
#   1. RO_TEST_DB_URL is read from the `.env` in the root of this checkout; a worktree has none (it is
#      git-ignored), so then the `.env` of the main checkout is used (the folder that holds git's common
#      directory). The URL is never printed; it reaches the tools only as DATABASE_URL inside this process.
#   2. Scratch databases `rizeonline_sqlx_prepare_<pid>` left behind by runs whose process is gone are
#      dropped (listed with psql; skipped with a warning when psql is not found). This run then creates
#      its own `rizeonline_sqlx_prepare_<pid>` on the same server.
#   3. The migrations are applied the way ro-db's `migrate_all` does it (crates/ro-db/src/migrate.rs, keep
#      the two in step): the schemas `content` and `game` are created, then migrations/content runs with
#      search_path `content` (tracking table content._sqlx_migrations) and migrations/game with search_path
#      `game`. sqlx-cli runs them with the same pinned sqlx migrator. ro-db itself cannot be used: building
#      it compiles its `query!` macros, which need exactly the offline data this script produces.
#   4. `cargo sqlx prepare --workspace -- --all-targets --all-features` against the scratch database.
#   5. The scratch database is dropped, also after a failure.
# Needs sqlx-cli 0.9.1 (`cargo install sqlx-cli --version =0.9.1 --locked --no-default-features
# --features postgres,rustls`).
$ErrorActionPreference = 'Continue' # native exit codes are checked explicitly

$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root
$Prefix = 'rizeonline_sqlx_prepare_'
$ScratchName = $Prefix + $PID

if (-not (Test-Path 'migrations\content') -or -not (Test-Path 'migrations\game')) {
    Write-Host "sqlx-prepare: migrations\content and migrations\game not found under $Root"
    exit 2
}

# 1. RO_TEST_DB_URL: this checkout's .env, else the main checkout's.
$envFile = Join-Path $Root '.env'
if (-not (Test-Path $envFile)) {
    $common = & git -C $Root rev-parse --path-format=absolute --git-common-dir
    if ($LASTEXITCODE -eq 0 -and $common) { $envFile = Join-Path (Split-Path -Parent $common.Trim()) '.env' }
}
if (-not (Test-Path $envFile)) {
    Write-Host 'sqlx-prepare: no .env in this checkout or in the main checkout'
    exit 2
}
$baseUrl = $null
foreach ($line in Get-Content $envFile) {
    if ($line -match '^\s*RO_TEST_DB_URL\s*=\s*(.*?)\s*$') { $baseUrl = $Matches[1].Trim('"', "'") }
}
if (-not $baseUrl) {
    Write-Host "sqlx-prepare: RO_TEST_DB_URL is not set in $envFile"
    exit 2
}
# scheme://[user[:password]@]host[:port][/database][?query]: only the database name is replaced.
$urlPattern = '^(?<scheme>[A-Za-z][A-Za-z0-9+.-]*://)(?:(?<user>[^:@/]*)(?::(?<password>[^@/]*))?@)?' +
    '(?<host>[^:/?#]+)(?::(?<port>\d+))?(?:/[^?#]*)?(?<query>\?[^#]*)?$'
if ($baseUrl -notmatch $urlPattern) {
    Write-Host 'sqlx-prepare: RO_TEST_DB_URL is not a postgres URL of the form scheme://user@host/database'
    exit 2
}
$url = @{}
foreach ($k in 'scheme', 'user', 'password', 'host', 'port', 'query') { $url[$k] = $Matches[$k] }
$authority = $baseUrl.Substring($url.scheme.Length).Split('/?#')[0]
function Get-DatabaseUrl([string]$Name) { return $url.scheme + $authority + '/' + $Name + $url.query }
$scratchUrl = Get-DatabaseUrl $ScratchName
function Get-SchemaUrl([string]$Schema) {
    # `options` is sent as the startup option `-c search_path=<schema>`.
    $separator = if ($url.query) { '&' } else { '?' }
    return $scratchUrl + $separator + 'options=-c%20search_path%3D' + $Schema
}

function Invoke-Cargo([string]$Step, [string[]]$CargoArgs) {
    Write-Host "==> sqlx-prepare: $Step"
    & cargo @CargoArgs
    if ($LASTEXITCODE -ne 0) { throw "$Step failed (exit code $LASTEXITCODE)" }
}

# 2. Scratch databases of runs that are gone. psql gets the connection only through PG* variables.
function Remove-StaleScratch {
    $psql = Get-Command psql -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
    if (-not $psql) {
        $psql = Get-ChildItem 'C:\Program Files\PostgreSQL\*\bin\psql.exe' -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $psql) {
        Write-Host 'sqlx-prepare: WARNING psql not found, stale scratch databases are not swept'
        return
    }
    $saved = @{}
    foreach ($k in 'PGHOST', 'PGPORT', 'PGUSER', 'PGPASSWORD', 'PGDATABASE') { $saved[$k] = [Environment]::GetEnvironmentVariable($k) }
    try {
        $env:PGHOST = $url.host
        $env:PGPORT = if ($url.port) { $url.port } else { '5432' }
        $env:PGUSER = [System.Uri]::UnescapeDataString([string]$url.user)
        $env:PGPASSWORD = [System.Uri]::UnescapeDataString([string]$url.password)
        $env:PGDATABASE = 'postgres'
        $names = & $psql -X -A -t -c "SELECT datname FROM pg_database WHERE datname LIKE 'rizeonline\_sqlx\_prepare\_%'"
        if ($LASTEXITCODE -ne 0) {
            Write-Host "sqlx-prepare: WARNING listing scratch databases failed (exit code $LASTEXITCODE), not swept"
            return
        }
    }
    finally {
        foreach ($k in $saved.Keys) { [Environment]::SetEnvironmentVariable($k, $saved[$k]) }
    }
    foreach ($name in @($names | ForEach-Object { "$_".Trim() } | Where-Object { $_ })) {
        if ($name -notmatch '^rizeonline_sqlx_prepare_(\d+)$') { continue }
        if (Get-Process -Id ([int]$Matches[1]) -ErrorAction SilentlyContinue) { continue } # still running
        $env:DATABASE_URL = Get-DatabaseUrl $name
        Write-Host "==> sqlx-prepare: drop stale scratch database $name"
        & cargo sqlx database drop -y --force --no-dotenv
        if ($LASTEXITCODE -ne 0) { Write-Host "sqlx-prepare: WARNING could not drop $name" }
    }
}

$savedEnv = @{ DATABASE_URL = $env:DATABASE_URL; SQLX_OFFLINE = $env:SQLX_OFFLINE }
$bootstrap = Join-Path ([System.IO.Path]::GetTempPath()) ('sqlx-prepare-' + [System.Guid]::NewGuid().ToString('N'))
$code = 1
try {
    $env:SQLX_OFFLINE = 'false'
    Remove-StaleScratch

    $env:DATABASE_URL = $scratchUrl
    Invoke-Cargo "create the scratch database $ScratchName" @('sqlx', 'database', 'create', '--no-dotenv')

    # 3. The two schemas, as migrate_all creates them before it runs the migrators (tracked in public).
    New-Item -ItemType Directory -Force $bootstrap | Out-Null
    Set-Content -Encoding ascii (Join-Path $bootstrap '1_schemas.sql') `
        "CREATE SCHEMA IF NOT EXISTS content;`nCREATE SCHEMA IF NOT EXISTS game;`n"
    Invoke-Cargo 'create the schemas content and game' @('sqlx', 'migrate', 'run', '--no-dotenv', '--source', $bootstrap)
    foreach ($schema in @('content', 'game')) {
        $env:DATABASE_URL = Get-SchemaUrl $schema
        Invoke-Cargo "apply migrations\$schema" @('sqlx', 'migrate', 'run', '--no-dotenv', '--source', "migrations\$schema")
    }

    # 4. The offline data.
    $env:DATABASE_URL = $scratchUrl
    Invoke-Cargo 'prepare the offline data' @('sqlx', 'prepare', '--workspace', '--no-dotenv', '--', '--all-targets', '--all-features')
    $code = 0
}
catch {
    Write-Host "sqlx-prepare FAILED: $($_.Exception.Message)"
    $code = 1
}
finally {
    # 5. Drop this run's scratch database.
    $env:DATABASE_URL = $scratchUrl
    $env:SQLX_OFFLINE = 'false'
    Write-Host "==> sqlx-prepare: drop the scratch database $ScratchName"
    & cargo sqlx database drop -y --force --no-dotenv
    if ($LASTEXITCODE -ne 0) {
        Write-Host "sqlx-prepare: could not drop $ScratchName (exit code $LASTEXITCODE)"
        if ($code -eq 0) { $code = 1 }
    }
    Remove-Item -Recurse -Force $bootstrap -ErrorAction SilentlyContinue
    $env:DATABASE_URL = $savedEnv.DATABASE_URL
    $env:SQLX_OFFLINE = $savedEnv.SQLX_OFFLINE
}
if ($code -eq 0) { Write-Host 'sqlx-prepare OK: commit .sqlx/' }
exit $code
