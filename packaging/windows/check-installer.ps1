# Install Oreyard from its installer, open it, close it and uninstall it again.
#
#   packaging\windows\check-installer.ps1 dist\Oreyard-0.1.0-Setup.exe
#
# Meant for a test machine: it installs over an Oreyard that's already there, and removes it.
param([Parameter(Mandatory)] [string] $Installer)
$ErrorActionPreference = 'Stop'

function Step($name, [scriptblock] $do) {
    & $do
    Write-Output "ok: $name"
}

# Runs a program and waits for it to end well.
function Run($program, [string[]] $options) {
    $process = Start-Process $program $options -PassThru
    if (-not $process.WaitForExit(180000)) { throw "$program takes too long" }
    if ($process.ExitCode -ne 0) { throw "$program failed ($($process.ExitCode))" }
}

$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART'
$folder = "$env:LOCALAPPDATA\Programs\Oreyard"
$shortcut = "$([Environment]::GetFolderPath('Programs'))\Oreyard.lnk"

Step 'it installs' {
    Run (Resolve-Path $Installer).ProviderPath $quiet
    foreach ($file in "$folder\Oreyard.exe", "$folder\LICENSE.txt", "$folder\THIRD-PARTY-LICENSES.txt", $shortcut) {
        if (-not (Test-Path $file)) { throw "no $file" }
    }
}

Step 'its window opens' {
    $script:app = Start-Process "$folder\Oreyard.exe" -PassThru
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep 1
        $app.Refresh()
        if ($app.HasExited) { throw "it ended by itself ($($app.ExitCode))" }
        if ($app.MainWindowTitle -eq 'Oreyard') { break }
    }
    if ($app.MainWindowTitle -ne 'Oreyard') { throw 'no window after a minute' }
    # Long enough to draw a few pictures, in case that's what breaks.
    Start-Sleep 5
    $app.Refresh()
    if ($app.HasExited) { throw "it ended by itself ($($app.ExitCode))" }
    if (-not $app.Responding) { throw 'it hangs' }
}

Step 'closing the window ends it' {
    $null = $app.CloseMainWindow()
    if (-not $app.WaitForExit(20000)) { throw 'it is still there' }
}

Step 'it uninstalls' {
    Run "$folder\unins000.exe" $quiet
    # The uninstaller finishes in a copy of itself, after the one just waited for.
    for ($i = 0; $i -lt 30 -and (Test-Path $folder); $i++) { Start-Sleep 1 }
    if (Test-Path "$folder\Oreyard.exe") { throw "$folder is still there" }
    if (Test-Path $shortcut) { throw "$shortcut is still there" }
}
