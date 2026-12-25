"""How the window of the Mac's disk image looks. tools/pack.py runs dmgbuild with it."""
from pathlib import Path

app = defines["app"]  # noqa: F821, from dmgbuild
here = Path(defines["here"])  # noqa: F821
format = "UDZO"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = str(here / "kestrel.icns")
# It finds back@2x.png by itself.
background = str(here / "back.png")
window_rect = ((200, 200), (660, 420))
default_view = "icon-view"
show_status_bar = show_tab_view = show_toolbar = show_pathbar = show_sidebar = False
icon_size = 112
text_size = 13
icon_locations = {"Kestrel.app": (170, 200), "Applications": (490, 200)}
# No hide_extensions: its mark on the app breaks the signature, and the Finder hides .app anyway.
