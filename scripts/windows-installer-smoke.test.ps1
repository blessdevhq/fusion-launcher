# Non-destructive contract tests: the installer path always points to a missing file.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$scriptPath = Join-Path $PSScriptRoot 'windows-installer-smoke.ps1'
$shell = (Get-Process -Id $PID).Path
$temp = [IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))))
$missingInstaller = Join-Path $temp.FullName 'Missing_0.0.0_x64-setup.exe'

function Assert-Rejected($Name, $RunnerEnvironment, $Actions, $RunnerOs, $RunnerArch, [switch]$OptIn) {
    $env:CI = 'true'
    $env:GITHUB_ACTIONS = $Actions
    $env:RUNNER_ENVIRONMENT = $RunnerEnvironment
    $env:RUNNER_OS = $RunnerOs
    $env:RUNNER_ARCH = $RunnerArch
    $env:RUNNER_TEMP = $temp.FullName
    $argsForSmoke = @('-NoProfile', '-NonInteractive', '-File', $scriptPath, '-InstallerPath', $missingInstaller)
    if ($OptIn) { $argsForSmoke += '-DisposableRunner' }

    # Keep the expected child error as text on Windows PowerShell as well as pwsh.
    $ErrorActionPreference = 'Continue'
    $PSNativeCommandUseErrorActionPreference = $false
    $output = & $shell @argsForSmoke 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or $output -notmatch [regex]::Escape($Name)) {
        throw "Expected rejection '$Name'; got exit code ${LASTEXITCODE}: $output"
    }
    if (@(Get-ChildItem -Force -LiteralPath $temp.FullName).Count -ne 0) {
        throw 'Rejected invocation wrote to RUNNER_TEMP.'
    }
    Write-Host "PASS: $Name"
}

$originalEnv = @{}
foreach ($key in 'CI', 'GITHUB_ACTIONS', 'RUNNER_ENVIRONMENT', 'RUNNER_OS', 'RUNNER_ARCH', 'RUNNER_TEMP') {
    $originalEnv[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}
try {
    Assert-Rejected 'Explicit -DisposableRunner opt-in is required' 'github-hosted' 'true' 'Windows' 'X64'
    Assert-Rejected 'Requires a GitHub-hosted Windows x64 Actions runner' 'self-hosted' 'true' 'Windows' 'X64' -OptIn
    Assert-Rejected 'Requires a GitHub-hosted Windows x64 Actions runner' 'github-hosted' $null 'Windows' 'X64' -OptIn
    Assert-Rejected 'Requires a GitHub-hosted Windows x64 Actions runner' 'github-hosted' 'true' 'Windows' 'ARM64' -OptIn
    Assert-Rejected 'NSIS installer not found' 'github-hosted' 'true' 'Windows' 'X64' -OptIn
} finally {
    foreach ($key in $originalEnv.Keys) {
        [Environment]::SetEnvironmentVariable($key, $originalEnv[$key], 'Process')
    }
    Remove-Item -LiteralPath $temp.FullName
}
