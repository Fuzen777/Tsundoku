<#
.SYNOPSIS
Sets libtorrent up on a build machine, for tsundoku-libtorrent (the torrent engine's bridge) to build against.

.DESCRIPTION
Puts vcpkg at the commit tsundoku\libtorrent\vcpkg\pins.json pins in a folder of its own, outside the repository and off
C:, then installs libtorrent[core] (without WebTorrent) for the x64-windows-static-md triplet: static libraries with the
dynamic CRT, as Rust's MSVC builds link. The triplet is the overlay in tsundoku\libtorrent\vcpkg\triplets, which leaves
the compiler out of vcpkg's ABI hashes, so a Visual Studio update doesn't rebuild everything, and builds release
libraries only. vcpkg's binary cache goes beside the folder (<Folder>-cache), never in %LOCALAPPDATA%. It never runs
`vcpkg integrate install`.

A first install builds Boost, OpenSSL and libtorrent: about 36 minutes on Fuzen-PC, then seconds from the binary cache.
Afterwards, set VCPKG_ROOT to the folder for Cargo (on Fuzen-PC, in .cargo\config.toml at the project root). In GitHub
Actions, the script sets it for the next steps itself.

.PARAMETER Folder
Where vcpkg goes, such as D:\Dev\vcpkg. A folder holding vcpkg already is used as it is when it's at the pinned commit.

.PARAMETER Update
Moves a vcpkg folder that's at another commit to the pinned one (after the pins change).

.PARAMETER DryRun
Says what vcpkg would install, and installs nothing.

.EXAMPLE
Scripts\Setup-Libtorrent.ps1 -Folder D:\Dev\vcpkg
#>
param(
    [Parameter(Mandatory)] [string] $Folder,
    [switch] $Update,
    [switch] $DryRun
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$pinsFolder = Join-Path $root 'tsundoku\libtorrent\vcpkg'
$pins = Get-Content (Join-Path $pinsFolder 'pins.json') -Raw | ConvertFrom-Json
$Folder = [IO.Path]::GetFullPath($Folder).TrimEnd('\')

# GitHub's Windows machines keep their temporary folder where they please.
if ($Folder.StartsWith('C:', [StringComparison]::OrdinalIgnoreCase) -and -not $env:GITHUB_ACTIONS) {
    throw "Put vcpkg on another drive than C: (its tools and libraries take about 3 GB): $Folder"
}
if (($Folder + '\').StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw "Put vcpkg outside the repository: $Folder is inside $root."
}

# Runs a script block with retries and backoff for transient network failures.
function Invoke-WithRetry {
    param(
        [Parameter(Mandatory)] [string] $Description,
        [Parameter(Mandatory)] [scriptblock] $Action,
        [scriptblock] $OnRetry,
        [int] $MaxAttempts = 3
    )
    for ($attempt = 1; $attempt -le $MaxAttempts; $attempt++) {
        try {
            & $Action
            return
        } catch {
            if ($attempt -ge $MaxAttempts) {
                throw
            }
            $delay = 10 * $attempt
            Write-Warning "$Description failed (attempt $attempt/$MaxAttempts): $($_.Exception.Message). Retrying in $delay seconds…"
            if ($OnRetry) { & $OnRetry }
            Start-Sleep -Seconds $delay
        }
    }
}

# vcpkg at the pinned commit.
if (-not (Test-Path (Join-Path $Folder '.git'))) {
    if ((Test-Path $Folder) -and (Get-ChildItem $Folder -Force | Select-Object -First 1)) {
        throw "$Folder isn't empty and isn't a vcpkg clone."
    }
    Write-Host "Fetching vcpkg commit $($pins.vcpkgCommit) into $Folder…"
    Invoke-WithRetry -Description "Fetching vcpkg" -Action {
        New-Item -ItemType Directory -Force -Path $Folder | Out-Null
        git -C $Folder init --quiet
        if ($LASTEXITCODE -ne 0) { throw "Couldn't initialize vcpkg folder." }
        git -C $Folder remote add origin https://github.com/microsoft/vcpkg.git
        if ($LASTEXITCODE -ne 0) { throw "Couldn't add vcpkg origin remote." }
        git -C $Folder fetch --depth 1 --quiet origin $pins.vcpkgCommit
        if ($LASTEXITCODE -ne 0) { throw "Couldn't fetch vcpkg's commit $($pins.vcpkgCommit)." }
        git -C $Folder checkout --quiet --detach FETCH_HEAD
        if ($LASTEXITCODE -ne 0) { throw "Couldn't check out vcpkg's commit $($pins.vcpkgCommit)." }
    } -OnRetry {
        if (Test-Path $Folder) { Remove-Item -Recurse -Force $Folder }
    }
} else {
    $head = (git -C $Folder rev-parse HEAD).Trim()
    if ($head -ne $pins.vcpkgCommit) {
        if (-not $Update) {
            throw "$Folder holds vcpkg at $head, not at the pinned $($pins.vcpkgCommit). Run again with -Update to move it there."
        }
        Invoke-WithRetry -Description "Updating vcpkg" -Action {
            git -C $Folder fetch --depth 1 --quiet origin $pins.vcpkgCommit
            if ($LASTEXITCODE -ne 0) { throw "Couldn't fetch vcpkg's commit $($pins.vcpkgCommit)." }
            git -C $Folder checkout --quiet --detach FETCH_HEAD
            if ($LASTEXITCODE -ne 0) { throw "Couldn't move vcpkg to $($pins.vcpkgCommit)." }
        }
    }
}
$vcpkg = Join-Path $Folder 'vcpkg.exe'
if (-not (Test-Path $vcpkg)) {
    & (Join-Path $Folder 'bootstrap-vcpkg.bat') -disableMetrics
    if ($LASTEXITCODE -ne 0) { throw "Couldn't bootstrap vcpkg." }
}

# The binary cache beside it, and no metrics.
$cache = "$Folder-cache"
New-Item -ItemType Directory -Force -Path $cache | Out-Null
$env:VCPKG_DEFAULT_BINARY_CACHE = $cache
$env:VCPKG_DISABLE_METRICS = '1'

$package = "$($pins.package):$($pins.triplet)"
$arguments = @('install', $package, "--overlay-triplets=$(Join-Path $pinsFolder 'triplets')", '--clean-after-build')
if ($DryRun) { $arguments += '--dry-run' }
$started = Get-Date
& $vcpkg @arguments
if ($LASTEXITCODE -ne 0) { throw "vcpkg couldn't install $package." }
if ($DryRun) { return }
Write-Host ("Installed in {0:N1} minutes." -f ((Get-Date) - $started).TotalMinutes)

# The versions the commit gave are the pinned ones.
$installed = & $vcpkg list --x-json | ConvertFrom-Json
foreach ($pin in $pins.versions.PSObject.Properties) {
    $entry = $installed.PSObject.Properties | Where-Object { $_.Name -eq "$($pin.Name):$($pins.triplet)" } | Select-Object -First 1
    if (-not $entry) { throw "$($pin.Name) isn't installed for $($pins.triplet)." }
    if ($entry.Value.version -ne $pin.Value) {
        throw "$($pin.Name) is $($entry.Value.version), not the pinned $($pin.Value)."
    }
}

if ($env:GITHUB_ENV) {
    "VCPKG_ROOT=$Folder" | Add-Content -Path $env:GITHUB_ENV -Encoding utf8
    Write-Host "VCPKG_ROOT is $Folder for the next steps."
} else {
    Write-Host "libtorrent is set up. Point Cargo at it: VCPKG_ROOT = `"$($Folder -replace '\\', '/')`" under [env] in .cargo\config.toml at the project root, or as an environment variable."
}
