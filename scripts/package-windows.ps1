<#
.SYNOPSIS
Builds target\msix\Muxkat.msix for the Microsoft Store, or installs the same package here with -Install.

.DESCRIPTION
The three identity values are on the app's Product identity page in Partner Center.
The Store signs the package, so it is left unsigned. -Install needs Developer Mode instead.

.EXAMPLE
.\scripts\package-windows.ps1 -Install
#>
[CmdletBinding(DefaultParameterSetName = 'Store')]
param(
    [Parameter(Mandatory, ParameterSetName = 'Install')][switch]$Install,
    [Parameter(Mandatory, ParameterSetName = 'Store')][string]$IdentityName,
    [Parameter(Mandatory, ParameterSetName = 'Store')][string]$Publisher,
    [Parameter(Mandatory, ParameterSetName = 'Store')][string]$PublisherDisplayName
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$layout = Join-Path $root 'target\msix\layout'
$package = Join-Path $root 'target\msix\Muxkat.msix'

function Invoke-Tool([string]$Path, [string[]]$Arguments) {
    & $Path @Arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path $Path -Leaf) failed with exit code $LASTEXITCODE." }
}

if ((Get-Content (Join-Path $root 'Cargo.toml') -Raw) -notmatch '(?m)^version = "(\d+)\.(\d+)\.(\d+)"') {
    throw 'Cargo.toml has no version in the form 1.2.3.'
}
# The Store reserves the fourth number.
$version = "$($Matches[1]).$($Matches[2]).$($Matches[3]).0"

if ($Install) {
    $IdentityName = 'Muxkat.Dev'
    $Publisher = 'CN=Muxkat.Dev'
    $PublisherDisplayName = 'Muxkat development'
}
elseif ($Matches[1] -eq '0') {
    throw "The Store rejects versions that start with 0. Raise the version in Cargo.toml from $($Matches[0]) to 1.0.0 or later."
}

$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $sdk) { throw 'The Windows SDK is missing. Install it from the Visual Studio Installer.' }

$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @(
    # Panic messages contain source paths, which would publish the name of the user who built the package.
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$root=muxkat"
    # Windows doesn't come with vcruntime140.dll, and without it an exe that links to it can't start.
    '-Ctarget-feature=+crt-static'
) -join [char]0x1f
Push-Location $root
try { Invoke-Tool 'cargo' 'build', '--release', '--locked' }
finally {
    Pop-Location
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
}

if (Test-Path $layout) { Remove-Item $layout -Recurse -Force }
New-Item -ItemType Directory -Force $layout | Out-Null
Copy-Item (Join-Path $root 'target\release\muxkat.exe') $layout
Copy-Item (Join-Path $root 'packaging\windows\assets') $layout -Recurse
Copy-Item (Join-Path $root 'LICENSE') $layout
Invoke-Tool 'uv' 'run', '--no-project', 'python', (Join-Path $PSScriptRoot 'third-party-licenses.py'), (Join-Path $layout 'THIRD-PARTY-LICENSES.txt')

$values = @{
    IdentityName = $IdentityName
    Publisher = $Publisher
    PublisherDisplayName = $PublisherDisplayName
    Version = $version
}
$manifest = Get-Content (Join-Path $root 'packaging\windows\AppxManifest.xml') -Raw
foreach ($name in $values.Keys) {
    $manifest = $manifest.Replace("{$name}", [Security.SecurityElement]::Escape($values[$name]))
}
[IO.File]::WriteAllText((Join-Path $layout 'AppxManifest.xml'), $manifest)

# Without a resource index Windows ignores the scale and unplated variants of the icons.
$makepri = Join-Path $sdk.DirectoryName 'makepri.exe'
$config = Join-Path $root 'target\msix\priconfig.xml'
Invoke-Tool $makepri 'createconfig', '/cf', $config, '/dq', 'en-US', '/o'
# The default configuration moves the scale-200 icons to a second index that only bundles can load.
$priconfig = [xml](Get-Content $config -Raw)
$packaging = $priconfig.resources.SelectSingleNode('packaging')
if (-not $packaging) { throw "$config has no packaging element. Check what makepri createconfig writes now." }
[void]$packaging.ParentNode.RemoveChild($packaging)
$priconfig.Save($config)
Invoke-Tool $makepri 'new', '/pr', $layout, '/cf', $config, '/of', (Join-Path $layout 'resources.pri'), '/o'

if ($Install) {
    Add-AppxPackage -Register (Join-Path $layout 'AppxManifest.xml')
    Write-Host 'Installed Muxkat from target\msix\layout. Remove it with: Get-AppxPackage Muxkat.Dev | Remove-AppxPackage'
}
else {
    Invoke-Tool $sdk.FullName 'pack', '/d', $layout, '/p', $package, '/o'
    Write-Host "Built $package"
}
