# Runs the real NSIS installer. Never run this on a persistent Windows account.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$InstallerPath,
    [switch]$DisposableRunner,
    [switch]$PreserveForeignProtocolValues
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (-not $DisposableRunner) { throw 'Explicit -DisposableRunner opt-in is required.' }
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or -not [Environment]::Is64BitProcess -or
    $env:CI -ne 'true' -or $env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ARCH -ne 'X64') {
    throw 'Requires a GitHub-hosted Windows x64 Actions runner. Do not override runner metadata.'
}
if (-not (Test-Path -LiteralPath $InstallerPath -PathType Leaf)) { throw "NSIS installer not found: $InstallerPath" }
$installer = Get-Item -LiteralPath $InstallerPath
if ($installer.Name -notlike '*_x64-setup.exe' -or $installer.Length -eq 0 -or
    ($installer.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Expected a non-empty, regular x64 NSIS setup.exe.'
}
if ([string]::IsNullOrWhiteSpace($env:RUNNER_TEMP) -or -not (Test-Path -LiteralPath $env:RUNNER_TEMP -PathType Container)) {
    throw 'RUNNER_TEMP must be an existing directory.'
}
$runnerTemp = Get-Item -LiteralPath $env:RUNNER_TEMP -Force
if ($runnerTemp.FullName -notmatch '^[A-Za-z]:\\' -or
    ($runnerTemp.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'RUNNER_TEMP must be a local, non-reparse filesystem directory.'
}

$product = 'Fusion Launcher'
$uninstallRoot = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
$userUninstallKey = "HKCU:\$uninstallRoot\$product"
$userProtocolKey = 'HKCU:\Software\Classes\fusion'
$protocolCommandKey = "$userProtocolKey\shell\open\command"
$foreignProtocolValue = 'FusionInstallerSmoke.ForeignValue'
$ipcFile = Join-Path $env:LOCALAPPDATA 'FusionLauncher\deep-link-ipc.json'
$startMenu = [Environment]::GetFolderPath('Programs')
$desktop = [Environment]::GetFolderPath('DesktopDirectory')
if (-not $startMenu -or -not $desktop) { throw 'Runner Windows profile has no Start Menu or desktop path.' }
$desktopLink = Join-Path $desktop "$product.lnk"

function Get-StartMenuLinks([string]$Root) {
    if ($Root -and (Test-Path -LiteralPath $Root -PathType Container)) {
        Get-ChildItem -LiteralPath $Root -Filter "$product.lnk" -Recurse -File -Force
    }
}

function Stop-StartedProcess([Diagnostics.Process]$Process, [switch]$Graceful) {
    if ($Process.HasExited) { return }
    if ($Graceful -and $Process.CloseMainWindow() -and $Process.WaitForExit(5000)) { return }
    $Process.Refresh()
    if (-not $Process.HasExited) { $Process.Kill() }
    if (-not $Process.WaitForExit(10000)) { throw "Could not stop PID $($Process.Id)." }
}

function Invoke-CheckedProcess([string]$File, [string]$Arguments, [int]$TimeoutSeconds, [string]$Label) {
    Write-Host "Running $Label (timeout: ${TimeoutSeconds}s)"
    $proc = Start-Process -FilePath $File -ArgumentList $Arguments -WorkingDirectory $scratch -PassThru
    try {
        if (-not $proc.WaitForExit($TimeoutSeconds * 1000)) { throw "$Label timed out after ${TimeoutSeconds}s." }
        if ($proc.ExitCode -ne 0) { throw "$Label exited with code $($proc.ExitCode)." }
    } finally {
        try { Stop-StartedProcess $proc } finally { $proc.Dispose() }
    }
}

# Refuse to reuse/remove an installed app or replace somebody else's protocol handler.
foreach ($key in $userProtocolKey, 'Registry::HKEY_CLASSES_ROOT\fusion', 'HKLM:\Software\Classes\fusion',
    'HKLM:\Software\WOW6432Node\Classes\fusion') {
    if (Test-Path -LiteralPath $key) { throw "Runner is not clean: fusion protocol key exists: $key" }
}
foreach ($root in "HKCU:\$uninstallRoot", "HKLM:\$uninstallRoot", 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall') {
    if (Test-Path -LiteralPath $root) {
        foreach ($key in Get-ChildItem -LiteralPath $root) {
            # MSI entries can be GUID-named, so check DisplayName as well as the NSIS key name.
            if ($key.PSChildName -in $product, 'RetroHydra', 'app.fusion.launcher' -or
                $key.GetValue('DisplayName', '') -match '^(Fusion Launcher|RetroHydra)(?:$|[ (])') {
                throw "Runner is not clean: Fusion/RetroHydra uninstall entry exists ($($key.PSChildName))."
            }
        }
    }
}
if (Get-Process | Where-Object { $_.ProcessName -in 'fusion-launcher', 'Fusion Launcher', 'retrohydra', 'fusion-torrent' }) {
    throw 'Runner is not clean: a Fusion/RetroHydra process is already running.'
}
foreach ($dir in $env:LOCALAPPDATA, $env:APPDATA) {
    if (-not $dir -or -not (Test-Path -LiteralPath $dir -PathType Container)) { throw 'Runner app-data directory is missing.' }
    foreach ($name in $product, 'app.fusion.launcher', 'FusionLauncher', 'RetroHydra', 'app.retrohydra.launcher', 'com.retrohydra.launcher') {
        if (Test-Path -LiteralPath (Join-Path $dir $name)) { throw "Runner is not clean: existing Fusion/RetroHydra profile or install ($name)." }
    }
}
if ((Test-Path -LiteralPath $desktopLink) -or @(Get-StartMenuLinks $startMenu).Count -or
    @(Get-StartMenuLinks ([Environment]::GetFolderPath('CommonPrograms'))).Count) {
    throw 'Runner is not clean: a Fusion Launcher shortcut already exists.'
}
if ((Test-Path Env:FUSION_LAUNCHER_PACKAGE_SMOKE) -or (Test-Path Env:RETROHYDRA_PACKAGE_SMOKE)) {
    throw 'Package-smoke environment flags must be absent for native startup.'
}

$scratch = Join-Path $runnerTemp.FullName "fusion-installer-smoke-$([guid]::NewGuid().ToString('N'))"
$installDir = Join-Path $scratch 'Fusion Launcher'
$appExe = Join-Path $installDir 'fusion-launcher.exe'
$sidecar = Join-Path $installDir 'fusion-torrent.exe'
$uninstaller = Join-Path $installDir 'uninstall.exe'
$app = $null
$failures = @()
New-Item -ItemType Directory -Path $scratch | Out-Null
try {
    # NSIS /D= must be last and the path must not be quoted, even with spaces.
    Write-Host "NSIS SHA-256: $((Get-FileHash -LiteralPath $installer.FullName -Algorithm SHA256).Hash)"
    Invoke-CheckedProcess $installer.FullName "/S /D=$installDir" 180 'silent NSIS install'
    foreach ($file in $appExe, $sidecar, $uninstaller) {
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing installed file: $file" }
    }
    $entry = Get-Item -LiteralPath $userUninstallKey
    if ($entry.GetValue('InstallLocation', '').Trim('"') -ne $installDir -or
        $entry.GetValue('UninstallString', '') -ne ('"{0}"' -f $uninstaller)) {
        throw 'HKCU uninstall entry does not point to the isolated install.'
    }
    $links = @(Get-StartMenuLinks $startMenu)
    if ($links.Count -ne 1) { throw "Expected one current-user Start Menu shortcut; found $($links.Count)." }
    $shell = New-Object -ComObject WScript.Shell
    if ($shell.CreateShortcut($links[0].FullName).TargetPath -ne $appExe) { throw 'Start Menu shortcut points to the wrong executable.' }
    Write-Host 'PASS: installed launcher, sidecar, HKCU uninstall entry and Start Menu shortcut'
    $protocol = Get-Item -LiteralPath $userProtocolKey
    $command = Get-Item -LiteralPath "$userProtocolKey\shell\open\command"
    if ('URL Protocol' -notin $protocol.GetValueNames() -or $command.GetValue('') -ne ('"{0}" "%1"' -f $appExe)) {
        throw 'NSIS did not register the exact fusion:// handler before first launch.'
    }
    Invoke-CheckedProcess $sidecar '--help' 45 'installed sidecar --help'

    $app = Start-Process -FilePath $appExe -WorkingDirectory $installDir -PassThru
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    $ready = $false
    while ($deadline.Elapsed.TotalSeconds -lt 60) {
        if ($app.HasExited) { throw "Installed launcher exited before startup (code $($app.ExitCode))." }
        if (Test-Path -LiteralPath $ipcFile -PathType Leaf) {
            # The app publishes this marker atomically after native initialization. Never log its contents.
            $marker = Get-Content -LiteralPath $ipcFile -Raw | ConvertFrom-Json
            if ($marker.pid -ne $app.Id -or $marker.port -le 0) { throw 'Unexpected native startup IPC marker.' }
            $ready = $true
            break
        }
        Start-Sleep -Milliseconds 250
    }
    if (-not $ready) { throw 'Installed launcher did not write its native startup marker within 60s.' }
    if ($app.HasExited) { throw "Installed launcher exited during startup (code $($app.ExitCode))." }
    $protocol = Get-Item -LiteralPath $userProtocolKey
    $command = Get-Item -LiteralPath "$userProtocolKey\shell\open\command"
    if ('URL Protocol' -notin $protocol.GetValueNames() -or $command.GetValue('') -ne ('"{0}" "%1"' -f $appExe)) {
        throw 'fusion:// handler is not registered for the installed executable.'
    }
    if ($PreserveForeignProtocolValues) {
        # Simulate another application storing data beside the handler, not replacing it.
        New-ItemProperty -LiteralPath $protocolCommandKey -Name $foreignProtocolValue -Value 'keep-me' | Out-Null
    }
    Write-Host 'PASS: native launcher startup (own IPC PID), current-user fusion:// registration'
} catch {
    $failures += $_.Exception.Message
} finally {
    try {
        if ($app) { try { Stop-StartedProcess $app -Graceful } finally { $app.Dispose() } }
    } catch { $failures += "Stopping launcher: $($_.Exception.Message)" }
    try {
        if (Test-Path -LiteralPath $uninstaller -PathType Leaf) {
            # Run a copy with _?= so we wait on the actual uninstaller and it can delete the installed copy.
            $uninstallerCopy = Join-Path $scratch 'uninstall-smoke.exe'
            Copy-Item -LiteralPath $uninstaller -Destination $uninstallerCopy
            Invoke-CheckedProcess $uninstallerCopy "/S _?=$installDir" 120 'silent NSIS uninstall'
        } elseif ($failures.Count -eq 0) { throw 'Installed uninstaller disappeared before execution.' }
        foreach ($remaining in $installDir, $userUninstallKey, $desktopLink) {
            if (Test-Path -LiteralPath $remaining) { $failures += "Uninstall left: $remaining" }
        }
        if ($PreserveForeignProtocolValues -and $failures.Count -eq 0) {
            $protocol = Get-Item -LiteralPath $userProtocolKey
            $command = Get-Item -LiteralPath $protocolCommandKey
            if (@($protocol.GetValueNames()).Count -ne 0 -or $null -ne $command.GetValue('') -or
                $command.GetValue($foreignProtocolValue) -cne 'keep-me') {
                $failures += 'Uninstall did not remove only the owned fusion:// values.'
            }
        } elseif (-not $PreserveForeignProtocolValues -and (Test-Path -LiteralPath $userProtocolKey)) {
            $failures += "Uninstall left: $userProtocolKey"
        }
        if (@(Get-StartMenuLinks $startMenu).Count) { $failures += 'Uninstall left a Fusion Launcher Start Menu shortcut.' }
    } catch { $failures += "Uninstall: $($_.Exception.Message)" }
    # No recursive cleanup or manual registry edits: they would hide uninstall failures.
    # Remaining files and app data are discarded with the hosted VM.
}
if ($failures.Count) { throw ($failures -join "`n") }
Write-Host 'PASS: NSIS uninstall removed installed files, shortcuts, HKCU uninstall entry and fusion:// registration'
