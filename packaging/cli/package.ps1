# Pack a built `oreyard.exe` for download, with its licence, its README and what's new (and
# what was new while it had its own repository).
#
#   packaging\cli\package.ps1 target\release\oreyard.exe v0.1.0 dist
param(
    [Parameter(Mandatory)] [string] $Program,
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'

$name = "oreyard-$Version-windows-x86_64"
$top = Split-Path (Split-Path $PSScriptRoot)
$work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -Force -ItemType Directory $Out, "$work\$name" | Out-Null
try {
    Copy-Item $Program "$work\$name\oreyard.exe"
    Copy-Item "$top\crates\oreyard-cli\README.md" "$work\$name\"
    'CHANGELOG.md', 'LICENSE', 'THIRD-PARTY-LICENSES.txt' |
        ForEach-Object { Copy-Item "$top\$_" "$work\$name\" }
    Copy-Item "$top\crates\oreyard-cli\CHANGELOG.md" "$work\$name\CHANGELOG-until-0.1.9.md"
    Compress-Archive -Force "$work\$name" "$Out\$name.zip"
} finally {
    Remove-Item -Recurse -Force $work
}
'Made {0}.zip ({1:N1} MB)' -f $name, ((Get-Item "$Out\$name.zip").Length / 1MB)
