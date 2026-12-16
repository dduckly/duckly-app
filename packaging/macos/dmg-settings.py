# dmgbuild settings for the macOS disk image (decision 018). dmgbuild writes the Finder
# layout (.DS_Store) itself, so no Finder and no AppleScript permission are needed.
#
# scripts/dmg-macos.sh passes: -D app=<Duckly.app> -D background=<background.tiff>.
# The icon positions must match packaging/macos/make-background.py.
import os.path

app = defines["app"]  # noqa: F821 (given by dmgbuild)
background = defines["background"]  # noqa: F821

format = "UDZO"
compression_level = 9
filesystem = "HFS+"

files = [app]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(app, "Contents", "Resources", "Duckly.icns")
if not os.path.exists(icon):
    icon = None

# A small window: Duckly on the left, Applications on the right. The rectangle includes
# Finder's title bar, path bar and status bar (about 95 px on macOS 26, which shows them
# whatever the settings say), so the 520 x 320 background fills what is left.
window_rect = ((200, 120), (520, 415))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
icon_size = 112
text_size = 13
arrange_by = None
icon_locations = {
    os.path.basename(app): (130, 140),
    "Applications": (390, 140),
}
