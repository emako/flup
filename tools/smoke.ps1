#Requires -Version 7.2
param([switch]$SkipBuild, [string]$SecondHost)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = Split-Path $PSScriptRoot
Set-Location $repo
if (!$SkipBuild) {
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'Build failed' }
}
$cli = Join-Path $repo 'target/release/flup.exe'
$id = 'probe-' + [guid]::NewGuid().ToString('N').Substring(0,12)
$work = Join-Path $repo "target/$id"
$local = [Environment]::GetFolderPath('LocalApplicationData')
$root = Join-Path $local "Flup/apps/flup-lab/$id/main"
$launcher = Join-Path $root 'Launcher.exe'
$data = Join-Path $local "flup-lab/$id/main/Data"
$launches = Join-Path $data 'launches.jsonl'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) "$id.lnk"
$app = Join-Path $work 'app'
$cdn = Join-Path $work 'cdn'
$cfg = Join-Path $work 'probe.toml'
$keys = Join-Path $work 'keys'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
if ((Test-Path $root) -or (Test-Path $data) -or (Test-Path $link)) { throw 'Test identity collision' }
New-Item -ItemType Directory $work | Out-Null
Write-Host "Test workspace $work"
& "$PSScriptRoot/new-dev-keys.ps1" $keys
dotnet publish samples/Probe -c Release -o $app -p:NuGetAudit=false
if ($LASTEXITCODE) {throw 'Probe build failed'}

function Invoke-FlupTest([string]$Exe, [string[]]$Options, [int]$Expected=0) {
    $start = [Diagnostics.ProcessStartInfo]::new($Exe)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($option in $Options) { $start.ArgumentList.Add($option) }
    $proc = [Diagnostics.Process]::Start($start)
    $stdout = $proc.StandardOutput.ReadToEndAsync()
    $stderr = $proc.StandardError.ReadToEndAsync()
    if (!$proc.WaitForExit(60000)) { throw "Timeout $Exe $Options" }
    if ($proc.ExitCode -ne $Expected) {
        throw "$Exe $Options returned $($proc.ExitCode) expected $Expected. $($stdout.Result) $($stderr.Result)"
    }
    return $stdout.Result.Trim()
}

function New-FlupRelease([int]$N, [string]$Previous='') {
    @"
publisherId="flup-lab"
productId="$id"
instance="main"
title="flup smoke $id"
channel="stable"
entry="Probe.exe"
manifestKey="keys/manifest.pk8"
feedKey="keys/feed.pk8"
source="cdn"
sequence=$N
expiresUtc="2035-01-01T00:00:00Z"
minWindowsBuild=19045
dataRead=[1]
dataWrite=1
startMenu=true
"@ | Set-Content $cfg -Encoding utf8NoBOM
    Set-Content "$app/测试 文件.txt" "release $N"
    $dist = Join-Path $work "v$N"
    $options = @('pack','--config',$cfg,'--input',$app,'--output',$dist,'--version',"1.0.$N",'--dev')
    if ($SecondHost -and $N -eq 5) { $options += @('--host',$SecondHost) }
    if ($N -gt 1) {
        $base = if ($N -eq 4) { 2 } else { $N - 1 }
        $options += @('--base',"$work/v$base/package.full")
    }
    $report = Invoke-FlupTest $cli $options | ConvertFrom-Json
    $zip = [IO.Compression.ZipFile]::OpenRead("$dist/package.full")
    try {
        $appBytes = ($zip.Entries | Where-Object FullName -Like 'app/*' |
            Measure-Object -Property CompressedLength -Sum).Sum
    } finally { $zip.Dispose() }
    $overhead = (Get-Item "$dist/$id-Setup.exe").Length - $appBytes
    if ($report.flupBytes -ne $overhead -or $overhead -gt 3000000) {
        throw "Unexpected flup overhead of $overhead bytes (limit 3000000)"
    }
    Write-Host "Verified 1.0.$N, flup overhead $overhead bytes"
    $options = @('publish','--plan',"$dist/publish.json",'--root',$cdn)
    if ($Previous) { $options += @('--if-match',$Previous) }
    return Invoke-FlupTest $cli $options
}

