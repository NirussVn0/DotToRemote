#Requires -Version 5.1
<#
.SYNOPSIS
Installs a trusted, local dotrm.exe for the current user.
.PARAMETER Artifact
Path to the matching Windows x64 or ARM64 dotrm.exe. Defaults to the file
next to this script. The installer checks the header without running it.
.PARAMETER InstallDir
Destination directory. Defaults to %LOCALAPPDATA%\Programs\DotToRemote.
Use a trusted, non-shared directory you control. An upgrade keeps the
replaced binary as dotrm.exe.previous; pass it as Artifact to roll back.
The script does not download an artifact, elevate, or change PATH.
.PARAMETER Sha256
Optional 64-digit SHA-256 digest, obtained separately from a trusted source.
.EXAMPLE
.\install.ps1 .\target\release\dotrm.exe
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateNotNullOrEmpty()]
    [string] $Artifact = (Join-Path $PSScriptRoot 'dotrm.exe'),

    [ValidateNotNullOrEmpty()]
    [string] $InstallDir,

    [ValidatePattern('^[0123456789abcdefABCDEF]{64}\z')]
    [string] $Sha256
)

$ErrorActionPreference = 'Stop'

function Assert-NativeExecutable([string] $Path) {
    $architecture = $env:PROCESSOR_ARCHITEW6432
    if ([string]::IsNullOrEmpty($architecture)) {
        $architecture = $env:PROCESSOR_ARCHITECTURE
    }
    $machine = switch ($architecture) {
        'AMD64' { 0x8664 }
        'ARM64' { 0xaa64 }
        default { throw "Unsupported Windows architecture: $architecture" }
    }

    $stream = [IO.File]::OpenRead($Path)
    try {
        $reader = [IO.BinaryReader]::new($stream)
        if ($stream.Length -lt 64 -or $reader.ReadUInt16() -ne 0x5a4d) {
            throw 'Expected a Windows PE executable.'
        }
        $stream.Position = 60
        $offset = [long] $reader.ReadUInt32()
        if ($offset -lt 64 -or $offset -gt ($stream.Length - 26)) {
            throw 'Invalid PE header offset.'
        }
        $stream.Position = $offset
        if ($reader.ReadUInt32() -ne 0x4550) {
            throw 'Invalid PE signature.'
        }
        if ($reader.ReadUInt16() -ne $machine) {
            throw 'PE architecture does not match this host.'
        }
        $stream.Position = $offset + 20
        $optionalSize = $reader.ReadUInt16()
        $flags = $reader.ReadUInt16()
        if ($optionalSize -lt 2 -or ($offset + 24 + $optionalSize) -gt $stream.Length -or
            ($flags -band 0x0002) -eq 0 -or ($flags -band 0x2000) -ne 0 -or
            $reader.ReadUInt16() -ne 0x020b) {
            throw 'Expected a PE32+ executable, not a DLL or object file.'
        }
    } finally {
        $stream.Dispose()
    }
}

function Assert-Destination([string] $Path) {
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
    if ($null -ne $item -and ($item -isnot [IO.FileInfo] -or
        ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0)) {
        throw "Destination is not a regular file: $Path"
    }
}

$source = Get-Item -LiteralPath $Artifact -Force
if ($source -isnot [IO.FileInfo] -or $source.Length -eq 0) {
    throw "Missing or empty artifact: $Artifact"
}
if (-not $PSBoundParameters.ContainsKey('InstallDir')) {
    if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        throw 'LOCALAPPDATA is not set; use -InstallDir.'
    }
    $InstallDir = Join-Path (Join-Path $env:LOCALAPPDATA 'Programs') 'DotToRemote'
}
$InstallDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($InstallDir)
$directory = [IO.Directory]::CreateDirectory($InstallDir)
if (($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
    throw "Installation directory is a reparse point: $InstallDir"
}
$destination = Join-Path $InstallDir 'dotrm.exe'
$backup = "$destination.previous"
Assert-Destination $destination

$stage = Join-Path $InstallDir ('.dotrm-install-' + [Guid]::NewGuid().ToString('N'))
[void] [IO.Directory]::CreateDirectory($stage)
$candidate = Join-Path $stage 'dotrm.exe'
$installed = $false
$replacing = $false
try {
    [IO.File]::Copy($source.FullName, $candidate)
    Assert-NativeExecutable $candidate
    if ($PSBoundParameters.ContainsKey('Sha256')) {
        $actual = (Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash
        if ($actual -ine $Sha256) {
            throw 'SHA-256 digest does not match.'
        }
    }
    Assert-Destination $destination
    $replacing = [IO.File]::Exists($destination)
    if ($replacing) {
        Assert-Destination $backup
        [IO.File]::Replace($candidate, $destination, $backup)
    } else {
        [IO.File]::Move($candidate, $destination)
    }
    Assert-Destination $destination
    if (-not [IO.File]::Exists($destination)) {
        throw "Replacement did not produce a regular file at $destination"
    }
    if ($replacing) {
        Assert-Destination $backup
        if (-not [IO.File]::Exists($backup)) {
            throw "Replacement did not leave a recovery file at $backup"
        }
    }
    $installed = $true
} finally {
    if (-not $installed -and $replacing -and [IO.File]::Exists($backup)) {
        Write-Warning "Replacement did not finish. Check the recovery file at $backup"
    }
    Remove-Item -LiteralPath $stage -Recurse -Force
}

Write-Output "Installed dotrm at $destination"
if ($replacing) {
    Write-Output "Previous binary saved at $backup"
}
