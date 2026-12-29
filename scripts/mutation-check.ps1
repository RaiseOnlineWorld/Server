# Mutation checks of the anti-dupe and crash-safety guards (P9-427, P9-526; docs/phase-9/mutation-checks.md).
#
# For each mutation of the list: the guard's text is replaced in its file, the named test targets run, and
# the file is restored with `git checkout`. A mutation is "killed" when at least one test goes red, "survived"
# when every run is green (the guard has no test: a finding), "no build" when the mutant does not compile,
# and "stale" when the text to replace is not found exactly once (the list must follow the code).
#
# Usage (a test job of the queue, on phase-9-ahead; K383: tests run only there):
#   .\scripts\mutation-check.ps1 [-List docs\phase-9\mutation-checks.json] [-Only P9-427-M1,P9-526-C3]
#       [-From P9-427-M5] [-TimeoutMinutes 10]
# `-From` starts at that entry of the list (a rerun after a stop keeps the earlier verdicts). Each test run of a
# mutant has a wall-clock limit (`-TimeoutMinutes`, after its build, which has none): a run that does not end is
# stopped with its process tree and counts as "killed (hang)", since a test caught the mutant by never finishing.
# Runs that need the database read RO_TEST_DB_URL (missing: the run is red, R-TEST-2). A mutation of a
# `sqlx::query!` text builds against a database with the schema (SQLX_OFFLINE=false), since the offline data has no
# entry for the mutated text: the runner makes the scratch database `rizeonline_mutation_scratch` on the test
# database's server (sqlx-cli), migrates it with `ro-import migrate` before any mutant is written, and gives its URL
# to those builds alone (P9-550). It is never the development database: the test URL must name a test database.
#
# The report goes to tmp\mutation-check.md (a table to copy into the phase docs) and to the console. The exit
# code is the number of mutations that are not killed.
param(
    [string]$List = 'docs\phase-9\mutation-checks.json',
    [string[]]$Only = @(),
    [string]$From = '',
    [int]$TimeoutMinutes = 10
)
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$report = Join-Path $root 'tmp\mutation-check.md'
New-Item -ItemType Directory -Force (Join-Path $root 'tmp') | Out-Null
$entries = Get-Content -Raw -Encoding UTF8 $List | ConvertFrom-Json
if ($Only.Count -gt 0) { $entries = @($entries | Where-Object { $Only -contains $_.id }) }
if ($From) {
    $start = -1
    for ($i = 0; $i -lt $entries.Count; $i++) { if ($entries[$i].id -eq $From) { $start = $i; break } }
    if ($start -lt 0) { Write-Host "no mutation $From in the list"; exit 91 }
    $entries = @($entries | Select-Object -Skip $start)
}
if ($entries.Count -eq 0) { Write-Host 'no mutation selected'; exit 90 }

