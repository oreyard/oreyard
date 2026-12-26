# Install Oreyard from its installer, try the `oreyard` command, open the app, close it, install
# it again over itself (as an update does) and uninstall it.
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
$command = "$folder\bin\oreyard.cmd"

# How many times the command's folder is on the user's own PATH, as new terminals will see it.
function TimesOnPath {
    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    @("$path".Split(';') | Where-Object { $_.TrimEnd('\') -eq "$folder\bin" }).Count
}

Step 'it installs' {
    Run (Resolve-Path $Installer).ProviderPath $quiet
    foreach ($file in "$folder\Oreyard.exe", "$folder\LICENSE.txt", "$folder\THIRD-PARTY-LICENSES.txt", $command, $shortcut) {
        if (-not (Test-Path $file)) { throw "no $file" }
    }
}

Step 'the oreyard command is on the PATH once' {
    $times = TimesOnPath
    if ($times -ne 1) { throw "$folder\bin is on the PATH $times times" }
}

# The command with a (pretend) server, in a folder of its own: list it, back up its world, change
# the world, put the backup back, and delete the server. No window opens for any of it.
Step 'the oreyard command works' {
    $work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    $env:OREYARD_HOME = "$work\home"
    try {
        function Oreyard { & $command @args; if ($LASTEXITCODE -ne 0) { throw "oreyard $args failed ($LASTEXITCODE)" } }
        $server = "$env:OREYARD_HOME\servers\test"
        New-Item -ItemType Directory "$server\world" | Out-Null
        Set-Content -Encoding ascii "$server\oreyard.toml" @'
type = "paper"
version = "26.3"
memory_mb = 2048
java = 25
'@
        Set-Content -Encoding ascii "$server\world\level.dat" before
        $version = Oreyard --version
        if ($version -notmatch '^oreyard \d') { throw "--version said: $version" }
        if (-not ((Oreyard list) -match 'test')) { throw 'the server is not in the list' }
        Oreyard backup test
        Set-Content -Encoding ascii "$server\world\level.dat" after
        Oreyard restore test (Get-ChildItem "$env:OREYARD_HOME\backups\test")[0].Name --yes
        if ((Get-Content "$server\world\level.dat") -ne 'before') { throw 'the world did not come back' }
        Oreyard delete test --with-backups --yes
        if (Test-Path $server) { throw 'the server is still there' }
        # A failing command says so with its exit code. (What it prints on the error output
        # mustn't stop this script.)
        $ErrorActionPreference = 'Continue'
        $null = & $command backup nothing-here 2>$null
        $ErrorActionPreference = 'Stop'
        if ($LASTEXITCODE -ne 1) { throw "a failed command ended with $LASTEXITCODE, not 1" }
        if (Get-Process Oreyard -ErrorAction SilentlyContinue) { throw 'the app opened' }
    } finally {
        Remove-Item Env:\OREYARD_HOME
        Remove-Item -Recurse -Force $work
    }
}

# The same, typed in a console window of its own, as a person does: Oreyard.exe then joins that
# console, and output sent to a file or a pipe, or input read from one, must stay there. (Above,
# PowerShell started it without a console to join.)
Step 'the oreyard command keeps to files and pipes in a console' {
    $work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
    New-Item -ItemType Directory $work | Out-Null
    $env:OREYARD_HOME = "$work\home"
    $out = "$work\out.txt"
    # Runs one line in a new cmd window, and gives back its exit code and what went to $out.
    function InConsole([string] $line) {
        Remove-Item -ErrorAction SilentlyContinue $out
        $process = Start-Process cmd.exe "/d /s /c `"$line`"" -PassThru
        if (-not $process.WaitForExit(60000)) { throw "it takes too long: $line" }
        @{ Code = $process.ExitCode; Text = (Get-Content -Raw -ErrorAction SilentlyContinue $out) }
    }
    try {
        $run = InConsole "`"$command`" --version > `"$out`""
        if ($run.Code -ne 0 -or $run.Text -notmatch '^oreyard \d') { throw "--version > file gave $($run.Code): [$($run.Text)]" }
        $run = InConsole "`"$command`" --help | findstr new > `"$out`""
        if ($run.Code -ne 0 -or $run.Text -notmatch 'new') { throw "--help | findstr gave $($run.Code): [$($run.Text)]" }
        # With its input from NUL there's nobody to answer, so it must say so and stop.
        $run = InConsole "`"$command`" new test < NUL > `"$out`" 2>&1"
        if ($run.Code -ne 1 -or $run.Text -notmatch 'no terminal') { throw "new < NUL gave $($run.Code): [$($run.Text)]" }
        if (Get-Process Oreyard -ErrorAction SilentlyContinue) { throw 'the app opened' }
    } finally {
        Remove-Item Env:\OREYARD_HOME
        Remove-Item -Recurse -Force $work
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

Step 'installing it again, as an update does, keeps it on the PATH once' {
    Run (Resolve-Path $Installer).ProviderPath $quiet
    $times = TimesOnPath
    if ($times -ne 1) { throw "$folder\bin is on the PATH $times times" }
}

Step 'it uninstalls' {
    Run "$folder\unins000.exe" $quiet
    # The uninstaller finishes in a copy of itself, after the one just waited for.
    for ($i = 0; $i -lt 30 -and (Test-Path $folder); $i++) { Start-Sleep 1 }
    if (Test-Path "$folder\Oreyard.exe") { throw "$folder is still there" }
    if (Test-Path $command) { throw "$command is still there" }
    if (Test-Path $shortcut) { throw "$shortcut is still there" }
    if ((TimesOnPath) -ne 0) { throw "$folder\bin is still on the PATH" }
}

# Every step above stops the script if it fails. A step that checks a failing command on purpose
# leaves its exit code behind, which would fail the CI step after all of them passed.
exit 0
