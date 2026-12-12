# Installs the development tools that are not Rust crates, inside the repository (.tools).
#  - libclang: generates the ASIO bindings at build time (cpal's ASIO backend uses bindgen).
#  - the ASIO SDK, from Steinberg: what the ASIO backend is built on.

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root ".tools\libclang"

if (Test-Path (Join-Path $target "clang\native\libclang.dll")) {
    Write-Host "libclang already installed in $target"
} else {
    python -m pip install --disable-pip-version-check --target $target "libclang==18.1.1"
}

$sdk = Join-Path $root ".tools\asio-sdk"
if (Test-Path $sdk) {
    Write-Host "ASIO SDK already installed in $sdk"
} else {
    $unpacked = Join-Path $root ".tools\asio-sdk-unpacked"
    $zip = "$unpacked.zip"
    $ProgressPreference = "SilentlyContinue"
    Invoke-WebRequest "https://www.steinberg.net/asiosdk" -OutFile $zip -UseBasicParsing
    Expand-Archive $zip -DestinationPath $unpacked -Force
    $folder = Split-Path -Parent (Get-ChildItem $unpacked -Recurse -Filter "asio.h" | Select-Object -First 1).DirectoryName
    # its sources include from its root ("host/pc/asiolist.h"), which asio-sys does not give the
    # compiler: from the folders it gives instead
    $latin1 = [Text.Encoding]::GetEncoding(28591)
    Get-ChildItem $folder -Recurse -Include *.h, *.cpp | ForEach-Object {
        $text = [IO.File]::ReadAllText($_.FullName, $latin1)
        $text = $text -replace '(?m)^(\s*#include\s+")(?:host/pc|host|common)/', '$1'
        [IO.File]::WriteAllText($_.FullName, $text, $latin1)
    }
    Move-Item $folder $sdk
    Remove-Item $zip, $unpacked -Recurse -Force
}

Push-Location (Join-Path $root "frontend")
pnpm install
Pop-Location
