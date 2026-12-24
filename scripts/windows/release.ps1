#Requires -Version 7
<#
A release of the Windows version, start to end (docs/windows/release.md). The same `build` runs in .github/workflows/windows.yml.

  release.ps1 build   -Version X.Y.Z   Builds everything, runs every test, checks both packages, and looks for private paths and keys.
  release.ps1 test    -Version X.Y.Z   On a computer with the version before: opens a program, starts the setup program that will be published, waits
                                       for the person to install, then types into that same program and into new ones and compares the user's data.
                                       With -Resume: only the typing, after an installation that passed and a run that was interrupted.
  release.ps1 restart -Version X.Y.Z   The same on new programs, after a restart.
  release.ps1 publish -Version X.Y.Z   Publishes exactly the files that were tested, and checks the public download. Only with -Confirmed.

Everything is below -Out (default build\release, not tracked). state-X.Y.Z.json there records what passed for which files; each step refuses to run
when the one before it has not passed for the same files. results.tsv there keeps every result of every run.

Exit code 0: passed. 1: something failed. 3: interrupted, so there is no result: another window came to the front, somebody used the keyboard, or the
computer was not fit for the test. An interrupted step has not passed; nothing is tried again by itself.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory, Position = 0)][ValidateSet('build', 'test', 'restart', 'publish')][string]$Step,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [string]$Out,
    [switch]$NoPgo,
    [switch]$SkipRestart,
    [switch]$Resume,
    [switch]$Confirmed
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$Repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Out = if ($Out) { [IO.Path]::GetFullPath($Out, (Get-Location).Path) } else { Join-Path $Repo 'build\release' }
$Logs = Join-Path $Out "logs-$Version"
$StateFile = Join-Path $Out "state-$Version.json"
$Setup = Join-Path $Out "autokey-$Version-x64-setup.exe"
$Msi = Join-Path $Out "autokey-$Version-x64.msi"
$Installed = Join-Path $env:ProgramFiles 'autokey'
$Programs = 'shanjie-host.exe', 'shanjie_tip.dll', 'shanjie_tip32.dll', 'shanjie-settings.exe', 'shanjie-maintain.exe'
$GitHub = '1cscar/autokey'
New-Item -ItemType Directory -Force $Out, $Logs | Out-Null
Set-Location $Repo
$script:Bad = 0
$script:Open = $null # the test program that is open across an installation; it ends with the step

function Record([string]$Result, [string]$Text) { "$((Get-Date).ToString('s'))`t$Version`t$Step`t$Result`t$($Text -replace '[\t\r\n]+', ' ')" | Add-Content (Join-Path $Out 'results.tsv') -Encoding utf8 }
function Say([bool]$Ok, [string]$Text) { if (-not $Ok) { $script:Bad++ }; Record ($Ok ? 'ok' : 'FAIL') $Text; Write-Host ('{0}  {1}' -f ($Ok ? 'ok  ' : 'FAIL'), $Text) -ForegroundColor ($Ok ? 'Green' : 'Red') }
function Sha([string]$Path) { (Get-FileHash -LiteralPath $Path).Hash.ToLowerInvariant() }
# Ends the step without a result. What failed before it stays failed.
function Interrupt([string]$Why, [string]$Do) {
    Record 'INTERRUPTED' $Why
    Write-Host "INTERRUPTED  $Why" -ForegroundColor Yellow
    if ($script:Bad) { Finish '' }
    $script:Open | Stop-Process -ErrorAction SilentlyContinue
    Write-Host "`n$Step ${Version}: interrupted, no result. $Do" -ForegroundColor Yellow; exit 3
}
function State { if (Test-Path $StateFile) { Get-Content $StateFile -Raw | ConvertFrom-Json -AsHashtable } else { @{} } }
function Save([hashtable]$S) { $S | ConvertTo-Json | Set-Content $StateFile -Encoding utf8 }
function Finish([string]$Passed) {
    if ($script:Bad) { $script:Open | Stop-Process -ErrorAction SilentlyContinue; Write-Host "`n$Step ${Version}: $($script:Bad) failed. Logs: $Logs" -ForegroundColor Red; exit 1 }
    Write-Host "`n$Step ${Version}: passed. $Passed" -ForegroundColor Green
}
# The files must be the ones the earlier step passed for.
function Need([string]$Before) {
    $s = State
    if (-not $s[$Before]) { throw "'$Before' has not passed for $Version" }
    if ($s.setup -ne (Sha $Setup) -or $s.msi -ne (Sha $Msi)) { throw 'the packages are not the ones that were built and checked' }
    $s
}

