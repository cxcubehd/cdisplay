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
