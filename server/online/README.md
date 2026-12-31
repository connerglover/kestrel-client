# Kestrel's server for Online Play

Passes friends, parties and looks between players who turned Online Play on in Kestrel for Minecraft 26.4.1. It runs nowhere yet, and no Kestrel has its address: without one, nothing of Online Play shows in the game.

## What it keeps

One file on its disk, by Minecraft ID:

- the ID and name
- friends, requests to be friends, and who is blocked
- the look that was picked, and whether anyone may ask to be friends

Only in memory, and gone when the player leaves: that they are connected, their party, and the address of the server they play on if they allowed friends to see it.

Never: email, password, sign-in, internet address, times, what people write. It writes no log. **Delete everything** in the game removes the player from the file and from the lists of everybody else, and says so only after the file is written.

## How a player proves who they are

As in Minecraft itself. The server sends a random text. Kestrel mixes it with the server's address and a random text of its own, and the game tells Mojang that this player joins with the result. The server asks Mojang whether that is so. The sign-in goes to Mojang and nowhere else, and another server can't pass the proof on, because the address is in it.

## What others can find out

- A look is meant to be seen, so it stays visible until it is taken off or deleted, also when the player is offline or turned Online Play off. Kestrel asks by the first 3 of 64 letters of a hash of the ID, so the server doesn't learn exactly who is around someone. Players around who use Online Play are likely the ones asked about.
- An emote says that this player is online now.
- Asking somebody to be friends gets the same answer whether they use Online Play or not.
- Addresses of home networks and worlds opened to friends are never sent.

## Run it

```
kestrel-online-server DATA_FILE wss://ADDRESS PORT
```

It listens on 127.0.0.1 only. A web server with a certificate has to stand in front, hand on WebSockets, and have its own access log turned off. `ADDRESS` has to be the same that Kestrel was built with in `KESTREL_ONLINE`.

The file isn't encrypted, so whoever runs the machine can read it. A copy of it brings back people who deleted themselves, so keep copies for a short time only.

It holds up to 4,000 players at once on one machine, 200 friends and 50 requests each, and 8 people in a party.

## Try it on one computer

`cargo test -p kestrel-online-server` plays it through with two players and a stand-in for Mojang. A game takes another address from `KESTREL_ONLINE` only if it begins with `ws://127.0.0.1:`, and the server takes another Mojang from `KESTREL_ONLINE_MOJANG` only for such an address.
