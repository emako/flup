#Requires -Version 7.2
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
$folder = New-Item -ItemType Directory -Path $Directory
foreach ($purpose in 'manifest','feed') {
    $key = [System.Security.Cryptography.RSA]::Create(3072)
    try {
        $path = Join-Path $folder.FullName "$purpose.pk8"
        $stream = [IO.File]::Open($path, [IO.FileMode]::CreateNew)
        try { $stream.Write($key.ExportPkcs8PrivateKey()) }
        finally { $stream.Dispose() }
    } finally { $key.Dispose() }
}
