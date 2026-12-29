// SPDX-License-Identifier: GPL-3.0-only
// Tells Kestrel about a player's SkyBlock profiles. Hypixel wants a key for that, which must never
// be inside of a client. This picks what the SkyBlock plugin shows and leaves everything else out.

/** Seconds that an answer is kept. Hypixel asks to keep what is known about players for a while. */
const KEPT = 3 * 3600;
const MOJANG = "https://api.mojang.com/users/profiles/minecraft/";
const HYPIXEL = "https://api.hypixel.net/v2/skyblock/profiles?uuid=";

const numbers = (all, name = (key) => key) =>
  Object.fromEntries(Object.entries(all ?? {}).filter(([, n]) => Number.isFinite(n)).map(([key, n]) => [name(key), n]));

/** What the plugin shows about one profile, or null if the player isn't in it. */
export function profile(one, uuid) {
  const me = one?.members?.[uuid];
  if (!me) return null;
  const floors = (kind) => {
    const all = me.dungeons?.dungeon_types?.[kind];
    return {
      xp: all?.experience ?? 0,
      runs: numbers(all?.tier_completions),
      best: numbers(all?.fastest_time_s_plus),
    };
  };
  const bags = me.inventory ?? {};
  const packs = Object.values(bags.backpack_contents ?? {});
  const items = {
    Armor: [bags.inv_armor],
    Equipment: [bags.equipment_contents],
    Inventory: [bags.inv_contents],
    Wardrobe: [bags.wardrobe_contents],
    "Ender chest": [bags.ender_chest_contents],
    Backpacks: packs,
    Accessories: [bags.bag_contents?.talisman_bag],
    Vault: [bags.personal_vault_contents],
  };
  return {
    name: one.cute_name ?? "",
    mode: one.game_mode ?? "",
    selected: one.selected === true,
    level: (me.leveling?.experience ?? 0) / 100,
    bank: one.banking?.balance ?? null,
    purse: me.currencies?.coin_purse ?? 0,
    souls: me.fairy_soul?.total_collected ?? 0,
    power: me.accessory_bag_storage?.highest_magical_power ?? 0,
    stone: me.accessory_bag_storage?.selected_power ?? "",
    skills: numbers(me.player_data?.experience, (key) => key.replace("SKILL_", "").toLowerCase()),
    slayers: Object.fromEntries(Object.entries(me.slayer?.slayer_bosses ?? {}).map(([key, boss]) => [key, boss?.xp ?? 0])),
    dungeons: {
      normal: floors("catacombs"),
      master: floors("master_catacombs"),
      classes: Object.fromEntries(Object.entries(me.dungeons?.player_classes ?? {}).map(([key, c]) => [key, c?.experience ?? 0])),
      class: me.dungeons?.selected_dungeon_class ?? "",
      secrets: me.dungeons?.secrets ?? 0,
    },
    collections: numbers(me.collection),
    pets: (me.pets_data?.pets ?? []).map((p) => ({
      type: p.type,
      tier: p.tier,
      exp: p.exp ?? 0,
      active: p.active === true,
      heldItem: p.heldItem ?? "",
      candyUsed: p.candyUsed ?? 0,
    })),
    sacks: numbers(bags.sacks_counts),
    items: Object.fromEntries(Object.entries(items).map(([key, all]) => [key, all.map((bag) => bag?.data).filter(Boolean)]).filter(([, all]) => all.length)),
  };
}

const answer = (status, body, kept = 0) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", "cache-control": kept ? `public, max-age=${kept}` : "no-store" },
  });

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const name = url.pathname.match(/^\/v1\/player\/(\w{1,16})$/)?.[1]?.toLowerCase();
    if (request.method !== "GET" || !name) return answer(404, { error: "unknown" });
    const key = new Request(`${url.origin}/v1/player/${name}`);
    const kept = await caches.default.match(key);
    if (kept) return kept;
    const from = request.headers.get("cf-connecting-ip") ?? "";
    if (!(await env.LIMIT.limit({ key: from })).success) return answer(429, { error: "slow down" });

    const known = await fetch(MOJANG + name);
    if (known.status === 404 || known.status === 204) return keep(answer(404, { error: "nobody" }, 600));
    if (!known.ok) return answer(502, { error: "mojang" });
    const person = await known.json();
    const all = await fetch(HYPIXEL + person.id, { headers: { "API-Key": env.HYPIXEL_KEY } });
    if (!all.ok) return answer(all.status === 429 ? 429 : 502, { error: "hypixel" });
    const profiles = ((await all.json()).profiles ?? []).map((one) => profile(one, person.id)).filter(Boolean);
    return keep(answer(200, { name: person.name, at: Math.floor(Date.now() / 1000), profiles }, KEPT));

    function keep(response) {
      ctx.waitUntil(caches.default.put(key, response.clone()));
      return response;
    }
  },
};