function Get-FlupState {
    return (Invoke-FlupTest $launcher @('--maintenance','status','--quiet') | ConvertFrom-Json)
}

function Wait-FlupLaunch([int]$Count,[string]$Version) {
    for ($i=0; $i -lt 100; $i++) {
        if ((Test-Path $launches) -and @(Get-Content $launches).Count -ge $Count) {
            $row = @(Get-Content $launches)[$Count - 1] | ConvertFrom-Json
            if ($row.version -ne $Version) { throw "Expected $Version, got $row" }
            Start-Sleep -Milliseconds 250
            return $row
        }
        Start-Sleep -Milliseconds 100
    }
    throw "Probe did not launch $Version"
}

$setup = Join-Path $work "v1/$id-Setup.exe"
try {
    $tag = New-FlupRelease 1
    Invoke-FlupTest $cli @('inspect','--setup',$setup,'--verify','--config',$cfg,'--dev')
    $bad = Join-Path $work 'corrupt.exe'
    $raw = [IO.File]::ReadAllBytes($setup)
    $raw[-40] = $raw[-40] -bxor 1
    [IO.File]::WriteAllBytes($bad,$raw)
    Invoke-FlupTest $bad @('--quiet') 31
    if (Test-Path $root) {throw 'Invalid Setup wrote the installation root'}
    Invoke-FlupTest $setup @('--quiet','--no-launch')
    if (!(Test-Path $link) -or (Test-Path $launches)) { throw 'Quiet install / shortcut failed' }
    $reg = Get-ChildItem $uninstall | Where-Object { $_.GetValue('InstallLocation') -eq $root }
    if (!$reg -or $reg.GetValue('DisplayVersion') -ne '1.0.1') { throw 'HKCU registration failed' }
    $key = $reg.PSPath
    Remove-Item -LiteralPath $link
    Invoke-FlupTest $setup @('--quiet')
    if (Test-Path $link) {throw 'Recreated user-deleted shortcut'}
    Invoke-FlupTest $launcher @('--quiet','--','--maintenance','','汉字','a"b','end\')
    $first = Wait-FlupLaunch 1 '1.0.1'
    if (($first.args -join '|') -cne '--maintenance||汉字|a"b|end\') {throw 'Arguments changed'}
    $tag = New-FlupRelease 2 $tag
    Invoke-FlupTest $launcher @('--maintenance','check','--quiet')
    $staged = Invoke-FlupTest $launcher @('--maintenance','stage','--quiet') | ConvertFrom-Json
    if (!$staged.delta) {throw 'Expected delta'}
    Invoke-FlupTest $launcher @('--maintenance','apply','--quiet')
    if (!(Wait-FlupLaunch 2 '1.0.2').trial) {throw 'Missing health handshake'}
    $state = Get-FlupState
    if (!$state.verified -or $state.version -ne '1.0.2') {throw 'Commit failed'}
    Set-Content "$app/fail-before-ready" 'fail'
    $tag = New-FlupRelease 3 $tag
    Invoke-FlupTest $launcher @('--maintenance','stage','--quiet')
    Invoke-FlupTest $launcher @('--maintenance','apply','--quiet') 40
    Wait-FlupLaunch 3 '1.0.2' | Out-Null
    if ((Get-FlupState).version -ne '1.0.2') {throw 'Rollback failed'}
    $check = Invoke-FlupTest $launcher @('--maintenance','check','--quiet') | ConvertFrom-Json
    if ($check.status -ne 'current') {throw 'Failed release not quarantined'}
    Remove-Item -LiteralPath "$app/fail-before-ready"
    $tag = New-FlupRelease 4 $tag
    $plan = Get-Content "$work/v4/publish.json" -Raw | ConvertFrom-Json
    $object = Join-Path $cdn "objects/sha256/$($plan.delta)"
    [IO.File]::WriteAllText($object,'corrupted')
    $stage = Invoke-FlupTest $launcher @('--maintenance','stage','--quiet') | ConvertFrom-Json
    if ($stage.delta) {throw 'Corrupt delta was accepted'}
    Invoke-FlupTest $launcher @('--maintenance','apply','--quiet','--defer')
    if ((Get-FlupState).version -ne '1.0.2') { throw 'Unexpected immediate activation' }
    $hold = Start-Process -FilePath $launcher -ArgumentList '--quiet','--','--hold' -WindowStyle Hidden -PassThru
    $running = Wait-FlupLaunch 4 '1.0.4'
    if (!$hold.WaitForExit(5000) -or $hold.ExitCode -ne 0) { throw 'Deferred launch failed' }
    $probe = Get-Process -Id $running.pid -ErrorAction Stop
    if (!$probe.Path.StartsWith($root)) {throw 'Unexpected active process'}
    Invoke-FlupTest $launcher @('--maintenance','uninstall','--quiet') 11
    if (!$probe.WaitForExit(6000)) { throw 'Probe did not exit' }
    $version = (Get-FlupState).record.active.tree
    $probeFile = Join-Path $root "versions/$version/app/测试 文件.txt"
    Remove-Item -LiteralPath $probeFile
    Invoke-FlupTest $launcher @('--maintenance','repair','--quiet')
    if (!(Test-Path $probeFile) -or !(Get-FlupState).verified) {throw 'Failed to repair from Full'}
    Invoke-FlupTest $launcher @('--maintenance','diagnostics','--quiet')
    Invoke-FlupTest $launcher @('--maintenance','gc','--quiet')
    $tag = New-FlupRelease 5 $tag
    Invoke-FlupTest $launcher @('--quiet','--','--sdk-update')
    Wait-FlupLaunch 5 '1.0.4' | Out-Null
    if (!(Wait-FlupLaunch 6 '1.0.5').trial) {throw 'Missing SDK activation'}
    $record = (Get-FlupState).record
    if ($SecondHost -and ($record.active.engine -eq $record.previous.engine -or !(Test-Path "$root/engines/$($record.previous.engine)/Worker.exe"))) {
        throw 'Expected a new Worker and retained previous engine'
    }
    $feed = Join-Path $cdn "flup-lab/$id/stable/x64/feed.json"
    Copy-Item "$work/v1/feed.json" $feed -Force
    Invoke-FlupTest $launcher @('--maintenance','check','--quiet') 30
    Remove-Item -LiteralPath $feed
    Invoke-FlupTest $launcher @('--quiet')
    Wait-FlupLaunch 7 '1.0.5' | Out-Null
    Set-Content "$root/keep.txt" 'user'
    $receipt = (Invoke-FlupTest $launcher @('--maintenance','uninstall','--quiet') | ConvertFrom-Json).receipt
    for ($i=0; $i -lt 100 -and (Test-Path "$root/installation.json"); $i++) {Start-Sleep -Milliseconds 100}
    if ((Test-Path $key) -or (Test-Path $launcher) -or !(Test-Path $launches) -or !(Test-Path "$root/keep.txt")) {throw 'Uninstall failed'}
    Invoke-FlupTest $setup @('--maintenance','uninstall','--quiet')
    $cleanup = Split-Path $receipt
    $lockName = Split-Path $cleanup -Leaf
    if ($lockName -notmatch '^[0-9a-f]{64}$' -or $cleanup -ne (Join-Path $local "Flup/cleanup/$lockName")) {throw 'Unexpected cleanup path'}
    Start-Sleep -Milliseconds 400
    Remove-Item -LiteralPath "$cleanup/Cleanup.exe","$local/Flup/locks/$lockName.lock","$local/Flup/locks/$lockName.stage"
    [IO.Directory]::Delete($cleanup)
    Remove-Item -LiteralPath "$root/keep.txt",$launches
    if (Test-Path "$root/stage") {throw 'Repair tree retained after removal'}
    foreach ($dir in $root,(Split-Path $root),$data,(Split-Path $data),(Split-Path (Split-Path $data))) {
        if ((Test-Path $dir) -and !@(Get-ChildItem -LiteralPath $dir -Force).Count) { [IO.Directory]::Delete($dir) }
    }
    Write-Host 'PASS install, shell, launch, delta, commit, rollback, quarantine, Full fallback, deferred activation, busy, repair, GC, SDK handoff, replay, offline, uninstall'
} finally {
    if ((Test-Path "$root/installation.json") -and (Test-Path $setup)) {
        Invoke-FlupTest $setup @('--maintenance','uninstall','--quiet')
    }
}
