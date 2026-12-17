$ErrorActionPreference = 'Stop'
$toolsDir = Split-Path -Parent $MyInvocation.MyCommand.Definition
$packageArgs = @{
  packageName    = 'pmd-lang'
  unzipLocation  = $toolsDir
  url64bit       = 'https://github.com/PMD-Lang/pmd/releases/download/v1.0.28/pmd-1.0.28-windows-x86_64.zip'
  checksum64     = '83dcffb6520666f35bc6b1432086a3c471418f2dab502f4e986d50effe7368f1'
  checksumType64 = 'sha256'
}
Install-ChocolateyZipPackage @packageArgs
