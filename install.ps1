[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [switch]$InstallPrerequisites,
    [switch]$InstallMediaTools,
    [switch]$NoModifyPath
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($env:OS -ne 'Windows_NT') {
    throw 'This installer requires Windows. Use install.sh on Linux, macOS or WSL.'
}
if (-not $env:LOCALAPPDATA) {
    throw 'LOCALAPPDATA is not set.'
}

function Get-ShellssCommand {
    param([string]$Name)
    Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
}

function Update-ShellssProcessPath {
    $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $user = [Environment]::GetEnvironmentVariable('Path', 'User')
    $cargoBin = Join-Path $HOME '.cargo\bin'
    $env:Path = (@($env:Path, $machine, $user, $cargoBin) | Where-Object { $_ }) -join ';'
}

if ($WhatIfPreference) {
    if ($InstallPrerequisites) {
        [void]$PSCmdlet.ShouldProcess('Rust and Visual Studio C++ Build Tools', 'Install missing prerequisites with winget')
    }
    if ($InstallMediaTools) {
        [void]$PSCmdlet.ShouldProcess('yt-dlp, FFmpeg and Deno', 'Install missing media tools with winget')
    }
    [void]$PSCmdlet.ShouldProcess((Join-Path $env:LOCALAPPDATA 'shellss'), 'Build and install shellss, create missing configuration and update PATH as requested')
    return
}

if ($InstallPrerequisites) {
    $vswherePath = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $hasVcTools = $false
    if (Test-Path -LiteralPath $vswherePath) {
        $hasVcTools = [bool](& $vswherePath -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath)
    }
    $prerequisites = @()
    if (-not (Get-ShellssCommand 'rustc') -or -not (Get-ShellssCommand 'cargo')) {
        $prerequisites += @{ Package = 'Rustlang.Rustup'; Override = $null }
    }
    if (-not $hasVcTools) {
        $prerequisites += @{
            Package = 'Microsoft.VisualStudio.2022.BuildTools'
            Override = '--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'
        }
    }
    foreach ($item in $prerequisites) {
        if ($PSCmdlet.ShouldProcess($item.Package, 'Install prerequisite with winget')) {
            $winget = Get-ShellssCommand 'winget'
            if (-not $winget) { throw 'winget is required for -InstallPrerequisites.' }
            $arguments = @('install', '--id', $item.Package, '--exact', '--accept-package-agreements', '--accept-source-agreements')
            if ($item.Override) { $arguments += @('--override', $item.Override) }
            & $winget.Source @arguments
            if ($LASTEXITCODE -ne 0) { throw "winget failed for $($item.Package)." }
            Update-ShellssProcessPath
        }
    }
    $rustup = Get-ShellssCommand 'rustup'
    $rustcCheck = Get-ShellssCommand 'rustc'
    if ($rustup -and $rustcCheck) {
        & $rustcCheck.Source --version 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0 -and $PSCmdlet.ShouldProcess('Rust stable', 'Set the default Rust toolchain')) {
            & $rustup.Source default stable
            if ($LASTEXITCODE -ne 0) { throw 'Could not initialize the Rust toolchain.' }
        }
    }
}

$rustc = Get-ShellssCommand 'rustc'
$cargo = Get-ShellssCommand 'cargo'
if (-not $rustc -or -not $cargo) {
    throw 'Rust and Cargo are required. Install Rust from https://rust-lang.org/tools/install/ and reopen PowerShell.'
}
$version = & $rustc.Source --version
if ($LASTEXITCODE -ne 0 -or $version -notmatch '^rustc (\d+)\.(\d+)') {
    throw 'Could not determine the Rust version.'
}
if ([version]("$($Matches[1]).$($Matches[2])") -lt [version]'1.85') {
    throw 'Rust 1.85 or newer is required. Run rustup update.'
}

$details = & $rustc.Source -vV
if ($LASTEXITCODE -ne 0) { throw 'Could not inspect the Rust toolchain.' }
if ($details -match '^host: .*msvc$') {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $vc = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if (-not $vc) {
            throw 'Install Visual Studio Build Tools with the Desktop development with C++ workload and Windows SDK.'
        }
    } else {
        Write-Warning 'Visual Studio C++ Build Tools were not detected. Install them if the Rust build fails to link.'
    }
}

