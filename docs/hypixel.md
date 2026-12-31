# Hypixel

The plugin Hypixel puts Hypixel's menus, scoreboards and results outside of SkyBlock into Kestrel's own look. For 1.8.9 and 26.4.1. The owner approved the preview on 2026-12-30. The code is in `crates/sky/src/hypixel`, the pages are in `themes/kestrel/game.kui` (parts that begin with `Hy`) and `hud.kui`.

## The rules

- Kestrel reads the menu that the server opened and draws a page over it. One click on the page is one click on the same slot. Nothing is clicked, bought or queued by itself.
- A menu that it doesn't know, or that has an unexpected shape, stays an ordinary chest. Every page has a button to show the chest.
- Some buttons, such as Play again, send the command that a player would type, once for each press.
- It shows nothing that the player couldn't see, and doesn't ask Hypixel's API.
- SkyBlock keeps [its own plugins](skyblock.md).

## What there is

|Part|What it does|
|---|---|
|Home|Games as cards, the modes of a game, your party, friends and requests. It opens with Hypixel's own game menu, or with the key H|
|Lobby and waiting|Level and coins as far as the scoreboard has them, players and the time until the start|
|Bed Wars|Teams with their beds, the next event, what you carry, upgrades and traps that the chat told|
|Item shop|Every item with its price, what is affordable, and the shop's own groups|
|SkyWars|Players left, the next event, kills|
|Duels|Both scores in the color of their team, the time, and against whom|
|End of a game|Won or lost, what the game brought, Play again and Lobby|
|Chat|Who beat whom stands at the side for a moment. The open chat still has all of it|

Different from the preview: quests, looks, settings and guilds are under Everything else, as the buttons of the real menu, because nobody has recorded theirs yet. The end shows only your own figure, and no level or streak, which the server doesn't tell. In Duels it isn't known who is behind which score.

## Remembering menus

The setting **Remember menus on this computer** is off at first. While it is on, `hypixel-seen.json` in the game's folder keeps titles, buttons, scoreboards and messages of the server. Names of players, what people write and what you carry are left out. Nothing is sent. With that file, the forms below can be corrected and more pages made.

## Tried

On 2026-12-30 in a world of your own, with scoreboards, chests, titles and messages written after Hypixel's: the main lobby, waiting, Bed Wars, SkyWars and Duels, Home from the chest and with the key, the item shop with a real click on its slot, people with a party and requests, everything else, showing the chest and the page again, the end of a game won and lost, and a menu that Kestrel doesn't know, which stayed a chest. The buttons sent `/play bedwars_eight_one`, `/party transfer` and `/friend deny`. The file of the recorder had no name in it. This found and fixed: the recorder kept a command that was typed wrong, with the name in it.

Later that day in 1.8.9, in the same way: the six layouts, Murder Mystery and SkyBlock with their ordinary scoreboards, Home from the chest and with the key, a card and a buy with a click on the right slot, Shift and click, the words over an item, showing the chest, an unknown menu, who beat whom at the side, both ends of a game with Play again and Lobby, and the recorder's file without the player's name. With another server's address in the scoreboard nothing of it shows. The wheel and quick moves of the inventory plugins do nothing on these pages, because each click can buy something. This found and fixed: a reward that comes in the same moment as the title was missing at the end, a controller's button for Shift did nothing on a page, and Minecraft's sound library could crash the game while it starts.

## On the real server

The owner played on Hypixel in 1.8.9 on 2026-12-30 and recorded three videos: lobbies, SkyWars, Bed Wars, The Pit, and Duels with UHC and Sumo. Agents only watched them.

Worked there: Home from the chest and with H, going into games, the waiting layout, SkyWars, the teams of Bed Wars, the item shop with all of its tabs, who beat whom at the side, the end of a duel, and The Pit with its ordinary scoreboard.

Corrected afterwards, each with a test in the form that the videos show:

- One of the pictures that Hypixel hides in its lines, a football, was shown as a dot, and its line stood a second time at the bottom right.
- In Bed Wars the letter of the team was taken for the name, so deaths stayed in the chat. Those of players who left at once did too. More ways to die are known.
- SkyWars and Bed Wars have an end when the player is out. If the team wins later, that is shown instead. A page that was closed doesn't come back for the same defeat.
- The own death can come after the title. The list of rewards is read.
- The other player of a duel is shown without the picture in front.
- What the layouts have in the corners stands above armor, sprint and inventory.
- The name of a mode is only used for the game that it belongs to.
- Hypixel lets only Minecraft 26.2 and later into SkyBlock, so 1.8.9 has no card for it.

The corrections were tried in a world of your own with the same texts.

A fourth video, six games of SkyWars alone with the corrected build, shows them on Hypixel: clean layouts, deaths at the side, hits counted right, and the end after dying with Play again, which works. The owner asked there for the menu Play again? in the theme too. That one and the Kit Selector are pages now, made from the parts of the item shop. Maps or kits are in the middle, the other buttons above them and the other pages below. Locked kits are dim and say so. The pages were tried with chests of the same shape, not on Hypixel yet.

Not seen yet: a won SkyWars or Bed Wars, The Bridge, the upgrades of Bed Wars, the party and friends, and 26.4.1 on Hypixel. Not tried: requests and buttons for a party in 1.8.9, number keys in the shop and a real controller.

## Not confirmed

What the videos don't show is written down from memory and public descriptions. Agents never join Hypixel. If a form is wrong, that menu stays a chest or that scoreboard stays an ordinary one. Whether Hypixel allows this in a published build has to be asked before a release.
