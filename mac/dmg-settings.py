# The installer window, for dmgbuild. scripts/make-dmg.sh runs it from the top folder.
files = ["dist/samo.app"]
symlinks = {"Applications": "/Applications"}
icon = "dist/samo.app/Contents/Resources/samo.icns"  # of the opened disk
background = "mac/icon/dmg.png"  # and dmg@2x.png next to it
window_rect = ((240, 240), (640, 400))
icon_size = 128
text_size = 13
icon_locations = {"samo.app": (170, 200), "Applications": (470, 200)}
format = "ULFO"
