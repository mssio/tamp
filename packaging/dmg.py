"""Finder layout in logical points. Run from the repository root via dmgbuild."""

application = "target/release/bundle/macos/Tamp.app"
files = [application]
symlinks = {"Applications": "/Applications"}
icon = application + "/Contents/Resources/icon.icns"
background = "target/install.png"
window_rect = ((160, 140), (660, 410))
icon_locations = {"Tamp.app": (166, 205), "Applications": (494, 205)}
icon_size = 96
text_size = 14
default_view = "icon-view"
show_toolbar = False
show_status_bar = False
show_pathbar = False
show_sidebar = False
