param([string]$Vpk)
$ErrorActionPreference = 'Stop'
$version = '1.3.39-g8d2844f'
function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed ($LASTEXITCODE)" }
}
$lab = Join-Path ([IO.Path]::GetTempPath()) ("flup-vp-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $lab | Out-Null
Write-Host "Lab: $lab"
if ($Vpk) { $Vpk = (Resolve-Path -LiteralPath $Vpk).Path }
Push-Location -LiteralPath $lab
try {
    if (!$Vpk) {
        Invoke-Checked dotnet @('tool','install','vpk','--version',$version,'--tool-path','tool')
        $Vpk = Join-Path $lab 'tool/vpk.exe'
    }
    New-Item -ItemType Directory app | Out-Null
    $toolRoot = Join-Path (Split-Path -Parent $Vpk) ".store/vpk/$version/vpk/$version"
    if (!(Test-Path -LiteralPath $toolRoot)) { throw "Expected vpk $version in dotnet tool-path layout" }
    @"
<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><TargetFramework>net8.0</TargetFramework><OutputType>Exe</OutputType></PropertyGroup>
  <ItemGroup><PackageReference Include="Velopack" Version="[$version]" /></ItemGroup>
</Project>
"@ | Set-Content app/Probe.csproj -Encoding ASCII
    'Velopack.VelopackApp.Build().Run();' | Set-Content app/Program.cs -Encoding ASCII
    Invoke-Checked dotnet @('publish','app/Probe.csproj','-c','Release','-r','win-x64','--self-contained','false','-o','pub')
    $bytes = New-Object byte[] 262144
    [Random]::new(42).NextBytes($bytes)
    # Non-ASCII file name with a space. Keep the script ASCII for Windows PowerShell 5.
    $name = ([string][char]0x6D4B) + [char]0x8BD5 + ' data.bin'
    foreach ($v in '1.0.0','1.0.1') {
        $bytes[0] = [byte]$v.Substring(4)
        [IO.File]::WriteAllBytes((Join-Path $lab "pub/$name"),$bytes)
        if ($v -eq '1.0.0') { 'old' | Set-Content pub/gone.txt -Encoding ASCII }
        else {
            Remove-Item -LiteralPath (Join-Path $lab 'pub/gone.txt')
            'new' | Set-Content pub/added.txt -Encoding ASCII
        }
        Invoke-Checked $Vpk @('pack','-u','FlupProbe','-v',$v,'-p','pub','-e','Probe.exe','-r','win-x64','-o','out')
    }
    Invoke-Checked $Vpk @('delta','patch','-b','out/FlupProbe-1.0.0-full.nupkg','-p','out/FlupProbe-1.0.1-delta.nupkg','-o','rebuilt.nupkg')
    $update = Join-Path $toolRoot 'vendor/update.exe'
    $argList = @("--silent","--log","`"$lab\update.log`"","patch","--old","`"$lab\out\FlupProbe-1.0.0-full.nupkg`"","--delta","`"$lab\out\FlupProbe-1.0.1-delta.nupkg`"","--output","`"$lab\native.nupkg`"")
    $proc = Start-Process -WindowStyle Hidden -FilePath $update -ArgumentList $argList -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw "Update.exe patch failed ($($proc.ExitCode))" }
    # Independent preview fixture. Leave the two-version update feed untouched.
    '## Offline release notes' | Set-Content notes.md -Encoding ASCII
    Invoke-Checked $Vpk @('pack','-u','FlupProbe','-v','1.0.1','-p','pub','-e','Probe.exe','-r','win-x64','-o','nostub','--noStub','--releaseNotes','notes.md')
    Invoke-Checked python @((Join-Path $PSScriptRoot 'inspect_vp.py'),$lab)
} finally { Pop-Location }

