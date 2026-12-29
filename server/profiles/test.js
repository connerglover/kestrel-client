// SPDX-License-Identifier: GPL-3.0-only
import assert from "node:assert/strict";
import { test } from "node:test";
import worker, { profile } from "./worker.js";

const made = {
  cute_name: "Apple",
  selected: true,
  banking: { balance: 5 },
  members: {
    a: {
      leveling: { experience: 1234 },
      player_data: { experience: { SKILL_FARMING: 10 } },
      slayer: { slayer_bosses: { zombie: { xp: 7 } } },
      inventory: { inv_armor: { type: 0, data: "x" }, backpack_contents: { 0: { data: "y" } } },
      secret_field: "stays here",
    },
    b: {},
  },
};

test("only known parts of a profile are passed on", () => {
  const one = profile(made, "a");
  assert.equal(one.level, 12.34);
  assert.deepEqual(one.skills, { farming: 10 });
  assert.deepEqual(one.slayers, { zombie: 7 });
  assert.deepEqual(one.items, { Armor: ["x"], Backpacks: ["y"] });
  assert.ok(!JSON.stringify(one).includes("stays here"));
  assert.equal(profile(made, "c"), null);
  assert.equal(profile(made, "b").level, 0);
});

test("a player is asked for once, and a wrong address never reaches Hypixel", async () => {
  const cache = new Map();
  globalThis.caches = { default: { match: async (r) => cache.get(r.url)?.clone(), put: async (r, a) => void cache.set(r.url, a) } };
  const asked = [];
  globalThis.fetch = async (url) => {
    asked.push(url);
    return Response.json(url.includes("mojang") ? { id: "a", name: "Wren" } : { profiles: [made] });
  };
  const env = { HYPIXEL_KEY: "k", LIMIT: { limit: async () => ({ success: true }) } };
  const get = (path) => worker.fetch(new Request(`https://x.test${path}`), env, { waitUntil: () => {} });
  assert.equal((await get("/v1/player/a%20b")).status, 404);
  assert.equal((await get("/v1/player/../../key")).status, 404);
  assert.equal(asked.length, 0);
  assert.equal((await (await get("/v1/player/Wren")).json()).profiles.length, 1);
  assert.equal((await (await get("/v1/player/wren")).json()).name, "Wren");
  assert.equal(asked.length, 2);
  env.LIMIT.limit = async () => ({ success: false });
  assert.equal((await get("/v1/player/other")).status, 429);
});
