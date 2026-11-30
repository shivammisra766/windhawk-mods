/* Constellation: the laptop as a night sky. Categories are constellations, apps are stars,
   the phone is a moon with notification satellites. A List toggle reflows the same stars into A-Z columns. */
(() => {
  const st = { list: false, phone: false, tab: "alerts", flip: null, settled: false, focusMoon: false, noFocusOpen: false,
    raf: 0, px: 0, py: 0, tx: 0, ty: 0 };
  const SKY_HUE = { AI: "255,206,128", Code: "128,222,255", Chat: "214,166,255", Web: "150,178,255", Media: "255,160,150", Office: "134,230,192", System: "206,212,244" };
  // fx, fy = cluster centre as a fraction of the viewport; ex, ey = ellipse stretch of the packing spiral
  const PLAN = { AI: [0.355, 0.2, 1.2, 0.8], Chat: [0.635, 0.2, 1.5, 0.7], Code: [0.17, 0.36, 1.15, 1], Web: [0.85, 0.29, 1, 1],
    Media: [0.845, 0.69, 1.15, 0.85], Office: [0.15, 0.785, 1.35, 0.75], System: [0.5, 0.745, 2.4, 0.75] };
  // where each constellation's name sits (top-left of the label, fraction of the viewport); reserved before stars are placed
  const NAME_AT = { AI: [0.335, 0.115], Chat: [0.735, 0.185], Code: [0.026, 0.12], Web: [0.9, 0.275], Media: [0.765, 0.545], Office: [0.026, 0.84], System: [0.265, 0.63] };
  const ORDER = ["AI", "Chat", "Code", "Web", "Media", "Office", "System"];
  const SMALL = 36, PIN = 52;
  // review hook: futures.html?c=constellation#list,phone,call opens straight into those states
  { const h = location.hash.slice(1).split(","); st.list = h.includes("list"); st.phone = h.includes("phone"); st.tab = h.includes("apps") ? "apps" : "alerts";
    if (h.includes("call")) addEventListener("DOMContentLoaded", () => { SK.S.phone.call = { name: "Amma", state: "ringing" }; SK.render(); }); }
  const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

  const rng = (seed) => { let a = 0; for (const c of seed) a = (a * 31 + c.charCodeAt(0)) | 0; return () => { a |= 0; a = (a + 0x6d2b79f5) | 0; let t = Math.imul(a ^ (a >>> 15), 1 | a); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; };
  const labelW = (n, px = 6.7) => Math.round(n.length * px + 18);
  const hit = (a, b) => a.l < b.r && a.r > b.l && a.t < b.b && a.b > b.t;

  /* ---------- layout (cached per viewport + pinned set) ---------- */
  let cache = null;
  function layout() {
    const W = innerWidth, H = innerHeight, key = `${W}x${H}|${SK.S.pinned.join(",")}`;
    if (cache && cache.key === key) return cache;
    const pinned = new Set(SK.S.pinned);
    const moon = { x: Math.round(W / 2), y: Math.round(H * 0.4), r: 64 };
    const bounds = { l: 24, t: 98, r: W - 24, b: H - 108 };
    const placed = [];
    const stars = {}, lines = [], names = [];
    const free = (rc) => rc.l >= bounds.l && rc.r <= bounds.r && rc.t >= bounds.t && rc.b <= bounds.b
      && !placed.some((p) => hit(p, rc))
      && Math.hypot(Math.max(rc.l - moon.x, 0, moon.x - rc.r), Math.max(rc.t - moon.y, 0, moon.y - rc.b)) > moon.r + 62;
    for (const cat of ORDER) {
      const nx = Math.round(W * NAME_AT[cat][0]), ny = Math.round(H * NAME_AT[cat][1]), nw = cat.length * 9.5 + 40;
      placed.push({ l: nx - 6, r: nx + nw, t: ny - 4, b: ny + 30 });
      names.push({ cat, x: nx, y: ny, n: SK.APPS.filter((a) => SK.category(a.name) === cat).length });
    }
    for (const cat of ORDER) {
      const [fx, fy, ex, ey] = PLAN[cat], cx = W * fx, cy = H * fy, rnd = rng(cat);
      const apps = SK.APPS.filter((a) => SK.category(a.name) === cat)
        .sort((a, b) => (pinned.has(b.name) - pinned.has(a.name)) || a.name.localeCompare(b.name));
      const pts = [];
      apps.forEach((a, i) => {
        const pin = pinned.has(a.name), pad = apps.length > 20 ? 3 + rnd() * 9 : 6 + rnd() * 13;
        const w = (pin ? Math.max(PIN, labelW(a.name)) : SMALL) + pad, up = (pin ? PIN / 2 : SMALL / 2) + pad / 2, down = (pin ? PIN / 2 + 20 : SMALL / 2) + pad / 2;
        const a0 = rnd() * Math.PI * 2;
        for (let t = 0; t < 6000; t++) {
          const ang = a0 + t * 0.37, rad = i === 0 ? t * 0.6 : 10 + t * 0.85;
          const x = cx + Math.cos(ang) * rad * ex, y = cy + Math.sin(ang) * rad * ey;
          const rc = { l: x - w / 2, r: x + w / 2, t: y - up, b: y + down };
          if (free(rc)) { placed.push(rc); stars[a.name] = { x: Math.round(x), y: Math.round(y), pin, cat, tw: rnd() }; pts.push([x, y, pin]); break; }
        }
      });
      // constellation lines: minimum spanning tree over the brightest dozen
      const P = pts.slice(0, 12), inT = [0], segs = [];
      while (inT.length < P.length) {
        let best = null, bd = Infinity;
        for (const i of inT) P.forEach((q, j) => { if (inT.includes(j)) return; const d = Math.hypot(P[i][0] - q[0], P[i][1] - q[1]); if (d < bd) { bd = d; best = [i, j]; } });
        inT.push(best[1]); segs.push(best);
      }
      segs.forEach(([i, j]) => lines.push({ x1: P[i][0], y1: P[i][1], x2: P[j][0], y2: P[j][1], cat, bright: P[i][2] && P[j][2] }));
    }
    // List layout: A-Z columns left of the moon's list position
    const listMoon = { x: W - 170, y: moon.y };
    const x0 = 40, x1 = W - 340, y0 = 104, y1 = H - 112, rowH = 28, rows = Math.floor((y1 - y0) / rowH);
    const seq = []; SK.groups.forEach(([L, as]) => { seq.push({ head: L }); as.forEach((a) => seq.push({ app: a.name })); });
    const cells = []; let col = 0, r = 0;
    seq.forEach((it) => { if (it.head && r >= rows - 1) { col++; r = 0; } if (r >= rows) { col++; r = 0; } cells.push({ ...it, col, row: r }); r++; });
    const cols = col + 1, colW = Math.min(260, Math.floor((x1 - x0) / cols));
    const list = {}, heads = [];
    cells.forEach((c) => { const x = x0 + c.col * colW, y = y0 + c.row * rowH; if (c.head) heads.push({ L: c.head, x, y }); else list[c.app] = { x, y, w: colW - 10, col: c.col }; });
    // background dust
    const dr = rng("dust"), dust = [];
    for (let i = 0; i < 240; i++) dust.push(`<circle cx="${(dr() * W).toFixed(1)}" cy="${(dr() * H).toFixed(1)}" r="${(0.35 + dr() * dr() * 1.1).toFixed(2)}" opacity="${(0.18 + dr() * 0.5).toFixed(2)}"${i % 7 === 0 ? ` class="tw" style="animation-delay:-${(dr() * 6).toFixed(2)}s"` : ""}/>`);
    cache = { key, W, H, moon, listMoon, stars, lines, names, list, heads, rowH, dust: dust.join("") };
    return cache;
  }

  /* ---------- render ---------- */
  const timeNow = () => new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  const moonPos = (L) => (st.list ? L.listMoon : L.moon);

  function starHtml(a, L) {
    const s = L.stars[a.name]; if (!s) return "";
    const pos = st.list ? L.list[a.name] : null;
    const style = st.list ? `left:${pos.x}px;top:${pos.y}px;width:${pos.w}px` : `left:${s.x}px;top:${s.y}px;--tw:-${(s.tw * 7).toFixed(2)}s`;
    const name = SK.esc(a.name);
    return `<button class="app star${s.pin ? " pin" : ""}" data-app="${name}" style="${style};--hue:${SKY_HUE[s.cat]}"${st.list ? ` title="${name}"` : ""}><span class="glow" aria-hidden="true"></span>${SK.appImg(a, st.list ? 20 : s.pin ? 34 : 24)}<span class="lbl">${name}</span></button>`;
  }

  function moonHtml(L) {
    const p = SK.S.phone, m = moonPos(L), call = p.call;
    const sats = p.notifs.map((n, i) => {
      const r = 84 + (i % 3) * 9, d = 26 + i * 7, a = Math.round((360 / Math.max(1, p.notifs.length)) * i + 20);
      return `<span class="orbit" style="--a:${a}deg;--d:${d}s"><i style="--r:${r}px;--c:${n.color}"></i></span>`;
    }).join("");
    let cap;
    if (call && !st.phone) {
      cap = call.state === "ringing"
        ? `<div class="cst-cap call" role="alert"><span><b>${SK.esc(call.name)}</b> is calling</span><span class="btns"><button class="rej" data-act="reject">${SK.ic("hang")}Decline</button><button class="ans" data-act="answer">${SK.ic("phone")}Answer</button></span></div>`
        : `<div class="cst-cap call"><span>On call with <b>${SK.esc(call.name)}</b>, <span data-calltime>0:00</span></span><span class="btns"><button class="rej" data-act="end">${SK.ic("hang")}End</button></span></div>`;
    } else {
      const bits = [SK.linkWord(), p.notifs.length ? `${p.notifs.length} alert${p.notifs.length > 1 ? "s" : ""}` : "", p.dnd ? "Do not disturb" : ""].filter(Boolean).join(", ");
      cap = `<div class="cst-cap"><b>${SK.esc(p.name)}</b><span>${bits}</span></div>`;
    }
    const label = `${p.name}, battery ${p.battery}%${p.charging ? " charging" : ""}, ${SK.linkWord()}, ${p.notifs.length} notifications${call ? ", call from " + call.name : ""}. Open phone`;
    return `<div class="cst-moonwrap link-${p.link}${call?.state === "ringing" ? " ringing" : ""}" style="left:${m.x}px;top:${m.y}px">
      <span class="track" aria-hidden="true"></span><span class="pulse" aria-hidden="true"></span>
      <span class="sats" aria-hidden="true">${p.link === "offline" ? "" : sats}</span>
      <button class="cst-moon" data-act="cst-moon" aria-expanded="${st.phone}" aria-label="${SK.esc(label)}">
        <b data-clock>${timeNow()}</b><span>${SK.bat()}</span></button>
      ${cap}</div>`;
  }

  function phoneHtml(L) {
    if (!st.phone) return "";
    const p = SK.S.phone, m = moonPos(L), w = 336, h = Math.min(640, L.H - 150);
    const left = st.list ? m.x - 96 - w : m.x + 96;
    const top = Math.max(52, Math.min(L.H - 104 - h, m.y - h / 2));
    const now = new Date(), t = st.tab;
    const stack = t === "alerts"
      ? `${SK.phNotifs()}${p.notifs.length ? '<button class="clear" data-act="clear">Clear all</button>' : ""}`
      : SK.phApps();
    return `<aside class="cst-phone${st.phoneEnter ? " enter" : ""}" style="left:${left}px;top:${top}px;height:${h}px" aria-label="${SK.esc(p.name)}">
      <div class="scr${p.link === "offline" ? " off" : ""}">
        <div class="sbar"><span>${SK.esc(p.name)}, ${SK.linkWord()}</span><span class="bt">${SK.bat()}</span></div>
        <button class="close" data-act="cst-close" aria-label="Close phone">${SK.ic("x")}</button>
        <div class="clk">${timeNow()}</div>
        <div class="date">${now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</div>
        ${SK.phCall()}${SK.phActs()}
        <div class="ptabs" role="tablist"><button role="tab" aria-selected="${t === "alerts"}" data-act="cst-tab" data-id="alerts">Alerts${p.notifs.length ? ` <small>${p.notifs.length}</small>` : ""}</button><button role="tab" aria-selected="${t === "apps"}" data-act="cst-tab" data-id="apps">Phone apps</button></div>
        <div class="stack scroll">${stack}</div>
        <div class="synthetic">Phone content is sample data</div>
      </div></aside>`;
  }

  function render() {
    const L = layout();
    const sky = SK.CATS.map((c) => SK.APPS.filter((a) => SK.category(a.name) === c).map((a) => starHtml(a, L)).join("")).join("");
    const lines = st.list ? "" : `<svg class="cst-lines" width="${L.W}" height="${L.H}" aria-hidden="true">${L.lines.map((l) => `<line x1="${l.x1.toFixed(1)}" y1="${l.y1.toFixed(1)}" x2="${l.x2.toFixed(1)}" y2="${l.y2.toFixed(1)}" style="--hue:${SKY_HUE[l.cat]}"${l.bright ? ' class="b"' : ""}/>`).join("")}</svg>`;
    const names = st.list ? "" : L.names.map((n) => `<div class="cst-name" style="left:${n.x}px;top:${n.y}px;--hue:${SKY_HUE[n.cat]}">${n.cat}<small>${n.n}</small></div>`).join("");
    const heads = st.list ? L.heads.map((h) => `<div class="cst-head" style="left:${h.x}px;top:${h.y}px">${h.L}</div>`).join("") : "";
    const cls = ["c-constellation", st.list ? "list" : "", st.phone ? "phone-open" : "", st.settled ? "settled" : ""].filter(Boolean).join(" ");
    return `<section class="${cls}" aria-label="Start">
      <svg class="cst-dust" width="${L.W}" height="${L.H}" aria-hidden="true">${L.dust}</svg>
      <div class="cst-sky" role="group" aria-label="${st.list ? "All apps, A to Z" : "Apps by constellation"}">${lines}${names}${heads}${sky}</div>
      ${moonHtml(L)}${phoneHtml(L)}
      <footer class="cst-horizon">
        <div class="side l">${SK.me()}<div class="seg" role="group" aria-label="Layout"><button data-act="cst-sky" aria-pressed="${!st.list}">Sky</button><button data-act="cst-list" aria-pressed="${st.list}">List</button></div></div>
        <div class="side r">${SK.places(true)}${SK.powerBtn()}</div>
      </footer>
    </section>`;
  }

  /* ---------- behaviour ---------- */
  function snapshot() {
    const L = layout(), m = moonPos(L), pts = {};
    for (const [n, s] of Object.entries(L.stars)) {
      if (st.list) { const p = L.list[n]; pts[n] = [p.x + 14, p.y + L.rowH / 2]; } else pts[n] = [s.x, s.y];
    }
    return { pts, moon: [m.x, m.y] };
  }
  function setView(list) {
    if (st.list === list) return;
    st.flip = reduced() ? null : snapshot();
    st.list = list; st.phone = false;
    SK.render();
  }
  function setPhone(open, focusMoon) {
    if (st.phone === open) return;
    st.phone = open; st.phoneEnter = open; st.focusMoon = !!focusMoon; SK.render();
  }

  function playFlip(root) {
    const f = st.flip; st.flip = null; if (!f) return;
    const L = layout(), ease = "cubic-bezier(0.23,1,0.32,1)";
    root.querySelectorAll(".star").forEach((el) => {
      const n = el.dataset.app, o = f.pts[n]; if (!o) return;
      let nx, ny, col;
      if (st.list) { const p = L.list[n]; nx = p.x + 14; ny = p.y + L.rowH / 2; col = p.col; } else { nx = L.stars[n].x; ny = L.stars[n].y; col = Math.round(nx / 260); }
      el.animate([{ transform: `translate(${o[0] - nx}px, ${o[1] - ny}px)` }, { transform: "none" }], { duration: 260, delay: col * 8, easing: ease, fill: "backwards" });
    });
    const m = moonPos(L), mw = root.querySelector(".cst-moonwrap");
    mw?.animate([{ transform: `translate(${f.moon[0] - m.x}px, ${f.moon[1] - m.y}px)` }, { transform: "none" }], { duration: 300, easing: ease });
    root.querySelectorAll(".cst-lines, .cst-name, .cst-head").forEach((el) => el.animate([{ opacity: 0 }, { opacity: 0, offset: 0.4 }, { opacity: 1 }], { duration: 320, easing: "ease-out" }));
  }

  function paint(root) {
    root.querySelector(".cst-dust").style.transform = `translate3d(${(st.px * -14).toFixed(2)}px, ${(st.py * -10).toFixed(2)}px, 0)`;
    root.querySelector(".cst-sky").style.transform = st.list ? "" : `translate3d(${(st.px * 5).toFixed(2)}px, ${(st.py * 4).toFixed(2)}px, 0)`;
  }
  function loop() {
    st.px += (st.tx - st.px) * 0.12; st.py += (st.ty - st.py) * 0.12;
    const root = SK.host().querySelector(".c-constellation");
    if (!root) { st.raf = 0; return; }
    paint(root);
    st.raf = Math.abs(st.tx - st.px) + Math.abs(st.ty - st.py) > 0.002 ? requestAnimationFrame(loop) : 0;
  }
  const kick = () => { if (!st.raf && !reduced()) st.raf = requestAnimationFrame(loop); };

  function after(host) {
    const root = host.querySelector(".c-constellation"); if (!root) return;
    st.settled = true; st.phoneEnter = false;
    playFlip(root);
    if (!reduced() && (st.px || st.py)) paint(root); // keep the parallax offset across re-renders
    root.addEventListener("pointermove", (e) => { if (st.list || reduced()) return; st.tx = e.clientX / innerWidth - 0.5; st.ty = e.clientY / innerHeight - 0.5; kick(); });
    const moon = root.querySelector(".cst-moon");
    moon.addEventListener("mousedown", (e) => e.preventDefault());
    moon.addEventListener("focus", () => { if (!st.noFocusOpen && !st.phone) setPhone(true); });
    if (st.focusMoon) { st.focusMoon = false; st.noFocusOpen = true; moon.focus({ preventScroll: true }); st.noFocusOpen = false; }
    root.addEventListener("click", (e) => {
      const b = e.target.closest("[data-act]");
      if (b) {
        const a = b.dataset.act;
        if (a === "cst-moon") { e.stopPropagation(); setPhone(true); return; }
        if (a === "cst-close") { e.stopPropagation(); setPhone(false, true); return; }
        if (a === "cst-sky" || a === "cst-list") { e.stopPropagation(); setView(a === "cst-list"); return; }
        if (a === "cst-tab") { e.stopPropagation(); st.tab = b.dataset.id; SK.render(); return; }
        if (a === "answer" && !st.phone) st.phone = true; // the kit re-renders right after this
        return;
      }
      if (e.target.closest("button, input, form, a, .cst-phone, .cst-horizon, .cst-cap")) return;
      if (st.phone) setPhone(false); else SK.closeStart();
    });
  }

  function teardown(host) {
    if (st.raf) cancelAnimationFrame(st.raf);
    Object.assign(st, { raf: 0, px: 0, py: 0, tx: 0, ty: 0, phone: false, settled: false, flip: null, focusMoon: false });
    const s = host?.querySelector?.(".cst-sky"); if (s) s.style.transform = "";
  }

  // Esc closes the phone before it closes Start (capture phase runs before the kit's handler)
  window.addEventListener("keydown", (e) => {
    // arrow hops measure real positions, so land any in-flight Sky/List reflow first
    if (e.key.startsWith("Arrow")) SK.host().querySelectorAll(".c-constellation .star, .c-constellation .cst-moonwrap").forEach((el) => el.getAnimations().forEach((a) => a.finish()));
    if (e.key !== "Escape" || !st.phone || SK.S.phone.replying || !SK.host().querySelector(".c-constellation")) return;
    e.stopImmediatePropagation(); e.preventDefault(); setPhone(false, true);
  }, true);
  addEventListener("resize", () => { if (SK.host().querySelector(".c-constellation")) SK.render(); });

  window.CONCEPTS = window.CONCEPTS || {};
  window.CONCEPTS.constellation = { host: "full", render, after, teardown };
})();