# Runs programs side by side, each with its output in a log; the exit codes by name.
function Together([System.Collections.Specialized.OrderedDictionary]$Work) {
    $run = [ordered]@{}
    foreach ($n in $Work.Keys) {
        $exe, $rest = $Work[$n]
        # The packages and their checks carry the version; the tests are of 0.0.0, as on any developer's computer.
        $run[$n] = Start-Process $exe -ArgumentList $rest -Environment @{ SHANJIE_VERSION = ($exe -eq 'cargo' ? $null : $Version) } -WorkingDirectory $Repo -NoNewWindow -PassThru -RedirectStandardOutput "$Logs\$n.log" -RedirectStandardError "$Logs\$n.err.log"
        $null = $run[$n].Handle
    }
    foreach ($n in $run.Keys) {
        $run[$n].WaitForExit()
        $tests = @(Select-String -Path "$Logs\$n.log" -Pattern 'test result: ok\. (\d+) passed' -AllMatches | ForEach-Object { $_.Matches } | ForEach-Object { [int]$_.Groups[1].Value })
        Say ($run[$n].ExitCode -eq 0) ("$n" + ($tests ? " ($(($tests | Measure-Object -Sum).Sum) tests)" : ''))
        if ($run[$n].ExitCode) { Get-Content "$Logs\$n.log", "$Logs\$n.err.log" | Select-String '^error|FAILED|panicked|FAIL |check failed' | Select-Object -First 15 | ForEach-Object { Write-Host "      $_" } }
    }
}

