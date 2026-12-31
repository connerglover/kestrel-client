# Player profiles

A small Cloudflare Worker that the SkyBlock profiles plugin asks about a player. It isn't running anywhere yet, and the plugin says so until a build knows its address.

To start it:

1. Ask Hypixel for a key for an application at <https://developer.hypixel.net>. Say that it is for a client, that answers are kept for three hours, and that only the fields in `profile()` are passed on.
2. In this folder: `npx wrangler secret put HYPIXEL_KEY`, then `npx wrangler deploy`. The key never goes into a file.
3. Build Sparrow with `KESTREL_PROFILES` set to the worker's address, such as `https://kestrel-profiles.example.workers.dev`.

Test: `node --test server/profiles/test.js`. It uses made-up data only.
