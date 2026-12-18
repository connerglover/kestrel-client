# Offline profiles

Use the Windows development CLI to try HUD styles without signing in or starting a game. Open PowerShell 7 in the extracted package directory. For a [source build](../README.md#build-and-verify-the-windows-cli-offline), substitute `.\target\debug\kestrel.exe` for `.\kestrel.exe` from the checkout root. Check `.\kestrel.exe --help` first. Earlier packages may lack `reparent`, `displays`, `recover-display ROOT off` and selective style exchange.

## Create a profile and change its name

Choose a private local folder. Avoid network drives, shared folders and links. The following example creates a new store called `my-profiles` in the current directory. For an existing store, skip `init` and use the IDs printed by `list`. The asterisk marks the selected profile.

~~~powershell
.\kestrel.exe init my-profiles
.\kestrel.exe create my-profiles Practice 1
.\kestrel.exe list my-profiles
.\kestrel.exe rename my-profiles 2 'Practice HUD'
.\kestrel.exe select my-profiles 2
.\kestrel.exe show my-profiles
~~~

`rename ROOT ID NAME` changes the display name without changing the ID, selection, style or parent. Names must be unique ignoring case, up to 64 characters, without leading or trailing whitespace, path separators or control characters. Selection persists between runs.

## Choose which displays run

Use `displays ROOT [both|fps|keys|off]` on the selected profile. Omit the mode to print the saved choice. Specify one lowercase mode to save it for the next probe. Reading or changing the choice starts no workers and leaves the stylesheet intact.

| Mode | Built-in workers used by the probe |
|---|---|
| `both` | FPS and logical key indicators |
| `fps` | FPS only |
| `keys` | Logical key indicators only |
| `off` | The probe returns an error before GPU or worker startup and writes no image |

The [probe](../crates/cli/src/probe.rs) includes a timing chart and prints the offscreen draw rate even in `keys` mode. Only modes with the keys display use simulated W+D input.

New profiles, including children and style imports, start with `both`. Children inherit only styles. The `duplicate` command copies the source profile's current mode and resolved style. Later changes to either profile stay independent. Wait for a running probe to finish before changing the mode.

**Back up the closed store before trying a different mode if you need an older CLI.** Fresh stores and existing schema 1 stores use `both` by default. Reading the mode or saving the same choice leaves the revision unchanged. The first save of `fps`, `keys` or `off` with `displays` upgrades the [whole store](../crates/core/src/profile.rs) to schema 2. Other profiles keep `both`. Returning to `both` does not downgrade the store. Older readers that require schema 1 reject it. Use a separate pre-upgrade backup with those readers and leave the manifest intact.

~~~powershell
.\kestrel.exe displays my-profiles
.\kestrel.exe displays my-profiles fps
.\kestrel.exe probe my-profiles fps-only.bmp
.\kestrel.exe displays my-profiles both
~~~

## Try an edit and restore inheritance

Profile 2 follows profile 1 until the saved stylesheet changes. Changing an inherited sheet with `set` or `unset` saves a complete local copy for the child. The parent stays unchanged. Byte-identical edits preserve inheritance and the revision. Both commands take a HUD element ID such as `fps` or `keys` without a leading hash.

~~~powershell
.\kestrel.exe set my-profiles fps color '#FF995D'
.\kestrel.exe set my-profiles keys padding 8px
.\kestrel.exe probe my-profiles practice.bmp
.\kestrel.exe duplicate my-profiles 2 'Orange snapshot'
~~~

Choose a new BMP filename for each probe. It measures completed offscreen GPU draws. Only the final image reads pixels back, after timing ends. Confirm the duplicate succeeded before continuing. It keeps an independent snapshot and stays unselected.

`unset ROOT ID PROPERTY` removes the last matching declaration and preserves comments. An earlier declaration for the same element and property takes effect if present. Otherwise the property returns to its default. If there is no declaration to remove, the command fails without saving. In this example the child's keys padding stays at 8px.

~~~powershell
.\kestrel.exe unset my-profiles fps color
.\kestrel.exe show my-profiles
~~~

**Restoring inheritance discards the child's entire local sheet.** Use `inherit-style` to resume following future parent edits. Profiles without a parent, including duplicates and imports, cannot use this command.

~~~powershell
.\kestrel.exe inherit-style my-profiles
.\kestrel.exe show my-profiles
~~~

## Move or detach a profile

**Close the store and back up the entire profile directory first.** Older readers require the parent's ID to be lower than the child's. Moving profile 2 under profile 3 makes those readers reject the whole store. Keep the original backup for use with older builds.

Use `reparent ROOT ID PARENT|none` to change a parent by numeric ID. The profile keeps its ID, name and display preferences. Selection stays unchanged. A profile that inherits its stylesheet follows the new parent immediately. A local stylesheet stays in effect until you explicitly restore inheritance.

Check `list` for descendants before moving. **Their styles can change too** if they inherit through the moved profile. Choosing the profile itself or one of its descendants as the parent would create a cycle and is rejected.

After the previous example, profile 2 is selected and inherits from profile 1. Preview the orange snapshot's style with `show` before moving profile 2 under it. The two explicit `select` commands switch to the snapshot and back.

~~~powershell
.\kestrel.exe list my-profiles
.\kestrel.exe select my-profiles 3
.\kestrel.exe show my-profiles
.\kestrel.exe select my-profiles 2
.\kestrel.exe reparent my-profiles 2 3
.\kestrel.exe list my-profiles
.\kestrel.exe show my-profiles
~~~

To detach, use lowercase `none`. This freezes the current inherited style as a local copy. Later edits to profile 3 leave profile 2 unchanged.

~~~powershell
.\kestrel.exe reparent my-profiles 2 none
.\kestrel.exe list my-profiles
.\kestrel.exe show my-profiles
~~~

## Preview and import a style

For a file, run `.\kestrel.exe review-style my-profiles Shared hud.json fps` to review the FPS style. Choose a local file in a private directory. On Unix, use a private file with access restricted to its owner. Type `import` and press Enter to create a separate profile, or press Enter alone to cancel. The [review](../crates/core/src/profile.rs) keeps the original bytes and the profile revision in memory. It holds no lock during review. A changed file or manifest detected at commit requires a fresh preview. Only the reviewed data can be committed. External writers can still change the source after the comparison.

Choose one lowercase selector, `fps` or `keys`, as the last argument to share just one display's style. Omit the selector to use every included style. These selectors control exchanged style data. The saved `displays` mode stays local.

| Command | Without a selector | With `fps` or `keys` |
|---|---|---|
| `export-style ROOT` | Export both resolved styles in `kestrel.style.v1` JSON | Export one style in `kestrel.style.v2` JSON |
| `preview-style` | Print the included KSS from either version | Print only the requested display's KSS |
| `import-style ROOT NAME` | Import all included styles | Import only the requested display |

Preview and import read JSON from standard input. **Requesting a missing display fails.** For example, a keys-only document cannot satisfy `preview-style fps` or `import-style my-profiles Example fps`. No profile is created on rejection.

### Keep both displays

~~~powershell
$style = .\kestrel.exe export-style my-profiles
$style | .\kestrel.exe preview-style
~~~

Review the printed stylesheet. Preview writes nothing. To keep a separate local copy, pass the same JSON to import.

~~~powershell
$style | .\kestrel.exe import-style my-profiles 'Shared HUD'
.\kestrel.exe list my-profiles
~~~

### Keep one display

To take just the FPS style from the v1 document above, use the same selector for preview and import. To send only the keys style, filter during export instead.

~~~powershell
$style | .\kestrel.exe preview-style fps
$style | .\kestrel.exe import-style my-profiles 'Shared FPS' fps

$keys = .\kestrel.exe export-style my-profiles keys
$keys | .\kestrel.exe preview-style
$keys | .\kestrel.exe import-style my-profiles 'Shared keys'
.\kestrel.exe list my-profiles
~~~

Each import creates a new independent profile and leaves the current selection unchanged. Omitted displays receive Kestrel's built-in defaults. Neither the selected profile's styles nor edits to the local Default profile fill those gaps. To review a received file, load it with `$style = Get-Content -LiteralPath .\hud.json -Raw -Encoding utf8` and preview it before importing.

The [exchange format](../crates/core/src/share.rs) limits UTF-8 JSON to 8 KiB. Both versions carry `format` and canonical `kss`. The v2 `selection` field identifies the single included display. Profile IDs, names, active profile choice, parent links, comments, other elements and permission grants stay local. The entire document is validated before filtering. Extra fields are rejected.

For local changes, use `set` or pipe a complete UTF-8 stylesheet into `apply ROOT`. The CLI requires at least one valid declaration. Blank input, comments alone and empty rules leave the saved sheet unchanged.

## Recover an interrupted probe

After the failed probe exits, choose **one** recovery command for its original store. Both require a recognized interruption marker and exclusive access. They refuse an active, clean or unknown state and start no workers.

| Command | Effect |
|---|---|
| `.\kestrel.exe recover-display my-profiles` | Clear the marker and preserve every profile's display mode. |
| `.\kestrel.exe recover-display my-profiles off` | Disable both displays for **every saved profile** before clearing the marker. |

The `off` option requires a valid manifest. It saves all changes in one revision using schema 2, permanently upgrading a schema 1 store. If every mode is already `off`, the manifest stays unchanged. The selected profile, parent links and styles stay intact. Profiles created later with `create` or imported from styles still start with `both`.

Check the selected profile after recovery or before retrying any failed write.

~~~powershell
.\kestrel.exe list my-profiles
.\kestrel.exe displays my-profiles
.\kestrel.exe show my-profiles
~~~

Use `.\kestrel.exe displays my-profiles fps` to enable just FPS for the selected profile, or `.\kestrel.exe displays my-profiles off` to disable both for that profile alone.

If recovery with `off` fails, [the settings may already be saved](../crates/core/src/storage.rs) while the marker still blocks access. If the store remains unavailable after resolving any access or write problem, retry the same command with `off`. Plain recovery skips manifest validation and could leave displays enabled. Neither command repairs a damaged manifest.

Keep the entire closed profile directory together for backups, including `manifest.json`, `writer.lock` and `safety`. If the store is damaged, preserve it and use a separate known-good backup or a fresh directory. Leave temporary files alone.
