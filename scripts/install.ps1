# Vanish Browser per-user installer and uninstaller (PowerShell).
#
# Install:   powershell -ExecutionPolicy Bypass -File install.ps1 [-InstallDir <path>] [-DesktopShortcut]
# Uninstall: powershell -ExecutionPolicy Bypass -File install.ps1 -Uninstall [-InstallDir <path>]
#
# Install copies the package folder (the folder that contains this script and
# VanishBrowser.exe) to the install folder, creates a Start Menu shortcut and
# registers an uninstall entry under HKCU. No administrator rights are needed.
# Use -NoShortcuts and -NoRegistry for a test install that touches only files.
#
# Uninstall removes the installed application files and the shortcuts. It does
# NOT touch %LOCALAPPDATA%\Vanish runtime folders (Vanish removes abandoned
# temporary folders at the next start) and does NOT touch user downloads.

[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\Vanish Browser'),
    [switch]$Uninstall,
    [switch]$DesktopShortcut,
    [switch]$NoShortcuts,
    [switch]$NoRegistry
)

$ErrorActionPreference = 'Stop'
$AppName = 'Vanish Browser'
$Version = '0.2.2'
$SourceDir = $PSScriptRoot
$RegKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VanishBrowser'
$StartMenuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$DesktopDir = [Environment]::GetFolderPath('Desktop')

function Remove-Shortcut([string]$Path) {
    if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path -Force }
}

function New-Shortcut([string]$Path, [string]$Target) {
    $WshShell = New-Object -ComObject WScript.Shell
    $Shortcut = $WshShell.CreateShortcut($Path)
    $Shortcut.TargetPath = $Target
    $Shortcut.WorkingDirectory = Split-Path -Parent $Target
    $Shortcut.IconLocation = "$Target,0"
    $Shortcut.Description = $AppName
    $Shortcut.Save()
}

if ($Uninstall) {
    if (-not $NoShortcuts) {
        Remove-Shortcut (Join-Path $StartMenuDir 'Vanish Browser.lnk')
        Remove-Shortcut (Join-Path $DesktopDir 'Vanish Browser.lnk')
    }
    if (-not $NoRegistry -and (Test-Path $RegKey)) {
        Remove-Item $RegKey -Recurse -Force
    }
    if (Test-Path -LiteralPath $InstallDir) {
        $resolved = (Resolve-Path -LiteralPath $InstallDir).Path
        $appExe = Join-Path $resolved 'VanishBrowser.exe'
        if (-not (Test-Path -LiteralPath $appExe)) {
            throw "Refusing to remove '$resolved': VanishBrowser.exe is not there. Remove it by hand if it is a Vanish install folder."
        }
        $running = Get-Process -Name 'VanishBrowser' -ErrorAction SilentlyContinue
        if ($running) {
            throw "Vanish Browser is running. Close it and run the uninstall again."
        }
        Remove-Item -LiteralPath $resolved -Recurse -Force
        Write-Output "Vanish Browser removed from $resolved"
    } else {
        Write-Output "Nothing to remove: $InstallDir does not exist."
    }
    Write-Output "User downloads and %LOCALAPPDATA%\Vanish were not changed."
    exit 0
}

if (-not (Test-Path -LiteralPath (Join-Path $SourceDir 'VanishBrowser.exe'))) {
    throw "VanishBrowser.exe is not in $SourceDir. Run this script from the Vanish package folder."
}
$installPath = [System.IO.Path]::GetFullPath($InstallDir)
if ($installPath.TrimEnd('\') -ieq ([System.IO.Path]::GetFullPath($SourceDir)).TrimEnd('\')) {
    throw "The package folder is already the install folder. Extract the zip elsewhere before installing."
}
$running = Get-Process -Name 'VanishBrowser' -ErrorAction SilentlyContinue
if ($running) {
    throw "Vanish Browser is running. Close it and run the install again."
}

New-Item -ItemType Directory -Force -Path $installPath | Out-Null
# Copy the package (all runtime files, licenses and this installer).
Get-ChildItem -LiteralPath $SourceDir -Force | Where-Object {
    $_.Name -ne 'portable.flag' -and $_.Name -ne 'VanishData'
} | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $installPath -Recurse -Force
}
# An installed copy is not portable: remove a stale marker in the target.
$staleMarker = Join-Path $installPath 'portable.flag'
if (Test-Path -LiteralPath $staleMarker) { Remove-Item -LiteralPath $staleMarker -Force }
$exe = Join-Path $installPath 'VanishBrowser.exe'

if (-not $NoShortcuts) {
    New-Item -ItemType Directory -Force -Path $StartMenuDir | Out-Null
    New-Shortcut (Join-Path $StartMenuDir 'Vanish Browser.lnk') $exe
    if ($DesktopShortcut) {
        New-Shortcut (Join-Path $DesktopDir 'Vanish Browser.lnk') $exe
    }
}
if (-not $NoRegistry) {
    New-Item -Path $RegKey -Force | Out-Null
    Set-ItemProperty -Path $RegKey -Name 'DisplayName' -Value "$AppName $Version"
    Set-ItemProperty -Path $RegKey -Name 'DisplayVersion' -Value $Version
    Set-ItemProperty -Path $RegKey -Name 'Publisher' -Value 'Vanish Browser Project'
    Set-ItemProperty -Path $RegKey -Name 'InstallLocation' -Value $installPath
    Set-ItemProperty -Path $RegKey -Name 'DisplayIcon' -Value $exe
    Set-ItemProperty -Path $RegKey -Name 'UninstallString' -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$installPath\install.ps1`" -Uninstall"
    Set-ItemProperty -Path $RegKey -Name 'NoModify' -Value 1 -Type DWord
    Set-ItemProperty -Path $RegKey -Name 'NoRepair' -Value 1 -Type DWord
}
Write-Output "Vanish Browser $Version installed to $installPath"
Write-Output "Start it from '$exe' or from the Start Menu shortcut."
Write-Output "Vanish keeps session data only in memory and deletes temporary runtime folders at exit or on the next start."
