#Requires -Version 5.1
$ErrorActionPreference = "Stop"

# Zenko Browser Windows installer (PowerShell).
# Downloads the latest GitHub Release zip, verifies SHA-256, and runs `zenko-browser.exe --install-desktop`.

$Repo = "aswin402/zenko-browser"
$Tag = $env:ZENKO_VERSION
if ([string]::IsNullOrWhiteSpace($Tag)) {
    $Release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers @{ "User-Agent" = "zenko-browser-installer" }
    $Tag = $Release.tag_name
}
if ([string]::IsNullOrWhiteSpace($Tag)) {
    throw "Failed to resolve latest Zenko Browser release tag from GitHub."
}

$Ver = $Tag.TrimStart('v')
$Asset = "zenko-browser-$Ver-windows-x86_64.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("zenko-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
    $ZipPath = Join-Path $TmpDir $Asset
    $SumsPath = Join-Path $TmpDir "SHA256SUMS.txt"
    Write-Host "Downloading Zenko Browser $Tag ($Asset)..."
    Invoke-WebRequest -Uri "$BaseUrl/$Asset" -OutFile $ZipPath
    Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath

    $ExpectedLine = Get-Content $SumsPath | Where-Object { $_ -match "\s$([regex]::Escape($Asset))$" } | Select-Object -First 1
    if (-not $ExpectedLine) {
        throw "Checksum entry for $Asset missing in SHA256SUMS.txt."
    }
    $Expected = ($ExpectedLine -split "\s+")[0].ToLowerInvariant()
    $Actual = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($Expected -ne $Actual) {
        throw "SHA-256 mismatch for $Asset! Expected $Expected, got $Actual."
    }
    Write-Host "SHA-256 verified."

    Expand-Archive -Path $ZipPath -DestinationPath $TmpDir -Force
    $Exe = Join-Path $TmpDir "zenko-browser.exe"
    & $Exe --install-desktop @args
} finally {
    Remove-Item -Path $TmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
