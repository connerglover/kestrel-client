# Kestrel brand

Approved by the owner on 2026-12-24: pixels everywhere, with smooth letters for sentences. The launcher's and the game's menus use its colors, letters and icons since that day.

- `Kestrel-guidelines.pdf`: all the rules, 43 pages.
- `logo/`: the bird in three pixel cuts, the full logo and the app icon. Enlarge them only in whole steps.
- `icons/`: sixteen icons on a 16 by 16 grid. They take the color of the text around them.
- `tokens/`: colors, corners and spacing as CSS and JSON.
- `fonts/`: Jersey 10 and 15 for names and numbers, Manrope for sentences. Both are under the SIL Open Font License.
- `source/`: what everything above is made from. `scene.js` draws the flight at any time of day.

To make it all again, change the files in `source/` and run `python branding/source/make.py`. It needs fonttools, pillow and playwright, and it stops when something runs off a page.
