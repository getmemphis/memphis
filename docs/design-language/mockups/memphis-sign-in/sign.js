// from the windows sign-in to memphis. one function of time: draw(c, t, ready)
// t is seconds since memphis.exe started, ready is when the desktop can be shown.
const INK = '#14103D', DUSK = '#2A2650', LINE = '#3B3668', B = '#3B34E0', V = '#5A52FF', P = '#FF6F9F', Y = '#FFD02E', M = '#5FE0C8', W = '#FFFFFF', TAU = Math.PI * 2, SW = 1920, SH = 1080;
const clamp = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x)), span = (t, a, d) => clamp((t - a) / d);
const io = (x) => x < .5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2, out = (x) => 1 - Math.pow(1 - x, 3), back = (x) => 1 + 2.2 * Math.pow(x - 1, 3) + 1.2 * Math.pow(x - 1, 2);
const FONT = "Outfit, 'Segoe UI', sans-serif", UI = "'Segoe UI Variable', 'Segoe UI', Inter, system-ui, sans-serif";
// seconds
const T = { fade: .16, logo: .1, draw: .46, least: .62, light: .16, door: .62, bar: .34, hint: 5, help: 15 };
const LOGO = 2.3, DOOR = 100;
let soft;
const art = { wall: null, bar: null };
const blurred = () => { if (soft || !art.wall) return soft; let a = document.createElement('canvas'); a.width = 48; a.height = 27; a.getContext('2d').drawImage(art.wall, 0, 0, 48, 27); const b = document.createElement('canvas'); b.width = 384; b.height = 216; const q = b.getContext('2d'); q.imageSmoothingQuality = 'high'; q.drawImage(a, 0, 0, 384, 216); return soft = b; };
const cover = (c, i, z) => { const w = SW * z, h = SH * z; c.drawImage(i, (SW - w) / 2, (SH - h) / 2, w, h); };
// what windows shows before us. only here to have something to come from
function windows(c, t) {
  if (blurred()) { c.imageSmoothingQuality = 'high'; cover(c, blurred(), 1.02); } c.fillStyle = 'rgba(20,16,61,.45)'; c.fillRect(0, 0, SW, SH);
  c.fillStyle = Y; c.beginPath(); c.arc(960, 430, 120, 0, TAU); c.fill(); c.save(); c.beginPath(); c.arc(960, 430, 120, 0, TAU); c.clip(); c.fillStyle = P; c.beginPath(); c.arc(960, 400, 44, 0, TAU); c.fill(); c.beginPath(); c.arc(960, 540, 88, 0, TAU); c.fill(); c.restore();
  c.fillStyle = W; c.textAlign = 'center'; c.font = '600 52px ' + UI; c.fillText('chloë', 960, 640); c.font = '400 32px ' + UI; c.fillText('Welcome', 990, 730);
  for (let i = 0; i < 6; i++) { const p = ((t * .75 - i * .055) % 1 + 1) % 1, a = io(p) * TAU - TAU / 4; c.globalAlpha = p > .9 ? 0 : 1; c.beginPath(); c.arc(884 + Math.cos(a) * 17, 719 + Math.sin(a) * 17, 3, 0, TAU); c.fill(); } c.globalAlpha = 1;
}
function desktop(c, bar, z) {
  if (art.wall) cover(c, art.wall, z); else { c.fillStyle = B; c.fillRect(0, 0, SW, SH); }
  if (art.bar && bar > 0) c.drawImage(art.bar, 0, SH - 126 + (1 - bar) * 140, SW, 126);
}
// little things around the logo. one more for every part that is ready
const BITS = [[-62, 60, 'dot', M], [312, 84, 'zig', P], [-88, 176, 'arch', V], [274, 190, 'half', M], [18, 12, 'plus', Y], [236, 18, 'ring', V], [-126, 104, 'zig', Y], [352, 150, 'dot', Y]];
function bit(c, k, col, s) { c.strokeStyle = c.fillStyle = col; c.lineWidth = 6; c.lineCap = c.lineJoin = 'round'; c.beginPath();
  if (k === 'dot') { c.arc(0, 0, 8, 0, TAU); c.fill(); } else if (k === 'ring') { c.arc(0, 0, 8, 0, TAU); c.stroke(); } else if (k === 'half') { c.arc(0, 5, 11, Math.PI, 0); c.fill(); } else if (k === 'arch') { c.moveTo(-8, 10); c.lineTo(-8, 0); c.arc(0, 0, 8, Math.PI, 0); c.lineTo(8, 10); c.stroke(); } else if (k === 'plus') { c.moveTo(-8, 0); c.lineTo(8, 0); c.moveTo(0, -8); c.lineTo(0, 8); c.stroke(); } else { c.moveTo(-15, 4); c.lineTo(-7.5, -4); c.lineTo(0, 4); c.lineTo(7.5, -4); c.lineTo(15, 4); c.stroke(); } }
