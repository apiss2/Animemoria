#requires -Version 7
[CmdletBinding()]
param(
    [string]$OutDir = (Join-Path $PSScriptRoot '../../dist'),
    [ValidatePattern('^(https://[^/]+|http://(127\.0\.0\.1|localhost)(:\d+)?)/?$')]
    [string]$TelemetryEndpoint,
    [ValidateScript({ Test-Path -LiteralPath $_ -PathType Leaf })]
    [string]$FfmpegPath,
    [ValidateScript({ Test-Path -LiteralPath $_ -PathType Leaf })]
    [string]$FfmpegLicense,
    [ValidateScript({ Test-Path -LiteralPath $_ -PathType Leaf })]
    [string]$IsccPath,
    [switch]$SkipInstaller
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$repository = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$output = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)
$ffmpeg = if ($FfmpegPath) { (Resolve-Path -LiteralPath $FfmpegPath).Path }
$license = if ($FfmpegLicense) { (Resolve-Path -LiteralPath $FfmpegLicense).Path }
$iscc = if (-not $SkipInstaller) {
    $candidates = if ($IsccPath) {
        (Resolve-Path -LiteralPath $IsccPath).Path
    }
    else {
        (Get-Command ISCC.exe -CommandType Application -ErrorAction Ignore).Source
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    }
    $found = $candidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    if (-not $found) {
        throw 'ISCC.exe (Inno Setup 6) was not found. Install Inno Setup 6, or pass -IsccPath or -SkipInstaller.'
    }
    $found
}
$target = 'x86_64-pc-windows-msvc'
$programs = 'animemoria-daemon', 'animemoria-ui', 'animemoria-native-host'
$flags = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$env:USERPROFILE=~"
    "--remap-path-prefix=$repository=."
)
$saved = @{
    CARGO_ENCODED_RUSTFLAGS       = $env:CARGO_ENCODED_RUSTFLAGS
    ANIMEMORIA_TELEMETRY_ENDPOINT = $env:ANIMEMORIA_TELEMETRY_ENDPOINT
}

Push-Location $repository
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
    if ($TelemetryEndpoint) { $env:ANIMEMORIA_TELEMETRY_ENDPOINT = $TelemetryEndpoint }

    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -EQ 'animemoria-daemon').version
    $packages = $programs | ForEach-Object { '-p', $_ }
    cargo build --release --locked --target $target @packages

    $staging = Join-Path $output "staging-$PID"
    $root = Join-Path $staging 'Animemoria'
    try {
        New-Item -ItemType Directory -Force "$root/extension/adapters", "$root/extension/icons", "$root/docs" | Out-Null
        $built = Join-Path $metadata.target_directory "$target/release"
        foreach ($program in $programs) { Copy-Item "$built/$program.exe" $root }
        if ($ffmpeg) { Copy-Item -LiteralPath $ffmpeg "$root/ffmpeg.exe" }
        foreach ($file in 'manifest.json', 'background.js', 'content.js', 'report.js') {
            Copy-Item "extension/$file" "$root/extension"
        }
        Copy-Item 'extension/adapters/*.js' "$root/extension/adapters"
        Copy-Item 'extension/icons/*.png' "$root/extension/icons"
        Copy-Item 'LICENSE-MIT', 'LICENSE-APACHE', 'README.md' $root
        if ($license) { Copy-Item -LiteralPath $license "$root/FFMPEG-LICENSE.txt" }
        Copy-Item 'docs/usage.md', 'docs/settings.md', 'docs/extension.md', 'docs/development.md' "$root/docs"
        node packaging/third-party-licenses.mjs $target "$root/THIRD-PARTY-LICENSES.txt"

        $archive = Join-Path $output "Animemoria-v$version-windows-x64.zip"
        Compress-Archive -Path $root -DestinationPath $archive -Force
        Get-Item $archive

        if ($iscc) {
            & $iscc /Qp "/DMyAppVersion=$version" "/DStagingDir=$root" "/DOutputDir=$output" (Join-Path $PSScriptRoot 'installer.iss')
            Get-Item (Join-Path $output "Animemoria-v$version-windows-x64-setup.exe")
        }
    }
    finally {
        if (Test-Path $staging) { Remove-Item -Recurse -Force $staging }
    }
}
finally {
    foreach ($name in $saved.Keys) { Set-Item "env:$name" $saved[$name] }
    Pop-Location
}