function Step-Build {
    if (-not $env:WIX) { throw 'WIX must name the WiX Toolset 3.14 folder' }
    Remove-Item $StateFile, $Setup, $Msi -ErrorAction SilentlyContinue
    $dirty = @(git status --porcelain)
    $crates = '-p shanjie-win-proto -p shanjie-tip -p shanjie-settings -p shanjie-host'
    $ids = '--features shanjie-win-proto/release-ids,shanjie-tip/release-ids,shanjie-settings/release-ids,shanjie-host/release-ids'
    $rel = Join-Path $Repo 'target\rel-ids'; $small = Join-Path $Repo 'target\ca'
    $harness = 'build --release --locked --manifest-path tools\tsf-harness\Cargo.toml'
    $pwsh = (Get-Process -Id $PID).Path
    Write-Host '== build'
    $tests = [ordered]@{
        'compile-tests'         = 'cargo', "test --release --locked --no-run $crates"
        'compile-tests-release' = 'cargo', "test --release --locked --no-run --target-dir `"$rel`" $ids $crates"
        'harness-64'            = 'cargo', $harness
        'harness-32'            = 'cargo', "$harness --target i686-pc-windows-msvc --target-dir tools\tsf-harness\target\x86"
    }
    Together $tests
    $pgo = $NoPgo ? '' : '-Pgo'
    Together ([ordered]@{ 'programs' = $pwsh, "-NoProfile -File scripts\windows\build-msi.ps1 binaries -Out `"$Out`" $pgo" })
    Together ([ordered]@{ 'msi' = $pwsh, "-NoProfile -File scripts\windows\build-msi.ps1 msi -Bin `"$Out\bin`" -Out `"$Msi`"" })
    if ($script:Bad) { Finish '' }
    Together ([ordered]@{ 'setup' = $pwsh, "-NoProfile -File scripts\windows\build-msi.ps1 setup -Msi `"$Msi`" -Out `"$Setup`" -CargoTargetDir `"$Out\cargo-setup`"" })
    if ($script:Bad) { Finish '' }

    Write-Host '== test and check'
    $checks = [ordered]@{
        'check-msi'   = $pwsh, "-NoProfile -File scripts\windows\check-msi.ps1 -Msi `"$Msi`" -Work `"$Out\check-msi`""
        'check-setup' = $pwsh, "-NoProfile -File scripts\windows\check-setup.ps1 -Setup `"$Setup`" -Msi `"$Msi`" -ExpectedVersion $Version -Work `"$Out\check-setup`""
    }
    $checks['tests'] = 'cargo', "test --release --locked --no-fail-fast $crates"
    $checks['tests-release'] = 'cargo', "test --release --locked --no-fail-fast --target-dir `"$rel`" $ids $crates"
    $checks['tests-installer'] = 'cargo', "test --release --locked --target-dir `"$small`" -p shanjie-installer-ca -p shanjie-setup-ui"
    Together $checks

    Write-Host '== private data'
    # This computer's paths in the programs; names, mail addresses and keys in what is committed since the last Windows release.
    foreach ($f in @($Programs | ForEach-Object { "$Out\bin\$_" }) + $Setup) {
        $raw = [IO.File]::ReadAllBytes($f); $hit = $false
        foreach ($text in [Text.Encoding]::Latin1.GetString($raw), [Text.Encoding]::Unicode.GetString($raw)) {
            foreach ($p in $env:USERPROFILE, $Repo) { foreach ($q in $p, $p.Replace('\', '/')) { if ($text.Contains($q, 'OrdinalIgnoreCase')) { $hit = $true } } }
        }
        Say (-not $hit) "no path of this computer in $(Split-Path -Leaf $f)"
    }
    $last = git tag --list 'win-*' --sort=-v:refname | Where-Object { $_ -ne "win-$Version" } | Select-Object -First 1
    if ($last) {
        $names = @([regex]::Escape($env:USERNAME), '[A-Za-z0-9._%+-]+@(gmail|outlook|hotmail|icloud|yahoo)\.', 'ghp_[A-Za-z0-9]{20}', 'github_pat_', 'PRIVATE KEY-----', 'sk-ant-')
        $added = git log -p --no-color "$last..HEAD" -- . ':!scripts/windows/release.ps1' | Where-Object { $_.StartsWith('+') }
        Say (-not ($added | Select-String -Pattern $names)) "no private name, address or key in the commits since $last"
        $who = @(git log --format='%ae%n%ce' "$last..HEAD" | Sort-Object -Unique)
        Say (-not ($who | Where-Object { $_ -notmatch '@localhost$|noreply' })) "neutral authors since $last"
    }
    if (-not $script:Bad) { Save @{ version = $Version; commit = (git rev-parse HEAD); clean = ($dirty.Count -eq 0); setup = (Sha $Setup); msi = (Sha $Msi); build = $true } }
    Finish "$(Split-Path -Leaf $Setup)  $(Sha $Setup)"
}

# ---- on the computer ----

$Apps = Join-Path $Out 'apps'
$AppsExe = Join-Path $Apps 'apps-harness.exe'

$script:Again = 'Do what it says and run the same command again.'
# What would spoil a run is looked for before it: the lock screen, another test program, somebody at the keyboard, a busy processor.
function Ready([int]$Except = 0) {
    $r = @(& $AppsExe '--environment' "--except=$Except" 2>&1 | ForEach-Object { "$_" })
    $no = @($r -match '^NOT READY' -replace '^NOT READY\s+')
    if ($no) { Interrupt ($no -join '; ') $script:Again }
    if (-not ($r -match '^ENVIRONMENT ready')) { Say $false "the environment check ran ($($r -join ' '))"; Finish '' }
}
# Once. A failure stays one; an interrupted run is neither passed nor failed and ends the step.
function Type-Test([string]$Name, [string]$Exe, [string[]]$Arguments) {
    $r = @(& $Exe @Arguments 2>&1 | ForEach-Object { "$_" })
    $r | Set-Content "$Logs\$(Get-Date -Format 'MMdd-HHmmss')-$($Name -replace '\W', '-').log" -Encoding utf8  # one file a run: a failure is not written over
    $end = $r | Select-String 'checks=(\d+) failed=(\d+) interrupted=(\d)' | Select-Object -Last 1
    $n, $failed, $cut = $end ? @($end.Matches[0].Groups[1..3] | ForEach-Object { [int]$_.Value }) : @(0, 0, 0)
    if (-not $cut -or $failed) { Say ($n -gt 0 -and $failed -eq 0) "$Name ($n checks)" }
    $r | Select-String '^FAIL' | ForEach-Object { Write-Host "      $_"; Record 'detail' "$_" }
    if ($cut) { Interrupt "${Name}: $(@($r -match '^INTERRUPTED' -replace '^INTERRUPTED\s+')[0]) (after $n checks)" $script:Again }
}

# A record of the learning file is its text fields; its counts change with use and its lines are merged now and then.
function Records([string]$File) { if (Test-Path $File) { Get-Content $File -Encoding utf8 | Select-Object -Skip 1 | ForEach-Object { ($_ -split "`t" | Where-Object { $_ -notmatch '^\d+(\.\d+)?$' }) -join "`t" } | Sort-Object -Unique } }
$Data = Join-Path $env:LOCALAPPDATA 'autokey\learning\learning.tsv'
$Backup = Join-Path $Out "backup-$Version"
function Settings-Text([string]$To) { reg export 'HKCU\Software\autokey' $To /y | Out-Null; Get-Content $To | Where-Object { $_ -notmatch '^"UpdateLastCheck"|^"UpdateStatus"|^"UpdateAvailable|^"UpdateCheckedBy|^\[|^$|^Windows' } }

function Check-Installed {
    foreach ($p in $Programs) { Say ((Sha "$Installed\$p") -eq (Sha "$Out\bin\$p")) "installed $p is the one that was built" }
    $lm = Join-Path $Installed "data-$Version\lm"
    $rows = Get-Content (Join-Path $Installed "data-$Version\models.tsv") -Encoding utf8 | Where-Object { $_ -and -not $_.StartsWith('#') } | ForEach-Object { , ($_ -split "`t") }
    Say (-not ($rows | Where-Object { -not (Test-Path "$lm\$($_[0])") -or (Sha "$lm\$($_[0])") -ne $_[1] })) "$(@($rows).Count) language models complete"
    $ops = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager').PSObject.Properties['PendingFileRenameOperations']
    Say (-not ($ops -and ($ops.Value -match "autokey\\(data-$([regex]::Escape($Version))|shanjie)"))) 'nothing of this version is deleted at the next restart'
    $h = @(Get-Process shanjie-host -ErrorAction SilentlyContinue | Where-Object Path -EQ "$Installed\shanjie-host.exe")
    Say ($h.Count -eq 1) 'the installed host runs'
    $lost = @(Compare-Object @(Records "$Backup\learning.tsv") @(Records $Data) | Where-Object SideIndicator -EQ '<=')
    Say ($lost.Count -eq 0) "every one of $(@(Records "$Backup\learning.tsv").Count) learned records is there"
    $d = @(Compare-Object @(Get-Content "$Backup\settings.txt") @(Settings-Text "$Backup\now.reg"))
    Say ($d.Count -eq 0) 'the settings are as before'; $d | ForEach-Object { Write-Host "      $($_.SideIndicator) $($_.InputObject)" }
}
function Type-Everything {
    # First and at once: a permission prompt or a restart may have changed what a new browser gets (docs/spec/windows-tip.md §6.15).
    Type-Test 'first new browser' $AppsExe '--quick'
    Type-Test 'another language' $AppsExe '--other-language'
    Type-Test 'browser, WinForms, RichEdit, WPF' $AppsExe @()
    Type-Test '64-bit program' "$Repo\tools\tsf-harness\target\release\tsf-harness.exe" $Installed, '--installed'
    Type-Test '32-bit program' "$Repo\tools\tsf-harness\target\x86\i686-pc-windows-msvc\release\tsf-harness.exe" $Installed, '--installed'
}

function Step-Test {
    if ($Resume) { $s = Need 'installed'; Ready; Check-Installed; Type-Everything; Passed-Test $s; return }
    $s = Need 'build'
    foreach ($k in 'installed', 'test', 'restart') { $s.Remove($k) }; Save $s # a new installation: what passed for the one before says nothing about it
    $before = (Get-Item "$Installed\shanjie-host.exe" -ErrorAction SilentlyContinue)?.VersionInfo.ProductVersion
    Write-Host "installed now: $($before ?? 'nothing')"
    if ($before -eq $Version) { Write-Host 'note: the same version is installed, so this is a repair, not an upgrade' -ForegroundColor Yellow }
    New-Item -ItemType Directory -Force $Backup | Out-Null
    if (Test-Path $Data) { Copy-Item $Data $Backup -Force }
    Settings-Text "$Backup\settings.reg" | Set-Content "$Backup\settings.txt"
    & "$Repo\tools\tsf-harness\apps\run.ps1" -Out $Apps -BuildOnly

    Ready
    $signal = "$Out\upgraded"; $openLog = "$Logs\open-program.log"; Remove-Item $signal, $openLog -ErrorAction SilentlyContinue
    $open = Start-Process $AppsExe -ArgumentList "--across-upgrade=`"$signal`"" -PassThru -NoNewWindow -RedirectStandardOutput $openLog; $null = $open.Handle; $script:Open = $open
    for ($i = 0; $i -lt 120 -and -not $open.HasExited -and -not (Select-String -Path $openLog -Pattern '^WAITING' -Quiet); $i++) { Start-Sleep -Milliseconds 500 }
    if ($open.HasExited -and $open.ExitCode -eq 3) { Interrupt "a program is open before the upgrade: $(@(Get-Content $openLog) -match '^INTERRUPTED' -replace '^INTERRUPTED\s+')" $script:Again }
    Say (-not $open.HasExited) 'a program is open before the upgrade'
    if ($script:Bad) { Finish '' } # before anything is installed

    Write-Host "`nInstall in the window that opens, allow the permission prompt, close it when it is done, then leave keyboard and mouse alone." -ForegroundColor Cyan
    $p = Start-Process $Setup -PassThru; $null = $p.Handle; $since = Get-Date
    if (-not $p.WaitForExit(5400000)) { throw 'the setup program was not closed within 90 minutes' }
    $done = Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'MsiInstaller'; StartTime = $since } -ErrorAction SilentlyContinue | Where-Object Id -In 1033, 1035 | Select-Object -First 1
    Say ($done -and $done.Message -match '(status|狀態)\D*0\D*$') 'the installation succeeded'
    if (-not $done) { Finish '' }
    # The host is started by the installation; the first program may be opened as soon as it runs.
    for ($i = 0; $i -lt 150 -and -not (Get-Process shanjie-host -ErrorAction SilentlyContinue | Where-Object Path -EQ "$Installed\shanjie-host.exe"); $i++) { Start-Sleep -Milliseconds 200 }
    $script:Again = 'This part belongs to the installation: do what it says and run the whole step again.'
    Ready $open.Id
    Type-Test 'first new browser' $AppsExe '--quick'
    New-Item $signal -ItemType File | Out-Null
    if (-not $open.WaitForExit(180000)) { $open | Stop-Process }
    $r = @(Get-Content $openLog -Encoding utf8); $cut = @($r -match '^INTERRUPTED' -replace '^INTERRUPTED\s+'); if ($cut -and -not ($r -match '^FAIL')) { Interrupt "the program that was open all along: $cut" $script:Again }
    $after = @($r | Where-Object { $_ -match 'never restarted' })
    Say ($after.Count -ge 6 -and -not ($r -match '^FAIL')) "the program that was open all along still types ($($after.Count) checks)"
    $r | Where-Object { $_ -match '^FAIL' } | ForEach-Object { Write-Host "      $_"; Record 'detail' "$_" }
    Check-Installed
    if (-not $script:Bad) { $s.installed = $true; $s.from = $before; Save $s; $script:Again = 'The installation passed and need not be done again: do what it says and run the same command with -Resume.' }
    Type-Everything
    Passed-Test $s
}
function Passed-Test([hashtable]$s) {
    if (-not $script:Bad) { $s.test = $true; $s.testedAt = (Get-Date).ToString('o'); Save $s }
    Finish 'Now restart the computer and run: release.ps1 restart'
}

function Step-Restart {
    $s = Need 'test'
    $boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
    if ($boot -lt [datetime]$s.testedAt) { throw "the computer was last started at $boot, before the test" }
    Ready
    Type-Test 'first new browser' $AppsExe '--quick'
    Check-Installed
    Type-Everything
    if (-not $script:Bad) { $s.restart = $true; Save $s }
    Finish 'Ready to publish.'
}

function Step-Publish {
    $s = Need ($SkipRestart ? 'test' : 'restart')
    $gh = (Get-Command gh -ErrorAction SilentlyContinue)?.Source ?? "$env:ProgramFiles\GitHub CLI\gh.exe"
    $tag = "win-$Version"; $notes = Join-Path $Repo "docs\releases\$tag.md"
    if (-not (Test-Path $notes)) { throw "write the release notes first: docs/releases/$tag.md" }
    if (-not $s.clean) { throw 'the packages were built from uncommitted changes' }
    $url = "https://github.com/$GitHub.git"
    $main = (git ls-remote $url refs/heads/autokey) -split '\s' | Select-Object -First 1
    git merge-base --is-ancestor $s.commit $main; if ($LASTEXITCODE) { throw "the public branch does not hold the built commit $($s.commit); push it first" }
    # Nothing that goes into the packages may have changed since. The update list of the version before goes into none.
    $changed = @(git diff --name-only $s.commit $main -- core data windows Cargo.toml Cargo.lock .cargo LICENSE NOTICE LICENSES scripts/windows/build-msi.ps1 ':!windows/updates.txt')
    if ($changed) { throw "changed since the build: $($changed -join ', ')" }
    if (git ls-remote $url "refs/tags/$tag") { throw "$tag exists already" }
    Write-Host "publishes ${tag}: $(Split-Path -Leaf $Setup) $($s.setup)"
    if (-not $Confirmed) { Write-Host 'Nothing done. Run again with -Confirmed to publish.' -ForegroundColor Yellow; return }

    $sums = Join-Path $Out 'SHA256SUMS.txt'
    [IO.File]::WriteAllText($sums, "$($s.setup)  $(Split-Path -Leaf $Setup)`n$($s.msi)  $(Split-Path -Leaf $Msi)`n")
    & $gh release create $tag -R $GitHub --draft --target $s.commit --title "autokey Windows $Version" --notes-file $notes $Setup $Msi $sums; if ($LASTEXITCODE) { throw 'gh release create failed' }
    $got = & $gh release view $tag -R $GitHub --json assets --jq '.assets[].digest'
    foreach ($h in $s.setup, $s.msi) { if ($got -notcontains "sha256:$h") { throw 'the draft does not hold the tested files; it was not published' } }
    & $gh release edit $tag -R $GitHub --draft=false --latest; if ($LASTEXITCODE) { throw 'gh release edit failed' }
    $public = Join-Path $Out 'public.exe'; $link = "https://github.com/$GitHub/releases/download/$tag/$(Split-Path -Leaf $Setup)"
    Start-Sleep 5; Invoke-WebRequest $link -OutFile $public
    Say ((Sha $public) -eq $s.setup) 'the public download is the tested file'; Remove-Item $public
    Finish "Now sign windows/updates.txt on the Mac (docs/windows/release.md). SHA-256: $($s.setup)"
}

switch ($Step) { 'build' { Step-Build } 'test' { Step-Test } 'restart' { Step-Restart } 'publish' { Step-Publish } }
