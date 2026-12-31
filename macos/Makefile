APP := build/cdisplay.app

# Builds the app bundle, signed for running on this Mac.
app:
	swift build -c release
	rm -rf $(APP)
	mkdir -p $(APP)/Contents/MacOS $(APP)/Contents/Resources
	cp .build/release/cdisplay $(APP)/Contents/MacOS
	cp Info.plist $(APP)/Contents
	cp AppIcon.icns $(APP)/Contents/Resources
	codesign --force --sign - $(APP)

run: app
	open $(APP)

install: app
	rm -rf /Applications/cdisplay.app
	cp -R $(APP) /Applications

# Regenerates AppIcon.icns after ../assets/icon.svg changes.
icon:
	swift icon.swift
	iconutil -c icns build/AppIcon.iconset -o AppIcon.icns

.PHONY: app run install icon
