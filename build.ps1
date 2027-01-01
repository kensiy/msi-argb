# Build both Windows programs and run hardware-free tests.
param([switch]$ReleasePackages)

$ErrorActionPreference = 'Stop'
$oldPath = $env:PATH
$oldCargoHome = $env:CARGO_HOME

function Get-PeMachine([string]$File) {
    $bytes = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $File).Path)
    $pe = [BitConverter]::ToInt32($bytes, 0x3c)
    if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550) { throw "Invalid PE: $File" }
    [BitConverter]::ToUInt16($bytes, $pe + 4)
}

Push-Location -LiteralPath $PSScriptRoot
try {
    # An unpacked Windows GNU toolchain is available in this workspace.
    # A normal Rust installation works without the local .tooling directory.
    $rust = Join-Path $PSScriptRoot '.tooling\rust'
    if (Test-Path -LiteralPath "$rust\bin\cargo.exe") {
        $env:CARGO_HOME = Join-Path $PSScriptRoot '.tooling\cargo-home'
        $env:PATH = "$rust\bin;$rust\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:PATH;$env:ProgramFiles\Git\ucrt64\bin"
    }
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Failed to read Cargo metadata' }
    $targetDir = $metadata.target_directory
    $programs = @('msi-argb.exe', 'msi-argb-gui.exe')
    $docs = @('README.md', 'README.zh-CN.md', 'preview.png', 'preview.en.png', 'LICENSE')
    $targets = @()
    if ($ReleasePackages) {
        $platforms = [ordered]@{
            x64   = @{ Target = 'x86_64-pc-windows-gnullvm'; Machine = 0x8664 }
            x86   = @{ Target = 'i686-pc-windows-gnullvm'; Machine = 0x014c }
            arm64 = @{ Target = 'aarch64-pc-windows-gnullvm'; Machine = 0xaa64 }
        }
        $targets = @('--target', $platforms.x64.Target, '--target', $platforms.x86.Target)
    }
    cargo test --release --locked @targets
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
    $primary = Join-Path $targetDir 'release'
    if ($ReleasePackages) {
        # The packaging host runs x64 and x86. Only link the ARM64 tests.
        cargo test --release --locked --target $platforms.arm64.Target --no-run
        if ($LASTEXITCODE -ne 0) { throw 'ARM64 test build failed' }
        $targets += @('--target', $platforms.arm64.Target)
        $primary = Join-Path $targetDir "$($platforms.x64.Target)\release"
    }
    cargo build --release --locked --bins @targets
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }

    New-Item -ItemType Directory -Path dist -Force | Out-Null
    $files = $docs + @($programs | ForEach-Object { Join-Path $primary $_ })
    if ((Get-PeMachine "$primary\msi-argb.exe") -eq 0x8664) { $files += 'install-sdk.ps1' }
    Copy-Item -LiteralPath $files -Destination 'dist' -Force
    # Derive the published compatibility list from the shipped binary.
    $catalog = & '.\dist\msi-argb.exe' models
    if ($LASTEXITCODE -ne 0 -or -not $catalog) { throw 'Model catalog failed' }
    $rows = foreach ($line in $catalog) {
        $model, $size, $headers = $line -split "`t"
        if (-not $headers) { throw "Invalid model entry: $line" }
        $ports = $headers -split ' '
        $controller = if ($model -match '\(MS-7D(26|68|85)\)$') { '2 x 185' } else { $size }
        [pscustomobject]@{
            Model = $model
            ReportBytes = $controller
            Fans = $ports.Count
            ARGB = @($ports | Where-Object { $_ -match '^J(RAINBOW|ARGB)' }).Count
            Headers = $headers
            Verification = if ($model -eq 'MAG B550M MORTAR MAX WIFI (MS-7C94)') { 'Local HID readback' } else { 'Simulation only' }
        }
    }
    $rows | Sort-Object Model | Export-Csv -LiteralPath 'dist\MSI-ARGB-Models.csv' -Encoding UTF8 -NoTypeInformation
    Write-Output 'Built dist\msi-argb-gui.exe and dist\msi-argb.exe'

    if ($ReleasePackages) {
        $version = ($metadata.packages | Where-Object name -eq 'msi-argb').version
        $out = New-Item -ItemType Directory -Path "dist\v$version" -Force
        $checksums = foreach ($arch in $platforms.Keys) {
            $platform = $platforms[$arch]
            $dir = Join-Path $targetDir "$($platform.Target)\release"
            # Use an explicit list so local DLLs and old builds never enter a release.
            $entries = $docs + 'dist\MSI-ARGB-Models.csv'
            if ($arch -eq 'x64') { $entries += 'install-sdk.ps1' }
            foreach ($program in $programs) {
                $file = Join-Path $dir $program
                if ((Get-PeMachine $file) -ne $platform.Machine) { throw "Wrong $arch binary: $file" }
                $entries += $file
            }
            $name = "MSI-ARGB-v$version-Windows-$arch.zip"
            $zip = Join-Path $out.FullName $name
            Compress-Archive -LiteralPath $entries -DestinationPath $zip -Force
            (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant() + "  $name"
        }
        $checksums | Set-Content -LiteralPath (Join-Path $out.FullName 'SHA256SUMS.txt') -Encoding Ascii
        Write-Output "Built Windows packages and SHA256SUMS.txt in $out"
    }
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldCargoHome
    Pop-Location
}
