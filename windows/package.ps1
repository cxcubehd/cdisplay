# Builds cdisplay and packs it into build\cdisplay.msix.
# With -Certificate, signs the package and writes the certificate's public part to build\cdisplay.cer.

param(
    # A .pfx file whose subject is the publisher in AppxManifest.xml.
    [string]$Certificate,
    [string]$Password
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

# Runs a tool and stops the script if the tool fails.
function Invoke-Tool($tool) {
    & $tool @args
    if ($LASTEXITCODE) { throw "$tool failed." }
}

# The packaging tools come with the Windows SDK. This picks the newest one.
$sdk = "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64"
$tools = Get-Item $sdk | Sort-Object FullName | Select-Object -Last 1
if (-not $tools) { throw "The Windows SDK is not installed." }

Invoke-Tool cargo build --release
$built = "target\x86_64-pc-windows-msvc\release"
$version = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages[0].version

# The folder that becomes the package.
$package = "build\package"
Remove-Item build -Recurse -Force -ErrorAction Ignore
New-Item $package\assets -ItemType Directory | Out-Null
Copy-Item $built\cdisplay.exe, $built\cdisplay.ico $package
Copy-Item assets\*.png $package\assets

$manifest = [xml](Get-Content AppxManifest.xml)
$manifest.Package.Identity.Version = "$version.0"
$manifest.Save("$PWD\$package\AppxManifest.xml")

# Indexes the logos, so that Windows finds the size it needs.
# The default settings split the index into several files, which only works for a bundle of packages.
Invoke-Tool $tools\makepri.exe createconfig /cf build\priconfig.xml /dq en-US /o
$index = [xml](Get-Content build\priconfig.xml)
$index.resources.RemoveChild($index.resources["packaging"]) | Out-Null
$index.Save("$PWD\build\priconfig.xml")
Invoke-Tool $tools\makepri.exe new /pr $package /cf build\priconfig.xml /mn $package\AppxManifest.xml /of $package\resources.pri /o

Invoke-Tool $tools\makeappx.exe pack /o /h SHA256 /d $package /p build\cdisplay.msix

if ($Certificate) {
    $key = if ($Password) { "/f", $Certificate, "/p", $Password } else { "/f", $Certificate }
    Invoke-Tool $tools\signtool.exe sign /fd SHA256 @key /tr http://timestamp.digicert.com /td SHA256 build\cdisplay.msix
    $signer = (Get-AuthenticodeSignature build\cdisplay.msix).SignerCertificate
    Export-Certificate -Cert $signer -FilePath build\cdisplay.cer | Out-Null
}
