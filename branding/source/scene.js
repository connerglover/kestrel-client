// The Sparrow scene: one flight that lasts as long as the day does. Nothing in it is a loop or a fixed state.
// scene(canvas, {bird, still, sun}) returns draw(hour, seconds, days): `clear` keeps clouds off that part of the
// left side, where words go. The hour sets the light, the seconds
// move the bird over the land, the days since 1970 set the moon. `cherry`
// has cherry trees instead of pines, as for Minecraft 26.4.1. One canvas pixel is one pixel of the art.
const NIGHT = '#0c1220', EMBER = '#ffc46b';
const hex = s => [1, 3, 5].map(i => parseInt(s.slice(i, i + 2), 16));
const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const css = c => `rgb(${c})`;
// Hour, the sky from top to horizon, the light on edges, and the darkest ground.
const HOURS = [
  [0, ['#080d1a', '#0c1424', '#121d32', '#1a2942', '#243651', '#31465f'], '#7f9bb8', '#070c15'],
  [4.8, ['#080d1a', '#0c1424', '#121d32', '#1a2942', '#243651', '#31465f'], '#7f9bb8', '#070c15'],
  [6.4, ['#2d4763', '#486884', '#7490a0', '#b0aba0', '#e0b48a', '#f4c78e'], '#ffd9a0', '#14232a'],
  [8.6, ['#4a80ac', '#6496bb', '#80abc8', '#9ec1d3', '#bdd5da', '#dce7de'], '#f2e6cf', '#1d3a38'],
  [15.8, ['#4a80ac', '#6496bb', '#80abc8', '#9ec1d3', '#bdd5da', '#dce7de'], '#f2e6cf', '#1d3a38'],
  [18.4, ['#2a2c50', '#4e3d66', '#84506c', '#bd5f56', '#df8248', '#f6b462'], '#ffb673', '#1b1a28'],
  [20.4, ['#080d1a', '#0c1424', '#121d32', '#1a2942', '#243651', '#31465f'], '#7f9bb8', '#070c15'],
  [24, ['#080d1a', '#0c1424', '#121d32', '#1a2942', '#243651', '#31465f'], '#7f9bb8', '#070c15'],
];
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
const dither = (x, y) => (BAYER[(y & 3) * 4 + (x & 3)] + .5) / 16;
const chance = (i, s) => { const v = Math.sin(i * 127.1 + s * 311.7) * 43758.5; return v - Math.floor(v); };
const noise = (x, s) => { const i = Math.floor(x), t = x - i; return chance(i, s) * (1 - t) + chance(i + 1, s) * t; };
const MARK = 'M1 6C7 6 10 8 13 12C16 8 19 6 25 6C22 12 19 15 15.5 16L13 24L10.5 16C7 15 4 12 1 6Z';

function at(hour) {
  const i = Math.max(0, HOURS.findIndex((h, n) => HOURS[n + 1] && hour >= h[0] && hour < HOURS[n + 1][0]));
  const [a, b] = [HOURS[i], HOURS[i + 1]], t = (hour - a[0]) / (b[0] - a[0]);
  const blend = (p, q) => mix(hex(p), hex(q), t);
  const night = Math.max(0, Math.min(1, hour < 12 ? (6 - hour) / 1.2 : (hour - 19) / 1.2));
  return { sky: a[1].map((c, n) => blend(c, b[1][n])), light: blend(a[2], b[2]), ground: blend(a[3], b[3]), night };
}
// The logo's own shape in pixels, wings up, halfway and level.
const poses = [1.7, 1.42, 1.12].map(tall => {
  const o = document.createElement('canvas'); o.width = 54; o.height = 50;
  const q = o.getContext('2d'); q.translate(1, (1.7 - tall) * 9); q.scale(2, tall); q.fill(new Path2D(MARK));
  const d = q.getImageData(0, 0, 54, 50).data, all = [];
  for (let y = 0; y < 50; y++) for (let x = 0; x < 54; x++) if (d[(y * 54 + x) * 4 + 3] > 127) all.push([x, y]);
  const low = Math.max(...all.map(p => p[1]));
  return { low, dots: all.map(([x, y]) => {
    const e = Math.abs(x - 26.5), h = y / low;
    return [x, y, e > 17 ? '#3b2c2a' : e > 4 ? ((x + y) % 5 ? '#bd5f31' : '#8f4422') : h < .62 ? '#6d8798' : h < .85 ? '#f2e6cf' : '#2b3036'];
  }) };
});

