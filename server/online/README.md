# Sparrow's server for Online Play

Passes friends, parties and looks between players who turned Online Play on in Sparrow for Minecraft 26.4.1. It runs at `online.sparrowclient.com` since 2026-12-31, but only private test builds have its address: without one, nothing of Online Play shows in the game.

## What it keeps

One file on its disk, by Minecraft ID:

- the ID and name
- friends, requests to be friends, and who is blocked
- the look that was picked, and whether anyone may ask to be friends

A second file, `owned.json` beside it, has what players bought in the store: a Minecraft ID and the names of the items, nothing about the payment. The store writes the whole list of a player after each payment or refund, and the game gets it when the player connects.

Only in memory, and gone when the player leaves: that they are connected, whether others see Sparrow's icon by their name, their party, and the address of the server they play on if they allowed friends to see it.

Never: email, password, sign-in, internet address, times, what people write. It writes no log. **Delete everything** in the game removes the player from the file and from the lists of everybody else, and says so only after the file is written. What was bought stays, or the player would have paid for nothing.

## How a player proves who they are

As in Minecraft itself. The server sends a random text. Sparrow mixes it with the server's address and a random text of its own, and the game tells Mojang that this player joins with the result. The server asks Mojang whether that is so. The sign-in goes to Mojang and nowhere else, and another server can't pass the proof on, because the address is in it.

## What others can find out

- A look is meant to be seen, so it stays visible until it is taken off or deleted, also when the player is offline or turned Online Play off. Sparrow asks by the first 3 of 64 letters of a hash of the ID, so the server doesn't learn exactly who is around someone. Players around who use Online Play are likely the ones asked about.
- What somebody bought is told to their own game only. Others see what they wear of it.
- Sparrow's icon by a name, and an emote, say that this player is online now. The icon can be turned off, and then the server tells nobody, not even that there is something to hide. An older Sparrow doesn't ask for the icon, so its players have none.
- Whoever knows a player's Minecraft ID can ask for the look and the icon without being near them.
- Asking somebody to be friends gets the same answer whether they use Online Play or not.
- Addresses of home networks and worlds opened to friends are never sent.

## Run it

```
kestrel-online-server DATA_FILE wss://ADDRESS PORT
```

It listens on 127.0.0.1 only. A web server with a certificate has to stand in front, hand on WebSockets, and have its own access log turned off. `ADDRESS` has to be the same that Sparrow was built with in `KESTREL_ONLINE`.

The file isn't encrypted, so whoever runs the machine can read it. A copy of it brings back people who deleted themselves, so keep copies for a short time only.

It holds up to 4,000 players at once on one machine, 200 friends and 50 requests each, and 8 people in a party.

## The machine it runs on

Ubuntu 24.04. `deploy/` has the service and the web server's settings. Its administrators sign in with a key only, the firewall lets in SSH and the web, and it installs security updates by itself and restarts at 10:30 UTC if they need it.

To bring a new version: copy the source there, build it with `cargo build --release -p kestrel-online-server` (needs `build-essential pkg-config libssl-dev`), then

```
install -m 755 target/release/kestrel-online-server /usr/local/bin/sparrow-online
systemctl restart sparrow-online
```

The web server also answers `/name/NAME` with Mojang's public ID for a player's name, but only to whoever has the key in `/etc/caddy/store.env`. A drop-in for the Caddy service, `caddy.service.d/store.conf`, loads that file. It has nothing to do with Online Play and keeps nothing.

The store proves who it is with the same key. The service gets it as `KESTREL_ONLINE_KEY`, at least 32 letters, from `/etc/sparrow-online.env`, which only root can read. Without it the server takes no purchases.

There are no copies of the data yet. One internet address can hold many of the 4,000 places, so add a limit before many people use it.

## Try it on one computer

`cargo test -p kestrel-online-server` plays it through with two players and a stand-in for Mojang. A game takes another address from `KESTREL_ONLINE` only if it begins with `ws://127.0.0.1:`, and the server takes another Mojang from `KESTREL_ONLINE_MOJANG` only for such an address.
