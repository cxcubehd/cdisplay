# Build

## macOS

You need macOS 14 or later and the Xcode command line tools. If you don't have the tools, install them with `xcode-select --install`.

    git clone https://github.com/cxcubehd/cdisplay
    cd cdisplay/macos
    make install

| Command | What it does |
| --- | --- |
| `make app` | Builds `build/cdisplay.app`. |
| `make run` | Builds the app and opens it. |
| `make install` | Builds the app and copies it to Applications. |
| `make icon` | Regenerates `AppIcon.icns` from `assets/icon.svg`. |

## Windows

You need Windows 10 or later, [Rust](https://rustup.rs) 1.95 or later with the Visual Studio C++ build tools, and the [Windows App Runtime](https://aka.ms/windowsappsdk/2.6/2.6.4/windowsappruntimeinstall-x64.exe).

    git clone https://github.com/cxcubehd/cdisplay
    cd cdisplay\windows
    cargo run --release

The app is built for 64-bit Intel and AMD PCs. On another kind of PC, run `rustup target add x86_64-pc-windows-msvc` first.

Windows keeps settings only for an installed package, so a build that runs this way saves no options.

To make the package, you also need the Windows SDK, which comes with the build tools.

| Command | What it does |
| --- | --- |
| `.\package.ps1` | Builds `build\cdisplay.msix`, unsigned. |
| `.\package.ps1 -Certificate cdisplay.pfx -Password secret` | Builds the package, signs it, and writes `build\cdisplay.cer` for the people who install it. |
| `Add-AppxPackage -Register build\package\AppxManifest.xml` | Installs the unsigned build. Windows allows this in developer mode. |

Windows installs a package only if it trusts the certificate the package is signed with. These commands make a certificate and save it as `cdisplay.pfx`. The subject has to match the publisher in `AppxManifest.xml`.

    $certificate = New-SelfSignedCertificate -Type Custom -Subject "CN=cxcubehd" -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
    Export-PfxCertificate $certificate cdisplay.pfx -Password (ConvertTo-SecureString secret -AsPlainText -Force)

CI signs the package if the repository has two secrets. `WINDOWS_CERTIFICATE` holds the pfx file in Base64, and `WINDOWS_CERTIFICATE_PASSWORD` holds its password.