const arch = (c, x, r) => { c.moveTo(x - r, 200); c.lineTo(x - r, 105); c.arc(x, 105, r, Math.PI, 0); c.lineTo(x + r, 200); }, LEN = 190 + Math.PI * 31;
function leg(c, x, p, col) { if (p <= 0) return; c.strokeStyle = col; c.lineWidth = 36; c.lineCap = 'butt'; c.lineJoin = 'round'; c.setLineDash([LEN * p, 999]); c.beginPath(); arch(c, x, 31); c.stroke(); c.setLineDash([]); }
// when the door opens: as soon as we're ready, but never before the logo is there
const opens = (ready) => Math.max(ready, T.least), done = (ready) => opens(ready) + T.light + T.door + T.bar * .6;
function draw(c, t, ready, off) {
  const at = opens(ready), lit = out(span(t, at, T.light)), e = io(span(t, at + T.light * .7, T.door)), bar = span(t, at + T.light * .7 + T.door * .8, T.bar);
  if (e >= 1) { desktop(c, bar < 1 ? back(bar) : 1, 1); return; }
  c.fillStyle = '#000000'; c.fillRect(0, 0, SW, SH); c.globalAlpha = span(t, 0, T.fade); c.fillStyle = INK; c.fillRect(0, 0, SW, SH); c.globalAlpha = 1;
  const k = LOGO * Math.pow(DOOR / LOGO, e), f = Math.min(1, e * 1.5), fx = 960 + (97 - 128) * LOGO * (1 - f), fy = 540 + (158 - 128) * LOGO * (1 - f);
  const world = () => { c.translate(fx, fy); c.scale(k, k); c.translate(-97, -158); };
  c.save(); world();
  // further away, so they pass by slower
  const n = Math.min(BITS.length, Math.floor(clamp(t / at) * BITS.length + .001));
  BITS.forEach(([x, y, s, col], i) => { const born = (i + 1) / BITS.length * at, p = back(span(t, born, .3)); if (t < born) return; c.save(); c.translate(x, y); c.scale(p, p); c.rotate(Math.sin(t * 1.3 + i * 2) * .22); bit(c, s, col); c.restore(); });
  const a = io(span(t, T.logo, T.draw)), b = io(span(t, T.logo + .08, T.draw));
  c.save(); c.translate(8, 8); leg(c, 159, b, DUSK); leg(c, 97, a, DUSK); c.restore(); leg(c, 159, b, Y);
  // the striped leg. it keeps moving, so you can tell nothing is stuck
  const s = span(t, T.logo + .08 + T.draw * .7, .18); if (s > 0) { c.save(); c.beginPath(); c.rect(172, 200 - 60 * out(s), 36, 60); c.clip(); c.fillStyle = W; c.fillRect(172, 140, 36, 60); c.fillStyle = INK; const o = Math.max(0, t - .7) * 30 % 24; for (let y = 104; y < 224; y += 24) c.fillRect(172, y + o, 36, 12); c.restore(); }
  leg(c, 97, a, P); c.restore();
  if (lit > 0) { c.save(); c.save(); world(); c.beginPath(); c.rect(84, 201 - 110 * lit, 26, 112 * lit); c.restore(); c.clip(); c.save(); world(); c.beginPath(); arch(c, 97, 13); c.closePath(); c.restore(); c.clip(); desktop(c, bar < 1 ? back(bar) : 1, 1.12 - .12 * e); c.restore(); }
  // only on slow days
  c.textAlign = 'center'; const h = span(t, T.hint, .4) * (1 - lit); if (h > 0) { c.globalAlpha = h; c.fillStyle = W; c.font = '700 44px ' + FONT; c.fillText(t > T.help ? 'Still not there' : 'Almost there', 960, 850); c.fillStyle = '#B9B5DC'; c.font = '400 28px ' + UI; c.fillText(t > T.help ? 'Press Esc for the Windows desktop' : 'Windows is still waking up', 960, 896); c.globalAlpha = 1; }
}
// the whole thing, with windows before it
const BEFORE = 1.5, GONE = .22;
function scene(c, t, ready) { if (t < BEFORE) windows(c, t); else if (t < BEFORE + GONE) { windows(c, t); c.fillStyle = 'rgba(0,0,0,' + span(t, BEFORE, GONE - .04) + ')'; c.fillRect(0, 0, SW, SH); } else draw(c, t - BEFORE - GONE, ready); }
function load(then) { const one = (k, src) => new Promise((r) => { if (art[k]) return r(); const i = new Image(); i.onload = () => { art[k] = i; r(); }; i.onerror = r; i.src = src; }); Promise.all([one('wall', WALL), one('bar', BAR), document.fonts ? document.fonts.load('700 40px Outfit').catch(() => 0) : 0]).then(then); }
function fit(cv) { const d = Math.min(2, window.devicePixelRatio || 1), w = Math.round((cv.clientWidth || 960) * d), h = Math.round((cv.clientHeight || 540) * d); if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; } const c = cv.getContext('2d'), k = Math.max(w / SW, h / SH); c.setTransform(k, 0, 0, k, (w - SW * k) / 2, (h - SH * k) / 2); return c; }
// loops it on a canvas, waiting a bit on the desktop. returns a function that stops it
function loop(cv, ready, rest = 2.2) { let raf = 0, t0 = 0, seen = true; const len = BEFORE + GONE + done(ready) + rest, calm = matchMedia('(prefers-reduced-motion: reduce)').matches; const go = (n) => { raf = requestAnimationFrame(go); if (!seen) return; t0 = t0 || n; cv.t = (n - t0) / 1000 % len; scene(fit(cv), cv.t, ready); };
  load(() => { if (calm) scene(fit(cv), BEFORE + GONE + .9, 9); else raf = requestAnimationFrame(go); }); cv.replay = () => { t0 = 0; }; const o = window.IntersectionObserver ? new IntersectionObserver((e) => { seen = e[e.length - 1].isIntersecting; }) : null; if (o) o.observe(cv); return () => { cancelAnimationFrame(raf); if (o) o.disconnect(); }; }
