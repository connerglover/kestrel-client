// Every sound is made here, so nothing of the game's is used.
const Sound = {
  on: true, level: .7,
  start() { if (this.x) { this.x.resume(); return; } const x = this.x = new AudioContext(); this.out = x.createGain(); this.out.gain.value = this.on ? this.level : 0; const press = x.createDynamicsCompressor(); this.out.connect(press).connect(x.destination);
    const n = this.noise = x.createBuffer(1, x.sampleRate * 3, x.sampleRate), d = n.getChannelData(0); for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
    // A short room, so that the clicks sit in the scene.
    const room = x.createConvolver(), b = x.createBuffer(2, x.sampleRate * 1.6, x.sampleRate); for (let c = 0; c < 2; c++) { const e = b.getChannelData(c); for (let i = 0; i < e.length; i++) e[i] = (Math.random() * 2 - 1) * (1 - i / e.length) ** 3.4; } room.buffer = b; this.room = x.createGain(); this.room.gain.value = .22; this.room.connect(room).connect(this.out);
    if (this.kind) this.place(this.kind); },
  set(on, level = this.level) { this.on = on; this.level = level; if (this.x) this.out.gain.setTargetAtTime(on ? level : 0, this.x.currentTime, .05); },
  tone(f, { at = 0, long = .2, loud = .2, type = "sine", to, up = .003, wet = true } = {}) { if (!this.x) return; const x = this.x, t = x.currentTime + at, o = x.createOscillator(), g = x.createGain(); o.type = type; o.frequency.setValueAtTime(f, t); if (to) o.frequency.exponentialRampToValueAtTime(to, t + long); g.gain.setValueAtTime(0, t); g.gain.linearRampToValueAtTime(loud, t + up); g.gain.exponentialRampToValueAtTime(.0001, t + long); o.connect(g).connect(this.out); if (wet) g.connect(this.room); o.start(t); o.stop(t + long + .02); },
  air({ at = 0, long = 1, loud = .3, from = 300, to = 1200, q = .8, peak = .4 }) { if (!this.x) return; const x = this.x, t = x.currentTime + at, s = x.createBufferSource(), f = x.createBiquadFilter(), g = x.createGain(); s.buffer = this.noise; s.loop = true; f.type = "bandpass"; f.Q.value = q; f.frequency.setValueAtTime(from, t); f.frequency.exponentialRampToValueAtTime(to, t + long * peak); f.frequency.exponentialRampToValueAtTime(from * .8, t + long); g.gain.setValueAtTime(.0001, t); g.gain.exponentialRampToValueAtTime(loud, t + long * peak); g.gain.exponentialRampToValueAtTime(.0001, t + long); s.connect(f).connect(g).connect(this.out); s.start(t, Math.random()); s.stop(t + long); },
  wood(f, loud) { this.tone(f, { long: .16, loud }); this.tone(f * 3.93, { long: .05, loud: loud * .4 }); this.air({ long: .02, loud: loud * .5, from: 2500, to: 3000, peak: .1 }); },
  // Moving along the places plays a small scale.
  hover(step = 0) { this.wood([392, 440, 523, 587, 659, 784][step % 6], .075); },
  press() { this.wood(294, .2); this.wood(587, .1); },
  back() { this.wood(392, .13); this.tone(294, { at: .06, long: .18, loud: .12 }); },
  toggle(on) { this.wood(on ? 659 : 440, .13); },
  fly(long) { this.air({ long, loud: .5, from: 180, to: 950, peak: .45 }); this.air({ long: long * .9, loud: .16, from: 900, to: 3200, q: 1.4, peak: .5 }); for (let i = 0; i < 7; i++) this.air({ at: .05 + i * .1, long: .09, loud: .22 - i * .024, from: 300, to: 620, peak: .3 }); },
  arrive() { [392, 587, 784].forEach((f, i) => this.tone(f, { at: i * .07, long: 1.1, loud: .065, up: .01 })); },
  dive() { this.air({ long: 1.9, loud: .75, from: 120, to: 1500, peak: .8 }); this.tone(70, { at: 1.35, long: .8, loud: .5, to: 38, up: .06 }); [196, 294, 392, 587].forEach((f, i) => this.tone(f, { at: 1.45 + i * .03, long: 1.8, loud: .08, up: .03 })); },
  rise() { this.air({ long: 1.6, loud: .5, from: 1000, to: 1500, peak: .15 }); this.tone(46, { long: .7, loud: .35, to: 84, up: .05 }); },
  call() { for (let i = 0; i < 5; i++) { this.tone(2350 + Math.random() * 90, { at: i * .115, long: .085, loud: .05, type: "triangle", to: 2900, up: .012 }); } },
  place(kind) { this.kind = kind; if (!this.x) return; const x = this.x; clearInterval(this.beat); if (this.bed) { const old = this.bed; old.gain.setTargetAtTime(0, x.currentTime, .4); setTimeout(() => old.disconnect(), 2500); }
    const bed = this.bed = x.createGain(); bed.gain.value = 0; bed.gain.setTargetAtTime(1, x.currentTime + .4, .8); bed.connect(this.out);
    const layer = (type, f, loud, sway, speed) => { const s = x.createBufferSource(); s.buffer = this.noise; s.loop = true; const b = x.createBiquadFilter(); b.type = type; b.frequency.value = f; const g = x.createGain(); g.gain.value = loud; const o = x.createOscillator(), a = x.createGain(); o.frequency.value = speed; a.gain.value = loud * sway; o.connect(a).connect(g.gain); o.start(); s.connect(b).connect(g).connect(bed); s.start(0, Math.random() * 2); };
    ({ flies: () => { layer("lowpass", 420, .05, .6, .11); layer("bandpass", 900, .018, .8, .23); }, snow: () => { layer("bandpass", 480, .07, .7, .09); layer("bandpass", 1500, .012, .9, .17); }, dust: () => { layer("bandpass", 620, .09, .8, .13); layer("lowpass", 200, .1, .5, .07); }, embers: () => { layer("lowpass", 130, .3, .4, .21); layer("lowpass", 420, .03, .5, .4); } })[kind]();
    this.beat = setInterval(() => { if (document.hidden || Math.random() < .35) return; const r = Math.random();
      if (kind === "flies") { if (r < .7) for (let i = 0; i < 6; i++) this.tone(4300 + r * 500, { at: i * .055, long: .035, loud: .008, up: .008 }); else { this.tone(1800, { long: .13, loud: .016, to: 2500 }); this.tone(2300, { at: .17, long: .16, loud: .014, to: 1900 }); } }
      if (kind === "embers") { if (r < .5) this.tone(900 + r * 900, { long: .09, loud: .04, to: 1700 }); else this.tone(120 + r * 60, { long: .16, loud: .13, to: 60 }); }
      if (kind === "snow" && r < .4) [1568, 2093, 2349].forEach((f, i) => this.tone(f, { at: i * .16, long: 1.4, loud: .009 })); }, 1500); },
};
