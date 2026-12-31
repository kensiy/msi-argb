# Optional MSI Mystic Light SDK 1.0.0.08 for the Windows x64 binaries.
# Source: https://www.msi.com/Landing/mystic-light-rgb-gaming-pc/download
# This script does not start any software, contact the motherboard or modify MSI Center.
$ErrorActionPreference = 'Stop'
$uri = 'https://download.msi.com/uti_exe/Mystic_light_SDK.zip'
$dll = 'MysticLight_SDK_x64.dll'
$expected = 'AD1BD5A464C120F086839631CF9CB7A56E8E7373209158E66C628A89BE06D166'
$folder = $PSScriptRoot
if (Test-Path -LiteralPath (Join-Path $folder 'Cargo.toml') -PathType Leaf) {
    $folder = Join-Path $folder 'dist'
}
if (-not ((Test-Path -LiteralPath (Join-Path $folder 'msi-argb-gui.exe') -PathType Leaf) -or
          (Test-Path -LiteralPath (Join-Path $folder 'msi-argb.exe') -PathType Leaf))) {
    throw 'Run build.ps1 first, or place this script beside the MSI-ARGB executable.'
}
$target = Join-Path $folder $dll
if (Test-Path -LiteralPath $target) {
    if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $expected) {
        throw "A different file already exists. Nothing was replaced: $target"
    }
    Write-Output "MSI SDK already installed and verified: $target"
    return
}

Add-Type -AssemblyName System.IO.Compression
Write-Output "Downloading the optional SDK from $uri"
$previousTls = [Net.ServicePointManager]::SecurityProtocol
try {
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    }
    $response = Invoke-WebRequest -UseBasicParsing -Uri $uri -TimeoutSec 60
} finally {
    if ($PSVersionTable.PSVersion.Major -lt 6) {
        [Net.ServicePointManager]::SecurityProtocol = $previousTls
    }
}
$archive = [IO.Compression.ZipArchive]::new([IO.MemoryStream]::new([byte[]]$response.Content))
$bytes = [IO.MemoryStream]::new()
try {
    $entry = $archive.GetEntry("Mystic_light_SDK_1.0.0.08/$dll")
    if ($null -eq $entry -or $entry.Length -ne 411960) {
        throw 'Unexpected MSI SDK archive. Nothing was installed.'
    }
    $source = $entry.Open()
    try { $source.CopyTo($bytes) } finally { $source.Dispose() }
    $bytes.Position = 0
    if ((Get-FileHash -InputStream $bytes -Algorithm SHA256).Hash -ne $expected) {
        throw 'MSI SDK hash mismatch. Nothing was installed.'
    }
    # Never overwrite an existing DLL, even if it appeared during the download.
    $output = [IO.File]::Open($target, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $bytes.WriteTo($output) } finally { $output.Dispose() }
} finally {
    $bytes.Dispose()
    $archive.Dispose()
}
Write-Output "Verified MSI SDK installed: $target"
Write-Output 'MSI Center with Mystic Light is also required. Restart MSI-ARGB after installation.'
