# Install Pmd on Windows.
#
#   .\install.ps1                  download Pmd 1.0.28 from GitHub
#                                  Releases and install to
#                                  $env:LOCALAPPDATA\Programs\pmd
#   .\install.ps1 -Prefix C:\pmd   choose the install directory
#   $env:PMD_VERSION = "1.0.28"    pin a version
#
# The release zip is verified against the published SHA256SUMS
# before anything is installed. Read this script before running
# it, as with any installer.
param([string]$Prefix = "$env:LOCALAPPDATA\Programs\pmd")
$ErrorActionPreference = "Stop"
$Version = if ($env:PMD_VERSION) { $env:PMD_VERSION } else { "1.0.28" }
$Asset = "pmd-$Version-windows-x86_64.zip"
$Base = "https://github.com/PMD-Lang/pmd/releases/download/v$Version"
$Tmp = Join-Path ([IO.Path]::GetTempPath()) ("pmd-install-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $Tmp | Out-Null
try {
    Write-Host "downloading $Base/$Asset"
    Invoke-WebRequest "$Base/$Asset" -OutFile "$Tmp\$Asset"
    Invoke-WebRequest "$Base/SHA256SUMS" -OutFile "$Tmp\SHA256SUMS"
    $Expected = (Get-Content "$Tmp\SHA256SUMS" |
        Where-Object { $_ -match [regex]::Escape($Asset) } |
        ForEach-Object { ($_ -split '\s+')[0] })
    if (-not $Expected) { throw "SHA256SUMS has no entry for $Asset" }
    $Actual = (Get-FileHash "$Tmp\$Asset" -Algorithm SHA256).Hash.ToLower()
    if ($Actual -ne $Expected.ToLower()) {
        throw "checksum mismatch for $Asset (expected $Expected, got $Actual)"
    }
    Expand-Archive "$Tmp\$Asset" -DestinationPath $Tmp
    $Exe = Get-ChildItem $Tmp -Recurse -Filter pmd.exe | Select-Object -First 1
    if (-not $Exe) { throw "pmd.exe not found in $Asset" }
    New-Item -ItemType Directory -Force -Path $Prefix | Out-Null
    Copy-Item $Exe.FullName "$Prefix\pmd.exe" -Force
    Write-Host "installed $(& "$Prefix\pmd.exe" --version) -> $Prefix\pmd.exe"
    if (($env:PATH -split ';') -notcontains $Prefix) {
        Write-Host "note: $Prefix is not on your PATH; add it with:"
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', `"$Prefix;`$env:Path`", 'User')"
    }
} finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}