function scene(canvas, { bird = [.36, .36], still = false, sun = .62, clear = 0, cherry = false } = {}) {
  const W = canvas.width, H = canvas.height, c = canvas.getContext('2d', { willReadFrequently: true });
  const back = document.createElement('canvas'); back.width = W; back.height = H;
  const g = back.getContext('2d'), horizon = Math.round(H * .7);
  let made = -1;
  function make(hour) {
    const { sky, night } = at(hour), im = g.createImageData(W, H);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const p = Math.min(1, y / horizon) * (sky.length - 1), i = Math.min(sky.length - 2, Math.floor(p));
      im.data.set([...(p - i > dither(x, y) ? sky[i + 1] : sky[i]), 255], (y * W + x) * 4);
    }
    g.putImageData(im, 0, 0);
    for (let i = 0; i < W * H / 420; i++) if (night > chance(i, 5) * .9 + .1) {
      g.fillStyle = chance(i, 6) > .8 ? '#f2e6cf' : '#7f9bb8';
      g.fillRect(Math.floor(chance(i, 1) * W), Math.floor(chance(i, 2) * horizon * .8), 1, 1);
    }
    made = hour;
  }
  return function draw(hour, t = 20, days = 20808.5) {
    if (Math.abs(hour - made) > .01) make(hour);
    const { sky, light, ground, night } = at(hour), move = still ? 0 : 1;
    c.drawImage(back, 0, 0);
    // The sun from 5 to 20 o'clock, then the moon.
    const day = hour > 5 && hour < 20, run = day ? (hour - 5) / 15 : ((hour + 4) % 24) / 9;
    const x = Math.round(W * (sun + (run - .5) * .3)), y = Math.round(horizon * (1.02 - Math.sin(run * Math.PI) * .86));
    const size = Math.max(12, Math.round(H / 9)) & ~1;
    c.fillStyle = day ? css(mix(light, [255, 255, 255], .25)) : '#b9c6d2'; c.fillRect(x, y, size, size);
    c.fillStyle = day ? '#fff8e6' : '#e8ecee'; c.fillRect(x + 2, y + 2, size - 4, size - 4);
    if (!day) {
      c.fillStyle = '#b9c6d2'; c.fillRect(x + 4, y + 4, 3, 3); c.fillRect(x + size - 6, y + size - 7, 2, 3);
      // The dark part of the moon, from its real age: 0 is new, a half is full.
      const age = ((days - 10962.76) / 29.530588) % 1, lit = Math.round(size * (age < .5 ? age * 2 : 2 - age * 2));
      c.fillStyle = css(mix(sky[1], [185, 198, 210], .16)); c.fillRect(age < .5 ? x : x + lit, y, size - lit, size);
    }
    const pale = mix(sky[4], light, .55), under = mix(sky[3], pale, .45);
    for (let i = 0; i < W / 70; i++) {
      const w = 20 + Math.floor(chance(i, 8) * 24), y = Math.round(H * (.17 + (i % 3) * .09));
      const x = Math.round((((i * 74 + 30 - t * (.3 + chance(i, 10) * .4)) % (W + 60)) + W + 60) % (W + 60)) - 50;
      if (x < W * clear) continue;
      c.fillStyle = css(pale); c.fillRect(x, y, w, 4); c.fillRect(x + 6, y - 4, w >> 1, 4);
      c.fillStyle = css(under); c.fillRect(x, y + 4, w, 2);
    }
    // Five rows of hills, from the color of the horizon to the ground.
    const far = sky[sky.length - 1], k = H / 170;
    [[.70, 48, 58, 2, 4, .3, 0], [.755, 34, 44, 2, 12, .47, 0], [.82, 27, 36, 3, 21, .64, .62], [.905, 24, 40, 4, 33, .8, .58], [1.0, 22, 70, 4, 47, .95, .56]]
      .forEach(([base, amp, wide, step, seed, deep, trees], row) => {
        const go = Math.floor(t * [.03, .1, .3, .8, 1.8][row]);
        const color = mix(far, ground, deep), edge = mix(color, light, night > .5 ? .12 : .3 - row * .03);
        for (let sx = -(go % step); sx < W; sx += step) {
          const x = sx + go;
          const h = Math.round((base * H - amp * k * (noise(x / wide / k, seed) * .7 + noise(x / wide / k * 2.7, seed + 9) * .3)) / step) * step;
          c.fillStyle = css(color); c.fillRect(sx, h, step, H - h);
          c.fillStyle = css(edge); c.fillRect(sx, h, step, step >> 1);
          if (trees && noise(x * 1.37, seed + 3) > trees) {
            const n = 5 + Math.floor(noise(x, seed + 5) * 5 * k);
            if (cherry) {
              // A thin trunk under a wide crown, light on top.
              const u = Math.max(2, Math.round(n * .55)), top = h - n * 2, pink = mix(hex('#e79ac0'), ground, .22 + night * .34);
              c.fillStyle = css(mix(hex('#5b3a3a'), ground, .5)); c.fillRect(sx, top + u, 2, h - top - u);
              c.fillStyle = css(mix(pink, ground, .4)); c.fillRect(sx - u - 1, top + (u >> 1), u * 2 + 4, u);
              c.fillStyle = css(pink); c.fillRect(sx - u + 1, top, u * 2, u); c.fillRect(sx - u - 1, top + (u >> 1), u * 2 + 3, Math.max(1, u >> 2));
            } else {
              c.fillStyle = css(mix(color, ground, .45));
              for (let j = 0; j < n; j++) { const w = 1 + 2 * ((j + 1) >> 1); c.fillRect(sx + 1 - (w >> 1), h - n * 2 + j * 2, w, 2); }
            }
          }
        }
        // Cabins: a window lights up in the evening, goes out at bedtime, and some wake before the sun.
        if (row === 2 || row === 3) for (let n = Math.floor(go / 64) - 1; n * 64 < go + W; n++) if (chance(n, seed) > .45) {
          const x = Math.floor((n * 64 + chance(n, seed + 1) * 40) / step) * step, sx = x - go, m = row * 3 - 1;
          const h = Math.round((base * H - amp * k * (noise(x / wide / k, seed) * .7 + noise(x / wide / k * 2.7, seed + 9) * .3)) / step) * step;
          c.fillStyle = css(mix(color, ground, .7)); c.fillRect(sx, h - m, m * 2, m + 6); for (let r = 0; r < m + 1; r += 2) c.fillRect(sx - 1 + r, h - m - 2 - r, m * 2 + 2 - r * 2, 2);
          c.fillRect(sx + m * 2 - 4, h - m - row * 2 - 1, 2, row * 2);
          const c1 = chance(n, seed + 2), on = hour > 17.6 + c1 * 2.4 && hour < 21.4 + c1 * 2.5 || c1 > .8 && hour < 1.5 || c1 < .45 && hour > 4.9 + c1 && hour < 6.6;
          c.fillStyle = on ? '#ffc46b' : css(mix(color, ground, .9)); c.fillRect(sx + 2, h - m + 2, 2, 3); if (row === 3) c.fillRect(sx + 8, h - m + 2, 2, 3);
        }
      });
    for (let x = 0; x < W; x += 3) {
      const gx = x + Math.floor(t * 1) * 3, h = 3 + Math.floor(noise(gx / 3, 77) * 8), s = Math.round(Math.sin(t * 1.8 + x * .09)) * move;
      c.fillStyle = css(mix(hex(chance(gx, 3) > .5 ? '#c98b4c' : '#8f4422'), ground, .15 + night * .6));
      c.fillRect(x, H - h - 2, 1, h + 2); c.fillRect(x + s, H - h - 4, 1, 3);
    }
    if (cherry) {
      c.fillStyle = css(mix(hex('#f3b6d2'), ground, night * .35));
      for (let i = 0; i < Math.floor(W / 9); i++) {
        const x = (((chance(i, 32) * W - t * (6 + chance(i, 31) * 9)) % W) + W) % W, y = H * .45 + chance(i, 33) * H * .5 + Math.sin(t * .8 + i) * 4;
        c.fillRect(Math.floor(x), Math.floor(y), 1, 1);
      }
    }
    if (!bird) return;
    const beat = Math.sin(t * 9), pose = poses[still ? 0 : beat > .35 ? 2 : beat > -.35 ? 1 : 0];
    const bx = Math.round(W * bird[0] - 27 + Math.sin(t * .6) * 3 * move), by = Math.round(H * bird[1] - 22 + Math.sin(t * 1.3) * 2 * move);
    const lx = bx + 27, ly = by + pose.low + 5;
    if (night > 0) {
      // The lantern lights what is around it, in steps.
      const r = Math.round(H * .4 * (1 + Math.sin(t * 5) * .015 * move)), x0 = Math.max(0, lx - r), y0 = Math.max(0, ly - r);
      const im = c.getImageData(x0, y0, Math.min(W, lx + r) - x0, Math.min(H, ly + r) - y0), d = im.data, warm = hex(EMBER);
      for (let y = 0; y < im.height; y++) for (let x = 0; x < im.width; x++) {
        const far = Math.hypot(x + x0 - lx, y + y0 - ly) / r; if (far >= 1) continue;
        const l = Math.floor((1 - far) ** 1.6 * 5 + dither(x, y)) / 5 * .55 * night, i = (y * im.width + x) * 4;
        for (let n = 0; n < 3; n++) d[i + n] += (warm[n] - d[i + n]) * l;
      }
      c.putImageData(im, x0, y0);
    }
    for (const [x, y, color] of pose.dots) { c.fillStyle = night ? css(mix(hex(color), hex(NIGHT), night * .18)) : color; c.fillRect(bx + x, by + y, 1, 1); }
    c.fillStyle = '#2b3036'; c.fillRect(lx, by + pose.low + 1, 1, 2); c.fillRect(lx - 3, ly - 2, 7, 1); c.fillRect(lx - 3, ly + 5, 7, 1);
    c.fillStyle = night ? '#fff1cc' : '#d9a05a'; c.fillRect(lx - 2, ly - 1, 5, 6);
    c.fillStyle = night ? EMBER : '#8f4422'; c.fillRect(lx - 3, ly - 1, 1, 6); c.fillRect(lx + 3, ly - 1, 1, 6); c.fillRect(lx, ly + 2, 1, 3);
  };
}
