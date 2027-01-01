# Build both Windows programs and run hardware-free tests.
$ErrorActionPreference = 'Stop'
$oldPath = $env:PATH
$oldCargoHome = $env:CARGO_HOME
Push-Location -LiteralPath $PSScriptRoot
try {
    # An unpacked Windows GNU toolchain is available in this workspace.
    # A normal Rust installation works without the local .tooling directory.
    $rust = Join-Path $PSScriptRoot '.tooling\rust'
    if (Test-Path -LiteralPath "$rust\bin\cargo.exe") {
        $env:CARGO_HOME = Join-Path $PSScriptRoot '.tooling\cargo-home'
        $env:PATH = "$rust\bin;$rust\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:PATH;$env:ProgramFiles\Git\ucrt64\bin"
    }
    cargo test --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
    cargo build --release --locked --bins
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }

    New-Item -ItemType Directory -Path dist -Force | Out-Null
    $files = @(
        'target\release\msi-argb.exe', 'target\release\msi-argb-gui.exe',
        'README.md', 'README.zh-CN.md', 'preview.png', 'preview.en.png',
        'install-sdk.ps1', 'LICENSE'
    )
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
} finally {
    $env:PATH = $oldPath
    $env:CARGO_HOME = $oldCargoHome
    Pop-Location
}
