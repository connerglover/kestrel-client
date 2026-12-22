// The glass material. Kept free of page logic so it can be ported to WGSL.
// Order: desktop, blur, window glass, pane image, blur, panels.
window.Glass = (canvas, art) => {
  'use strict'
  const gl = canvas.getContext('webgl2', {alpha:false, antialias:false, powerPreference:'high-performance'})
  if (!gl) return null
  const head = `#version 300 es
  precision highp float; out vec4 o; uniform vec2 res;
  float box(vec2 p, vec4 r, float rad){ vec2 h=r.zw*.5; rad=min(rad,min(h.x,h.y)); vec2 q=abs(p-r.xy-h)-h+rad; return length(max(q,0.))+min(max(q.x,q.y),0.)-rad; }
  float hash(vec2 p){ return fract(sin(dot(p,vec2(12.9898,78.233)))*43758.5453); }
  vec2 here(){ return vec2(gl_FragCoord.x,res.y-gl_FragCoord.y); }
  vec2 cover(vec2 p, vec4 r, vec2 img, float zoom){ float s=max(r.z/img.x,r.w/img.y)*zoom; vec2 u=(p-r.xy-r.zw*.5)/(img*s)+.5; return vec2(u.x,1.-u.y); }`
  const shaders = {
    copy:`uniform sampler2D a; void main(){ o=texture(a,gl_FragCoord.xy/res); }`,
    small:`uniform sampler2D a; void main(){ vec2 u=gl_FragCoord.xy/res, t=1./res*.25; o=.25*(texture(a,u+t)+texture(a,u-t)+texture(a,u+vec2(t.x,-t.y))+texture(a,u+vec2(-t.x,t.y))); }`,
    blur:`uniform sampler2D a; uniform vec2 dir; void main(){ vec2 u=gl_FragCoord.xy/res; vec3 c=vec3(0); float n=0.;
      for(int i=-6;i<=6;i++){ float x=float(i)/3., w=exp(-.5*x*x); c+=w*texture(a,u+dir*x/res).rgb; n+=w; } o=vec4(c/n,1); }`,
    // Original layered-ribbon wallpaper. It only stands in for the user's desktop.
    desk:`uniform float night; void main(){ vec2 u=here()/res;
      vec3 c=mix(mix(vec3(.70,.81,.88),vec3(.53,.68,.80),u.y),mix(vec3(.02,.05,.13),vec3(.03,.08,.2),u.y),night);
      for(int i=0;i<7;i++){ float f=float(i), y=.30+f*.105+.20*sin(u.x*3.1+f*.62+.5)+.07*sin(u.x*6.7-f*1.1);
        float d=u.y-y; vec3 b=mix(vec3(.10,.42,.96),vec3(.02,.13,.62),clamp(d*4.5,0.,1.))+vec3(.35,.45,.3)*exp(-abs(d)*90.)*.55;
        c=mix(c,b*mix(1.,.5,night),smoothstep(0.,1.6/res.y,d)); }
      o=vec4(c,1); }`,
    pane:`uniform sampler2D a, b; uniform vec4 r; uniform vec2 img, img2; uniform float world,rad,zoom,paper,dim,dpr,alpha; uniform vec3 sheet; void main(){
      vec2 p=here(); float d=box(p,r,rad), k=clamp(.5-d,0.,1.);
      vec3 c=mix(texture(a,cover(p,r,img,zoom)).rgb,texture(b,cover(p,r,img2,zoom)).rgb,world);
      vec2 u=(p-r.xy)/r.zw; float shade=smoothstep(.25,1.,u.y)*.52*(1.-.45*u.x); c=mix(c,vec3(.035,.05,.09),shade*(1.-world));
      c=mix(c,vec3(.05,.07,.13),dim); c=mix(c,sheet,paper);
      float s=(1.-smoothstep(-6.*dpr,14.*dpr,box(p-vec2(0,2.*dpr),r,rad)))*.16;
      o=vec4(c*k,k+(1.-k)*s)*alpha; }`,
    // Flat frost, after the owner's Arc references: heavy blur, an even two-color
    // wash and a hairline edge. No lens effect or gloss.
    glass:`uniform sampler2D soft; uniform vec4 r; uniform vec3 tint, tint2; uniform float rad,dpr,alpha,density,night,shadow;
      void main(){ vec2 p=here(); float d=box(p,r,rad), k=clamp(.5-d,0.,1.);
        vec3 c=texture(soft,gl_FragCoord.xy/res).rgb; vec2 u=(p-r.xy)/r.zw;
        c=mix(vec3(dot(c,vec3(.3,.59,.11))),c,1.25);
        c=mix(c,mix(tint,tint2,clamp(u.x*.75+u.y*.35,0.,1.)),density);
        // Keep text readable over any desktop or world.
        float lum=dot(c,vec3(.3,.59,.11)); if(night>.5) c*=min(1.,.24/max(lum,.01)); else c+=max(0.,.78-lum);
        c+=smoothstep(dpr,0.,abs(d+.5*dpr))*mix(.22,.09,night);
        c+=(hash(p)-.5)*.012;
        float s=1.-smoothstep(-20.*dpr,42.*dpr,box(p-vec2(0,12.*dpr),r,rad)); s*=s*shadow;
        o=vec4(c*k,k+(1.-k)*s)*alpha; }`
  }
  const compile = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s)
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(s)); return s }
  const programs = {}
  for (const [name, body] of Object.entries(shaders)) {
    const p = gl.createProgram()
    gl.attachShader(p, compile(gl.VERTEX_SHADER, `#version 300 es
      void main(){ gl_Position=vec4(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.,0,1); }`))
    gl.attachShader(p, compile(gl.FRAGMENT_SHADER, head + body)); gl.linkProgram(p)
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p))
    const at = {}
    for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const u = gl.getActiveUniform(p, i); at[u.name] = [gl.getUniformLocation(p, u.name), u.type] }
    programs[name] = {p, at}
  }
  gl.bindVertexArray(gl.createVertexArray())
  const texture = () => { const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t)
    for (const [k, v] of [[gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR]]) gl.texParameteri(gl.TEXTURE_2D, k, v)
    return t }
  const image = (src, w, h) => { const t = texture()
    const c = document.createElement('canvas'); c.width = w; c.height = h; c.getContext('2d').drawImage(src, 0, 0, w, h)
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, c)
    gl.generateMipmap(gl.TEXTURE_2D); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR)
    return {t, size:[w, h]} }
  const target = (w, h) => { const t = texture(); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null)
    const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0); return {t, f, w, h} }
  let W = 0, H = 0, T = null
  const game = image(art.game, art.game.naturalWidth, art.game.naturalHeight)
  function draw(name, to, values, clip) {
    const {p, at} = programs[name]; gl.useProgram(p)
    const w = to ? to.w : W, h = to ? to.h : H
    gl.bindFramebuffer(gl.FRAMEBUFFER, to ? to.f : null); gl.viewport(0, 0, w, h)
    let unit = 0
    for (const [key, v] of Object.entries({res:[w, h], ...values})) {
      if (!at[key]) continue
      const [loc, type] = at[key]
      if (type === gl.SAMPLER_2D) { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, v); gl.uniform1i(loc, unit++) }
      else if (type === gl.FLOAT) gl.uniform1f(loc, v)
      else gl[`uniform${v.length}fv`](loc, v)
    }
    if (clip) { gl.enable(gl.SCISSOR_TEST); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA)
      const [x, y, cw, ch] = clip; gl.scissor(Math.floor(x), Math.floor(h - y - ch), Math.ceil(cw), Math.ceil(ch)) }
    gl.drawArrays(gl.TRIANGLES, 0, 3); gl.disable(gl.SCISSOR_TEST); gl.disable(gl.BLEND)
  }
  function frost(from, a, b, radius) {
    draw('small', a, {a:from.t})
    const s = Math.max(.01, radius / 4 / Math.SQRT2)
    for (let i = 0; i < 2; i++) { draw('blur', b, {a:a.t, dir:[s, 0]}); draw('blur', a, {a:b.t, dir:[0, s]}) }
  }
  const around = (r, m) => [r[0] - m, r[1] - m, r[2] + 2 * m, r[3] + 2 * m]
  return function render(f) {
    const {dpr} = f, w = Math.round(innerWidth * dpr), h = Math.round(innerHeight * dpr)
    if (w !== W || h !== H) {
      if (T) for (const t of Object.values(T)) { gl.deleteTexture(t.t); gl.deleteFramebuffer(t.f) }
      canvas.width = W = w; canvas.height = H = h
      const q = [Math.ceil(w / 4), Math.ceil(h / 4)]
      T = {back:target(w, h), scene:target(w, h), a:target(...q), b:target(...q), c:target(...q)}
    }
    const px = r => r.map(v => v * dpr)
    const common = {dpr, tint:f.tint[0], tint2:f.tint[1], night:f.night}
    draw('desk', T.back, {night:f.night})
    draw('copy', T.scene, {a:T.back.t})
    if (f.win.alpha > .004) {
      frost(T.back, T.a, T.b, 60 * dpr)
      const r = px(f.win.rect)
      draw('glass', T.scene, {...common, soft:T.a.t, r, rad:f.win.rad * dpr, alpha:f.win.alpha, density:.84, shadow:.42}, around(r, 64 * dpr))
    }
    const s = px(f.pane.rect)
    draw('pane', T.scene, {...f.pane, a:game.t, img:game.size, b:game.t, img2:game.size, r:s, rad:f.pane.rad * dpr, sheet:f.sheet, dpr}, around(s, 24 * dpr))
    draw('copy', null, {a:T.scene.t})
    if (f.panels.length) frost(T.scene, T.c, T.b, 44 * dpr)
    for (const g of f.panels) {
      const r = px(g.rect)
      draw('glass', null, {...common, soft:T.c.t, r, rad:g.rad * dpr, alpha:g.alpha, density:.6, shadow:.36}, around(r, 60 * dpr))
    }
  }
}