if ($InstallMediaTools) {
    $tools = @(
        @{ Command = 'yt-dlp'; Package = 'yt-dlp.yt-dlp' },
        @{ Command = 'ffmpeg'; Package = 'Gyan.FFmpeg' },
        @{ Command = 'deno'; Package = 'DenoLand.Deno' }
    )
    foreach ($tool in $tools) {
        if (Get-ShellssCommand $tool.Command) { continue }
        if ($PSCmdlet.ShouldProcess($tool.Package, 'Install with winget')) {
            $winget = Get-ShellssCommand 'winget'
            if (-not $winget) { throw 'winget is required for -InstallMediaTools.' }
            & $winget.Source install --id $tool.Package --exact --accept-package-agreements --accept-source-agreements
            if ($LASTEXITCODE -ne 0) { throw "winget failed for $($tool.Package)." }
            Update-ShellssProcessPath
        }
    }
}

$installRoot = Join-Path $env:LOCALAPPDATA 'shellss'
$binDir = Join-Path $installRoot 'bin'
$configDir = Join-Path $HOME '.config\shellss'
$configFile = Join-Path $configDir 'config.toml'

if (-not $PSCmdlet.ShouldProcess($installRoot, 'Build and install shellss, create missing configuration and update PATH as requested')) {
    return
}

& $cargo.Source install --path $PSScriptRoot --locked --force --root $installRoot
if ($LASTEXITCODE -ne 0) {
    throw 'Cargo installation failed. Check the build output and close any running shellss process before retrying.'
}

if (-not (Test-Path -LiteralPath $configFile)) {
    $music = [Environment]::GetFolderPath('MyMusic')
    $documents = [Environment]::GetFolderPath('MyDocuments')
    if (-not $music) { $music = Join-Path $HOME 'Music' }
    if (-not $documents) { $documents = Join-Path $HOME 'Documents' }
    $music = (Join-Path $music 'shellss').Replace('\', '/')
    $videos = (Join-Path $documents 'shellss\Videos').Replace('\', '/')
    $cache = (Join-Path $installRoot 'cache').Replace('\', '/')
    $example = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'config.example.toml'))
    $example = $example.Replace('"~/Music/shellss"', (ConvertTo-Json $music -Compress))
    $example = $example.Replace('"~/Documents/shellss/Videos"', (ConvertTo-Json $videos -Compress))
    $example = $example.Replace('"~/.cache/shellss"', (ConvertTo-Json $cache -Compress))
    [IO.Directory]::CreateDirectory($configDir) | Out-Null
    $stream = [IO.File]::Open($configFile, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try {
        $writer = [IO.StreamWriter]::new($stream, [Text.UTF8Encoding]::new($false))
        try { $writer.Write($example) } finally { $writer.Dispose() }
    } finally { $stream.Dispose() }
}

if (-not $NoModifyPath) {
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    $entries = @($userPath -split ';' | Where-Object { $_ })
    $otherEntries = @($entries | Where-Object { $_.TrimEnd('\', '/') -ine $binDir.TrimEnd('\', '/') })
    $newPath = (@($binDir) + $otherEntries) -join ';'
    if ($newPath -ne $userPath) {
        [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    }
    $processEntries = @(($env:Path -split ';') | Where-Object {
        $_ -and $_.TrimEnd('\', '/') -ine $binDir.TrimEnd('\', '/')
    })
    $env:Path = (@($binDir) + $processEntries) -join ';'
}

foreach ($tool in @('yt-dlp', 'ffmpeg', 'deno')) {
    if (-not (Get-ShellssCommand $tool)) {
        Write-Warning "$tool was not found. Use -InstallMediaTools for YouTube playback and downloads."
    }
}
Write-Host "Installed: $(Join-Path $binDir 'shellss.exe')"
Write-Host "Configuration: $configFile"
if ($NoModifyPath) {
    Write-Host "Run the executable by its full path: $(Join-Path $binDir 'shellss.exe')"
} else {
    Write-Host 'Open a new PowerShell window and run shellss.'
}
