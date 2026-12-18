$ErrorActionPreference = 'Stop'
$installer = Join-Path (Split-Path -Parent $PSScriptRoot) 'install.ps1'
$tokens = $null
$errors = $null
[void][System.Management.Automation.Language.Parser]::ParseFile($installer, [ref]$tokens, [ref]$errors)
if ($errors.Count -gt 0) {
    throw ($errors | ForEach-Object { $_.Message } | Out-String)
}
$before = [Environment]::GetEnvironmentVariable('Path', 'User')
& $installer -InstallPrerequisites -InstallMediaTools -WhatIf
$after = [Environment]::GetEnvironmentVariable('Path', 'User')
if ($before -ne $after) { throw 'WhatIf changed the user PATH.' }

$tempBase = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\', '/')
$temp = [IO.Path]::GetFullPath((Join-Path $tempBase ("shellss-installer-test-" + [Guid]::NewGuid().ToString('N'))))
if ([IO.Path]::GetDirectoryName($temp) -ne $tempBase) { throw 'Unexpected temporary directory.' }
$oldPath = $env:Path
$oldProfile = $env:USERPROFILE
$oldLocal = $env:LOCALAPPDATA
try {
    $tools = Join-Path $temp 'tools'
    $homeDir = Join-Path $temp 'home'
    $local = Join-Path $temp 'local'
    foreach ($dir in @($tools, $homeDir, $local)) {
        [IO.Directory]::CreateDirectory($dir) | Out-Null
    }
    @(
        '@echo off'
        'if "%~1"=="-vV" goto details'
        'echo rustc 1.85.0'
        'exit /b 0'
        ':details'
        'echo host: x86_64-pc-windows-gnu'
        'exit /b 0'
    ) | Set-Content -Encoding ASCII (Join-Path $tools 'rustc.cmd')
    @(
        '@echo off'
        'if not exist "%LOCALAPPDATA%\shellss\bin" mkdir "%LOCALAPPDATA%\shellss\bin"'
        'echo fake>"%LOCALAPPDATA%\shellss\bin\shellss.exe"'
        'exit /b 0'
    ) | Set-Content -Encoding ASCII (Join-Path $tools 'cargo.cmd')
    $env:Path = "$tools;$oldPath"
    $env:USERPROFILE = $homeDir
    $env:LOCALAPPDATA = $local
    $powershell = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $childHome = & $powershell -NoProfile -Command '[Console]::Write($HOME)'
    if ($childHome -ne $homeDir) { throw 'The test could not isolate the user home.' }
    & $powershell -NoProfile -ExecutionPolicy Bypass -File $installer -NoModifyPath
    if ($LASTEXITCODE -ne 0) { throw 'Simulated installation failed.' }
    $config = Join-Path $homeDir '.config\shellss\config.toml'
    if (-not (Test-Path -LiteralPath (Join-Path $local 'shellss\bin\shellss.exe'))) {
        throw 'The binary was not installed.'
    }
    if (-not (Test-Path -LiteralPath $config)) { throw 'The configuration was not created.' }
    [IO.File]::AppendAllText($config, "`n# preserved test marker`n")
    $original = [IO.File]::ReadAllText($config)
    & $powershell -NoProfile -ExecutionPolicy Bypass -File $installer -NoModifyPath
    if ($LASTEXITCODE -ne 0) { throw 'Simulated reinstall failed.' }
    if ([IO.File]::ReadAllText($config) -ne $original) { throw 'Reinstall changed the configuration.' }
} finally {
    $env:Path = $oldPath
    $env:USERPROFILE = $oldProfile
    $env:LOCALAPPDATA = $oldLocal
    if ((Test-Path -LiteralPath $temp) -and [IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($temp)) -eq $tempBase -and
        [IO.Path]::GetFileName($temp) -match '^shellss-installer-test-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $temp -Recurse -Force
    }
}
Write-Host 'Windows installer syntax, dry run and simulated reinstall verified.'
