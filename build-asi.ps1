<#
  Own Radio, larp ASI build: build, test and package. Installs nothing into larp or the game.

    .\build-asi.ps1                      build + unit tests + loader test + package
    .\build-asi.ps1 -Music D:\testmusic  also the real-file test (needs one .mp3, .flac and .wav;
                                         plays a few seconds of sound)

  Output: dist\own-radio-asi-<version>\ (mods\own_radio.asi, mods\own_radio.ini, ...),
          dist\own-radio-asi-<version>.zip and dist\own-radio-asi-<version>-source.zip
  Needs: Rust (cargo) on PATH. See BUILD-ASI.zh-CN.md.
#>
param([string]$Music = "")

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Invoke-Step([string]$What, [scriptblock]$Run) {
    Write-Host ""
    Write-Host "==== $What" -ForegroundColor Cyan
    # cargo reports progress on stderr: not an error by itself, the exit code decides.
    $ErrorActionPreference = 'Continue'
    & $Run
    if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)" }
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo was not found on PATH: install Rust first (BUILD-ASI.zh-CN.md, step 1)."
}
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$name = "own-radio-asi-$version"
Write-Host "Own Radio $version (larp ASI build)"
cargo --version
rustc -vV | Select-String '^host:'

# Release paths stored in panic messages are remapped, as in the upstream README.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$((Get-Location).Path)=.", "--remap-path-prefix=$cargoHome=/cargo") -join [char]31
$testRoot = Join-Path $env:TEMP "own-radio-asi-test-$PID"
try {
    Invoke-Step "unit tests" { cargo test --release --locked }
    Invoke-Step "build" { cargo build --release --locked }

    $dll = "target\release\own_radio.dll"
    if (-not (Test-Path $dll)) { throw "$dll was not built" }

    # Loader test: a throwaway mods folder in %TEMP%, never larp's or the game's.
    New-Item -ItemType Directory -Force (Join-Path $testRoot "mods") | Out-Null
    $testAsi = Join-Path $testRoot "mods\own_radio.asi"
    Copy-Item $dll $testAsi
    Invoke-Step "loader test (LoadLibraryW like larp's mods loader)" { cargo run --release --locked --example load_asi -- $testAsi 5 }

    if ($Music) {
        $env:OWN_RADIO_TEST_MUSIC = (Resolve-Path $Music).Path
        Invoke-Step "real-file test: mp3 / flac / wav, next, previous" { cargo test --release --locked -- --ignored --nocapture }
    } else {
        Write-Host ""
        Write-Host "(real-file test skipped: run with -Music <folder with .mp3 .flac .wav>)" -ForegroundColor Yellow
    }

    # Release package.
    $dist = Join-Path $PSScriptRoot "dist"
    $pkg = Join-Path $dist $name
    if (Test-Path $pkg) { Remove-Item -Recurse -Force $pkg }
    New-Item -ItemType Directory -Force (Join-Path $pkg "mods") | Out-Null
    Copy-Item $dll (Join-Path $pkg "mods\own_radio.asi")
    Copy-Item release\own_radio.ini (Join-Path $pkg "mods\own_radio.ini")
    Copy-Item LICENSE, README-ASI.zh-CN.md, README.md $pkg
    $hash = (Get-FileHash (Join-Path $pkg "mods\own_radio.asi") -Algorithm SHA256).Hash
    "$hash  mods/own_radio.asi" | Out-File -Encoding ascii (Join-Path $pkg "SHA256SUMS.txt")

    $zip = Join-Path $dist "$name.zip"
    if (Test-Path $zip) { Remove-Item -Force $zip }
    Compress-Archive -Path (Join-Path $pkg "*") -DestinationPath $zip

    # GPL-3.0: the matching source goes with the binary.
    $src = Join-Path $dist "$name-source.zip"
    if (Test-Path $src) { Remove-Item -Force $src }
    Compress-Archive -Path Cargo.toml, Cargo.lock, src, examples, assets, release, LICENSE, README.md, README-ASI.zh-CN.md, BUILD-ASI.zh-CN.md, build-asi.ps1 -DestinationPath $src

    Write-Host ""
    Write-Host "==== done" -ForegroundColor Green
    Write-Host "package : $pkg"
    Write-Host "zip     : $zip"
    Write-Host "source  : $src"
    Write-Host "SHA256  : $hash  own_radio.asi"
}
finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    Remove-Item Env:OWN_RADIO_TEST_MUSIC -ErrorAction SilentlyContinue
    if (Test-Path $testRoot) { Remove-Item -Recurse -Force $testRoot -ErrorAction SilentlyContinue }
}
