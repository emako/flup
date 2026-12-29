#Requires -Version 7.2
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot
Set-Location $repo
$demo = Join-Path $repo 'target/demo'
$cli = Join-Path $repo 'target/release/flup.exe'
if ((Test-Path "$demo/v1") -or (Test-Path "$demo/v2")) { throw "Demo output already exists at $demo" }
if (!$SkipBuild) {
    cargo build --locked --release
    if ($LASTEXITCODE) {throw 'Rust build failed'}
}
if (!(Test-Path "$demo/keys")) { & "$PSScriptRoot/new-dev-keys.ps1" "$demo/keys" }
dotnet publish samples/Probe -c Release -r win-x64 --self-contained true -p:PublishSingleFile=true -p:DebugType=None -o "$demo/app"
if ($LASTEXITCODE) {throw 'Probe publish failed'}
$source = Get-Content samples/probe.toml -Raw
foreach ($n in 1,2) {
    $config = $source.Replace('../target/demo/', './').Replace('sequence = 1', "sequence = $n")
    Set-Content "$demo/probe.toml" $config -Encoding utf8NoBOM
    Set-Content "$demo/app/demo.txt" "1.0.$n"
    $options = @()
    if ($n -gt 1) { $options = @('--base', "$demo/v1/package.full") }
    & $cli pack --config "$demo/probe.toml" --input "$demo/app" --output "$demo/v$n" --version "1.0.$n" --dev @options
    if ($LASTEXITCODE) { throw 'Package build failed' }
}
& $cli publish --root "$demo/updates" --plan "$demo/v2/publish.json"
if ($LASTEXITCODE) { throw 'Feed publication failed' }
Write-Host "Open $demo/v1/probe-Setup.exe to try the local update."
