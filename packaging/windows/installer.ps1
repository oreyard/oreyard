# Pack a built Oreyard Desktop into a Windows installer.
#
#   packaging\windows\installer.ps1 target\release\oreyard-desktop.exe 0.1.0 dist
#
# Needs nothing but the internet, for Inno Setup (https://jrsoftware.org).
param(
    [Parameter(Mandatory)] [string] $Program,
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'

$Program = (Resolve-Path $Program).ProviderPath
New-Item -Force -ItemType Directory $Out | Out-Null
$Out = (Resolve-Path $Out).ProviderPath

# Inno Setup makes the installer. This exact version, checked before it's run, and kept out of
# the way of any other on this PC.
$inno = "$env:LOCALAPPDATA\oreyard-build\inno-setup-7.1.1"
if (-not (Test-Path "$inno\ISCC.exe")) {
    $setup = "$env:TEMP\innosetup-7.1.1-x64.exe"
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = 'Tls12'
    Invoke-WebRequest -UseBasicParsing -OutFile $setup `
        'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'
    if ((Get-FileHash $setup).Hash -ne '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0') {
        throw 'the downloaded Inno Setup is not the one expected'
    }
    Start-Process -Wait $setup '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER',
        '/PORTABLE=1', "/DIR=`"$inno`""
    Remove-Item $setup
    if (-not (Test-Path "$inno\ISCC.exe")) { throw "Inno Setup didn't install" }
}

& "$inno\ISCC.exe" /Qp "/DProgram=$Program" "/DVersion=$Version" "/DOut=$Out" "$PSScriptRoot\oreyard.iss"
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed ($LASTEXITCODE)" }
$installer = Get-Item "$Out\Oreyard-$Version-Setup.exe"
'Made {0} ({1:N0} MB)' -f $installer.Name, ($installer.Length / 1MB)