# The query macros build from the committed offline data (`.sqlx`), as every check of the queue does; a
# mutation of a query text alone builds against the live database (`sqlx_online`).
$env:SQLX_OFFLINE = 'true'
$scratchUrl = $null
if (@($entries | Where-Object { $_.sqlx_online }).Count -gt 0) {
    if (-not $env:RO_TEST_DB_URL -or $env:RO_TEST_DB_URL -notmatch '/[^/?]*test[^/?]*(\?|$)') {
        Write-Host 'a query-text mutant needs RO_TEST_DB_URL naming a test database'; exit 92
    }
    $scratchUrl = $env:RO_TEST_DB_URL -replace '/[^/?]+(\?|$)', '/rizeonline_mutation_scratch$1'
    Write-Host '=== the scratch database for the query-text mutants (rizeonline_mutation_scratch)'
    & sqlx database drop -y --database-url $scratchUrl 2>&1 | Out-Null
    & sqlx database create --database-url $scratchUrl 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) { Write-Host 'the scratch database cannot be made'; exit 93 }
    & cargo run -q -p ro-import -- migrate --db $scratchUrl
    if ($LASTEXITCODE -ne 0) { Write-Host 'the scratch database cannot be migrated'; exit 94 }
}
$lines = @('| Mutation | Guard | Verdict | Red tests |', '|---|---|---|---|')
$notKilled = 0
foreach ($m in $entries) {
    $path = Join-Path $root $m.file
    Write-Host "=== $($m.id): $($m.guard)"
    if (git status --porcelain -- $m.file) {
        Write-Host "--- $($m.file) has local changes: not touched"
        $lines += "| $($m.id) | $($m.guard) | stale (local changes) | |"
        $notKilled++
        continue
    }
    $text = [IO.File]::ReadAllText($path)
    $find = $m.find
    $replace = $m.replace
    if ($text.Contains("`r`n")) {
        $find = $find.Replace("`r`n", "`n").Replace("`n", "`r`n")
        $replace = $replace.Replace("`r`n", "`n").Replace("`n", "`r`n")
    }
    $first = $text.IndexOf($find, [StringComparison]::Ordinal)
    $again = if ($first -ge 0) { $text.IndexOf($find, $first + 1, [StringComparison]::Ordinal) } else { -1 }
    if ($first -lt 0 -or $again -ge 0) {
        Write-Host "--- the text to replace is not found exactly once in $($m.file)"
        $lines += "| $($m.id) | $($m.guard) | stale (text not found once) | |"
        $notKilled++
        continue
    }
    $mutant = $text.Substring(0, $first) + $replace + $text.Substring($first + $find.Length)
    [IO.File]::WriteAllText($path, $mutant, (New-Object Text.UTF8Encoding $false))
    $red = @()
    $hung = $false
    $built = $true
    $why = ''
    $ranTotal = 0
    $savedOffline = $env:SQLX_OFFLINE
    $savedUrl = $env:DATABASE_URL
    try {
        if ($m.sqlx_online) {
            $env:SQLX_OFFLINE = 'false'
            $env:DATABASE_URL = $scratchUrl
        }
        foreach ($run in $m.runs) {
            # `lib` names the crate's own unit tests.
            if ($run.test -eq 'lib') {
                $cargoArgs = @('test', '-p', $run.crate, '--lib')
            } else {
                $cargoArgs = @('test', '-p', $run.crate, '--test', $run.test)
            }
            # The build first, without a limit (a mutant of a large crate builds for minutes).
            Write-Host "--- cargo $($cargoArgs -join ' ') --no-run"
            $global:LASTEXITCODE = 0
            $buildOut = & cargo @($cargoArgs + @('--no-run')) 2>&1 | ForEach-Object { "$_" }
            if ($LASTEXITCODE -ne 0) {
                $why = 'the mutant or its test does not build'
                $built = $false
                Write-Host "--- $why"
                $buildOut | Select-Object -Last 30 | ForEach-Object { Write-Host $_ }
                break
            }
            if ($run.filter) { $cargoArgs += @('--', $run.filter) }
            Write-Host "--- cargo $($cargoArgs -join ' ') (limit $TimeoutMinutes min)"
            $log = Join-Path $root 'tmp\mutation-run.log'
            $err = Join-Path $root 'tmp\mutation-run.err'
            $quoted = $cargoArgs | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }
            $proc = Start-Process -FilePath 'cargo' -ArgumentList $quoted -NoNewWindow -PassThru `
                -RedirectStandardOutput $log -RedirectStandardError $err
            # Windows PowerShell gives a Start-Process object its ExitCode only if its handle was taken while it ran.
            $null = $proc.Handle
            if (-not $proc.WaitForExit($TimeoutMinutes * 60 * 1000)) {
                # The run hangs: stop it with every process it started; the mutant was caught.
                & taskkill /T /F /PID $proc.Id 2>&1 | Out-Null
                Write-Host "--- the run did not end within $TimeoutMinutes minutes: stopped"
                $hung = $true
                $red += "$($run.test) (hang)"
                $ranTotal += 1
                continue
            }
            $proc.WaitForExit()
            $code = $proc.ExitCode
            if ($null -eq $code) { Write-Host '--- the run gave no exit code'; $why = 'no exit code'; $built = $false; break }
            $out = @(Get-Content -Encoding UTF8 $log) + @(Get-Content -Encoding UTF8 $err)
            $failed = @($out | Select-String -Pattern '^test (\S+) \.\.\. FAILED' | ForEach-Object { $_.Matches[0].Groups[1].Value })
            # How many tests ran: the passed and failed of every `test result:` line.
            $count = 0
            foreach ($r in ($out | Select-String -Pattern '^test result: \w+\. (\d+) passed; (\d+) failed')) {
                $count += [int]$r.Matches[0].Groups[1].Value + [int]$r.Matches[0].Groups[2].Value
            }
            # A verdict needs the named tests to have run: no test run, a filter that matched no test, or a red
            # run without a failed test is no verdict (`no build`), never SURVIVED.
            if ($count -eq 0) {
                $why = if ($code -ne 0) { 'the mutant or its test does not build' } else { 'no test ran' }
            } elseif ($run.filter -and -not ($out | Select-String -SimpleMatch -Pattern $run.filter | Where-Object { $_.Line -match '^test \S+ \.\.\. (ok|FAILED)' })) {
                $why = "no test named $($run.filter) ran"
            } elseif ($code -ne 0 -and $failed.Count -eq 0) {
                $why = 'red without a failed test'
            }
            if ($why) {
                $built = $false
                Write-Host "--- $why"
                $out | Select-Object -Last 30 | ForEach-Object { Write-Host $_ }
                break
            }
            $ranTotal += $count
            $red += $failed | ForEach-Object { "$($run.test)::$_" }
        }
    } finally {
        $env:SQLX_OFFLINE = $savedOffline
        $env:DATABASE_URL = $savedUrl
        git checkout -- $m.file
    }
    if (-not $built) {
        $verdict = "no build ($why)"
        $notKilled++
    } elseif ($red.Count -gt 0) {
        $verdict = if ($hung) { 'killed (hang)' } else { 'killed' }
    } else {
        $verdict = 'SURVIVED'
        $notKilled++
    }
    Write-Host "--- $($m.id): $verdict $($red -join ', ')"
    $lines += "| $($m.id) | $($m.guard) | $verdict | $($red -join ', ') |"
}
$lines | Out-File -Encoding utf8 -FilePath $report
$lines | ForEach-Object { Write-Host $_ }
exit $notKilled
