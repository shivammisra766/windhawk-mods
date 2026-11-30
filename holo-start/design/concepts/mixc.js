/* Concept "Bloom then holo" (mixc). One continuous entrance in two stages:
   1. the top bar's island pill blooms down as Island bloom's near-black liquid shape, fused to the top edge;
   2. the liquid keeps flowing: its body narrows into a neck and stretches into the phone, the black spreads out from
      the island and thins into Holo's cobalt space, and the glass-tile wings (pinned, then the whole A-Z library)
      unfold on both sides. The phone stays hanging from the island on that liquid neck, with its own island pill
      (time, call state, DND / ring) exactly where the bar's island was, and keeps Holo's 3D tilt (it pivots on its
      top centre, where it hangs, so the neck joint never breaks).
   Everything is driven from two progress values (a = stage 1, s = stage 2) by one rAF loop, so the entrance is
   interruptible both ways: closing mid-entrance collapses from wherever it is, reopening mid-close resumes.
   The kit hides #start synchronously on close, so the close plays on a frozen clone ("ghost") outside #start.
   Host "full". */
(() => {
  window.CONCEPTS = window.CONCEPTS || {};
  const QS = new URLSearchParams(location.search);
  const SLOW = Math.max(1, +QS.get("mixcslow") || 1); // review only: slows the entrance/exit for frame captures
  const REST = { x: 3, y: -5 };
  const MAXT = 8;
  const T1 = 180 * SLOW, T2 = 270 * SLOW, T2AT = 160 * SLOW;   // stage 1, stage 2, stage 2 start (overlaps stage 1)
  const C2 = 120 * SLOW, C1 = 100 * SLOW, C1AT = 80 * SLOW;    // close: stage 2 back, then stage 1 back (<= 200ms)
  const PHONE_AT = 0.6;  // s at which the liquid body has become the phone and the real 3D phone takes over
  const M = {
    tab: "alerts", live: false, keyOn: false, raf: 0, tick: 0,
    tilt: { x: REST.x, y: REST.y, vx: 0, vy: 0, tx: REST.x, ty: REST.y },
    y: 0, ty: 0, jumpL: null, railL: undefined, top: undefined,
    a: 1, s: 1, anim: null, ghost: null, geo: null, onResize: null,
  };
  const reduce = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  const $ = (s, r) => r.querySelector(s);
  const $$ = (s, r) => [...r.querySelectorAll(s)];
  const clamp01 = (v) => Math.min(1, Math.max(0, v));
  const lerp = (a, b, t) => a + (b - a) * t;
  const eOut2 = (t) => 1 - (1 - t) * (1 - t);
  const hhmm = () => new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  const elapsed = (c) => { if (!c || !c.t0) return "0:00"; const s = Math.floor((Date.now() - c.t0) / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };

  /* ---------- drum geometry (Holo) ---------- */
  const R = 760, F = 190, FE = 320, TOPV = -F + 48, BOTV = F - 48;
  const PIN = { w: 108, h: 104, phi: 19.5, step: 9.4 };
  const LIB = { w: 92, h: 96, phi: 17.5, step: 7.6, per: 4 };
  const GAP = 8;
  const place = (phi) => {
    const rad = (phi * Math.PI) / 180;
    return `translate3d(${(R * Math.sin(rad)).toFixed(1)}px,0,${(R * (1 - Math.cos(rad))).toFixed(1)}px) rotateY(${(-phi).toFixed(2)}deg)`;
  };
  let LAY = null;
  function layout() {
    if (LAY) return LAY;
    const rows = [];
    const pinned = SK.S.pinned.filter((n) => SK.byName[n]);
    const half = Math.ceil(pinned.length / 2), sides = [pinned.slice(0, half), pinned.slice(half)];
    const pr = Math.max(1, Math.ceil(Math.max(sides[0].length, sides[1].length) / 3));
    for (let r = 0; r < pr; r++) {
      const cells = [];
      sides.forEach((names, s) => {
        const cols = Math.ceil(names.length / pr);
        for (let c = 0; c < cols; c++) {
          const n = names[c * pr + r]; if (!n) continue;
          const k = s === 0 ? cols - 1 - c : c;
          cells.push({ app: n, k, phi: (PIN.phi + k * PIN.step) * (s === 0 ? -1 : 1) });
        }
      });
      rows.push({ kind: "pin", h: PIN.h, cells });
    }
    rows.push({ kind: "head", h: 40, cells: [] });
    const seq = [];
    for (const [L, as] of SK.groups) { seq.push({ chip: L, n: as.length, L }); as.forEach((a) => seq.push({ app: a.name, L })); }
    for (let i = 0; i < seq.length; i += LIB.per * 2) {
      const cells = seq.slice(i, i + LIB.per * 2).map((c, j) => {
        const left = j < LIB.per, k = left ? LIB.per - 1 - j : j - LIB.per;
        return { ...c, k, phi: (LIB.phi + k * LIB.step) * (left ? -1 : 1) };
      });
      rows.push({ kind: "lib", h: LIB.h, cells, L: seq[i].L });
    }
    let p = 0;
    rows.forEach((r, i) => { if (i) p += (rows[i - 1].h + r.h) / 2 + (r.kind === "head" || rows[i - 1].kind === "head" ? 14 : GAP); r.pos = p; });
    const mid = rows[Math.floor((pr - 1) / 2)].pos + (pr % 2 ? 0 : (PIN.h + GAP) / 2);
    rows.forEach((r) => (r.pos -= mid));
    const chipRow = {};
    rows.forEach((r, i) => r.cells.forEach((c) => { if (c.chip) chipRow[c.chip] = i; }));
    const libTop = rows.findIndex((r) => r.kind === "head");
    LAY = { rows, chipRow, libTop, max: Math.max(0, rows[rows.length - 1].pos - BOTV), libY: rows[libTop].pos - TOPV + 20 };
    return LAY;
  }
  const clampY = (y) => Math.max(0, Math.min(layout().max, y));

  // prototype-only deep links for screenshots: ?c=mixc&mixc=apps | controls | call | at-S | y-900
  { const q = QS.get("mixc") || "";
    if (["apps", "controls"].includes(q)) M.tab = q;
    if (q === "call") setTimeout(() => document.getElementById("sim-call")?.click(), 0);
    const m = q.match(/^(at|y)-(\w+)$/);
    if (m) M.deep = m; }

  /* ---------- markup ---------- */
  function cellHtml(c, row) {
    const T = row.kind === "pin" ? PIN : LIB, d = `--d:${c.k};transform:${place(c.phi)};left:${-T.w / 2}px;top:${-T.h / 2}px`;
    if (c.chip) return `<div class="chip" role="heading" aria-level="3" data-l="${c.chip}" style="${d}"><b>${c.chip}</b><span>${c.n} app${c.n > 1 ? "s" : ""}</span></div>`;
    const a = SK.byName[c.app], n = SK.esc(c.app);
    return `<button class="app tile ${row.kind}" data-app="${n}" title="${n}" aria-label="${n}" data-x="${c.phi}" style="${d}">${SK.appImg(a, row.kind === "pin" ? 44 : 36)}<span>${n}</span></button>`;
  }
  function flowHtml() {
    return layout().rows.map((r, i) => {
      if (r.kind === "head") return `<div class="row head" data-r="${i}">
        <div class="hd" style="transform:${place(-29)}"><b>All apps</b></div>
        <div class="hd" style="transform:${place(29)}"><span>${SK.APPS.length} apps, A to Z. Scroll to browse</span></div></div>`;
      return `<div class="row ${r.kind}" data-r="${i}">${r.cells.map((c) => cellHtml(c, r)).join("")}</div>`;
    }).join("");
  }

  // the island pill that hangs in the neck, where the bar's island was
  function island() {
    const P = SK.S.phone, c = P.call, E = SK.esc;
    if (c && c.state === "ringing") return `<div class="isl ring" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub">calling</span></div>`;
    if (c) return `<div class="isl live" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub" data-mx-calltime>${elapsed(c)}</span></div>`;
    const st = (P.dnd ? `<span class="st" title="Do not disturb">${SK.ic("moon")}</span>` : "") + (P.ringing ? `<span class="st" title="Phone is ringing">${SK.ic("ring")}</span>` : "");
    return `<div class="isl" role="status" aria-label="${P.dnd ? "Do not disturb on. " : ""}${P.ringing ? "Ringing the phone. " : ""}Time">${st}<span data-clock>${hhmm()}</span></div>`;
  }

  function screen() {
    const P = SK.S.phone, t = M.tab, now = new Date();
    const link = P.link === "connected" ? "" : `<span class="lk ${P.link}">${P.link === "reconnecting" ? "Reconnecting" : "Offline"}</span>`;
    const tabs = [["alerts", `Alerts${P.notifs.length ? ` ${P.notifs.length}` : ""}`], ["apps", "Apps"], ["controls", "Controls"]]
      .map(([k, l]) => `<button role="tab" aria-selected="${t === k}" data-act="mixc-tab" data-id="${k}">${l}</button>`).join("");
    let body;
    if (t === "alerts") body = SK.phNotifs() + (P.notifs.length ? `<button class="clear" data-act="clear">Clear all</button>` : "");
    else if (t === "apps") body = SK.phApps() + `<span class="synthetic">Phone apps are sample data</span>`;
    else body = `${SK.phActs()}
      <div class="stat"><div><b>${P.battery}%</b><span>${P.charging ? "Charging" : "On battery"}</span></div><div class="cell"><i style="width:${P.battery}%"></i></div></div>
      <div class="stat"><div><b>${P.link === "connected" ? "Linked" : P.link === "reconnecting" ? "Linking" : "Offline"}</b><span>${SK.linkWord()}</span></div></div>
      <span class="synthetic">Phone content is sample data</span>`;
    return `<div class="sbar"><span>${SK.esc(P.name)}</span><span class="r">${link}${SK.bat()}</span></div>
      <div class="clock" data-mx-clock>${hhmm()}</div>
      <div class="date">${now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</div>
      ${SK.phCall()}
      <div class="phtabs" role="tablist" aria-label="Phone">${tabs}</div>
      <div class="stack scroll${P.link === "offline" ? " off" : ""}">${body}</div>`;
  }

  function render() {
    const P = SK.S.phone, c = P.call;
    const present = new Set(SK.groups.map(([L]) => L));
    const slices = Array.from({ length: 8 }, (_, i) => `<i class="slice" style="transform:translateZ(${-(i + 1) * 2}px)"></i>`).join("");
    return `<section class="c-mixc${c ? (c.state === "ringing" ? " ringing" : " oncall") : ""}" aria-label="Start">
      <div class="space" aria-hidden="true"><i class="floor"></i><i class="ink"></i></div>
      <svg class="liq" aria-hidden="true"><path d=""/></svg>
      <div class="stage">
        <div class="world">
          <div class="flow" role="group" aria-label="Pinned and all apps">${flowHtml()}</div>
          <div class="phonepos"><div class="enter"><div class="rig">
            ${slices}
            <svg class="neck" aria-hidden="true"><path d=""/></svg>
            <div class="face" aria-label="${SK.esc(P.name)}"><div class="screen">${screen()}</div><i class="gloss" aria-hidden="true"></i></div>
          </div></div><i class="reflect" aria-hidden="true"></i></div>
        </div>
      </div>
      ${island()}
      <nav class="rail" aria-label="All apps by letter">
        <button class="all" data-act="mixc-all"></button>
        ${SK.LETTERS.map((L) => `<button data-act="mixc-jump" data-l="${L}" ${present.has(L) ? "" : "disabled"} aria-label="Apps starting with ${L}">${L}</button>`).join("")}
      </nav>
      <div class="console">${SK.me()}<span class="sep"></span>${SK.places(false)}<span class="sep"></span>${SK.powerBtn()}</div>
    </section>`;
  }

  /* ---------- the liquid: one SVG path from the pill, through the bloom, to the neck + phone ---------- */
  function measure(root) {
    const bar = document.querySelector(".topbar .island");
    const br = bar ? bar.getBoundingClientRect() : { left: innerWidth / 2 - 75, top: 8, width: 150, height: 34 };
    const pp = $(".phonepos", root).getBoundingClientRect();
    const k = pp.width / 292;
    const pill = { cx: br.left + br.width / 2, y: br.top, w: br.width, h: br.height };
    const wp = pp.width, rp = 46 * k;
    let g = 14 * k, wn = pill.w + 20;
    // the neck must fit inside the phone's flat top edge, between its rounded corners
    if (wn / 2 + g > wp / 2 - rp) { g = Math.max(0, wp / 2 - rp - wn / 2); wn = Math.min(wn, wp - 2 * rp - 2 * g); }
    M.geo = { pill, cx: pp.left + pp.width / 2, phTop: pp.top, phBot: pp.bottom, wp, rp, g, wn, f: 24, blobW: 360, blobH: 220, blobR: 56, W: innerWidth, H: innerHeight };
    const nk = $(".neck path", root); if (nk) nk.setAttribute("d", neckPath(M.geo, k));
    const isl = $(".isl", root);
    if (isl) Object.assign(isl.style, { left: `${pill.cx - pill.w / 2}px`, top: `${pill.y}px`, width: `${pill.w}px`, height: `${pill.h}px`, borderRadius: `${pill.h / 2}px` });
    return M.geo;
  }

  // the settled neck, in the phone rig's own (unscaled) px with x = 0 at the phone's centre and y = 0 at its top
  // edge. Living inside the rig it tilts with the phone, so the joint never opens; it overshoots the screen's top
  // edge by 14px, which the tilt (pivoting on the phone's top centre) can never pull into view.
  function neckPath(G, k) {
    const n = G.wn / 2 / k, g = G.g / k, f = G.f / k, top = -G.phTop / k, K = 0.5523;
    const P = (x, y) => `${x.toFixed(2)} ${y.toFixed(2)}`;
    return `M${P(-n - f, top - 14)}L${P(n + f, top - 14)}L${P(n + f, top)}` +
      `C${P(n + f - f * K, top)} ${P(n, top + f - f * K)} ${P(n, top + f)}L${P(n, -g)}` +
      `C${P(n, -g + g * K)} ${P(n + g - g * K, 0)} ${P(n + g, 0)}L${P(n + g, 18)}L${P(-n - g, 18)}L${P(-n - g, 0)}` +
      `C${P(-n - g + g * K, 0)} ${P(-n, -g + g * K)} ${P(-n, -g)}L${P(-n, top + f)}` +
      `C${P(-n, top + f - f * K)} ${P(-n - f + f * K, top)} ${P(-n - f, top)}Z`;
  }

  function shape(a, s) {
    const G = M.geo, P = G.pill, cx = P.cx;
    // stage 1: detach -> attach (top edge rises to the screen edge, top corners square off), then fillets grow
    const a1 = clamp01(a / 0.45), a2 = clamp01((a - 0.45) / 0.55);
    const r0 = P.h / 2;
    const y0 = lerp(P.y, 0, a1);
    const rp1 = lerp(r0, 0, a1);
    const wp1 = lerp(P.w, G.blobW, eOut2(a));
    const y11 = lerp(P.y + P.h, G.blobH, eOut2(a));
    const rb1 = lerp(r0, G.blobR, a);
    const f = G.f * a2;
    // stage 2: the bloom narrows into a neck and stretches into the phone
    // (the liquid finishes becoming the phone at s = PHONE_AT, where the real phone takes over)
    const b = clamp01(s / PHONE_AT);
    let wp = lerp(wp1, G.wp, b), rp = lerp(rp1, G.rp, b);
    const wn = lerp(wp1 - 2 * rp1, G.wn, b), g = G.g * b;
    const yP = lerp(y0 + f, G.phTop, b);
    let y1 = lerp(y11, G.phBot, b), rb = lerp(rb1, G.rp, b);
    // from here the real phone covers the body: keep only the neck and its flare, tucked a few px under the
    // phone's top edge (the phone pivots on its top centre, so that joint never opens when it tilts)
    if (s >= PHONE_AT) return ""; // from here the neck lives inside the phone's 3D rig (see neckPath)
    const n = wn / 2, h = wp / 2, K = 0.5523;
    const L = (x, y) => `L${(cx + x).toFixed(2)} ${y.toFixed(2)}`;
    const Cb = (x1, y1_, x2, y2, x, y) => `C${(cx + x1).toFixed(2)} ${y1_.toFixed(2)} ${(cx + x2).toFixed(2)} ${y2.toFixed(2)} ${(cx + x).toFixed(2)} ${y.toFixed(2)}`;
    const right = [
      Cb(n + f - f * K, y0, n, y0 + f - f * K, n, y0 + f),          // top fillet (concave)
      L(n, yP - g),
      Cb(n, yP - g + g * K, n + g - g * K, yP, n + g, yP),          // flare into the phone (concave)
      L(h - rp, yP),
      Cb(h - rp + rp * K, yP, h, yP + rp - rp * K, h, yP + rp),     // phone top corner (convex)
      L(h, y1 - rb),
      Cb(h, y1 - rb + rb * K, h - rb + rb * K, y1, h - rb, y1),     // bottom corner
    ];
    const left = [
      L(-h + rb, y1),
      Cb(-h + rb - rb * K, y1, -h, y1 - rb + rb * K, -h, y1 - rb),
      L(-h, yP + rp),
      Cb(-h, yP + rp - rp * K, -h + rp - rp * K, yP, -h + rp, yP),
      L(-n - g, yP),
      Cb(-n - g + g * K, yP, -n, yP - g + g * K, -n, yP - g),
      L(-n, y0 + f),
      Cb(-n, y0 + f - f * K, -n - f + f * K, y0, -n - f, y0),
    ];
    return `M${(cx - n - f).toFixed(2)} ${y0.toFixed(2)}${L(n + f, y0)}${right.join("")}${left.join("")}Z`;
  }

  // paint every animated layer for progress (a, s) inside a section (live or ghost)
  function apply(root, a, s) {
    const G = M.geo; if (!G) return;
    const ka = clamp01(a * 2);
    const path = $(".liq path", root);
    if (path) {
      path.setAttribute("d", a <= 0 && s <= 0 ? "" : shape(a, s));
      path.style.fill = `rgb(${Math.round(lerp(28, 5, ka))},${Math.round(lerp(28, 5, ka))},${Math.round(lerp(28, 7, ka))})`;
    }
    const isl = $(".isl", root);
    if (isl) { const c = Math.round(lerp(28, 0, ka)); isl.style.backgroundColor = `rgba(${c},${c},${c},${lerp(0.92, 1, ka).toFixed(3)})`; }
    // the black spreads out from the island and thins into the cobalt space
    const space = $(".space", root);
    if (space) {
      if (s <= 0) space.style.visibility = "hidden";
      else {
        const far = Math.hypot(Math.max(G.cx, G.W - G.cx), G.H) + 40;
        space.style.visibility = "";
        // a soft-edged disc spreading from the island (mask, not a hard clip, so it reads as ink, not a portal)
        const r = lerp(140, far + 160, eOut2(s));
        space.style.maskImage = space.style.webkitMaskImage = s >= 1 ? "" : `radial-gradient(circle ${r.toFixed(1)}px at ${G.cx.toFixed(1)}px 0px, #000 ${(r - 150).toFixed(1)}px, transparent ${r.toFixed(1)}px)`;
        $(".ink", root).style.opacity = Math.pow(1 - clamp01(s / 0.85), 1.4).toFixed(3);
      }
    }
    // the wings unfold out of the phone's sides and come forward
    const flow = $(".flow", root), w = eOut2(clamp01((s - 0.22) / 0.78));
    if (flow) {
      flow.style.visibility = w <= 0 ? "hidden" : "";
      flow.style.transform = w >= 1 ? "" : `translate3d(0,0,${(-(1 - w) * 240).toFixed(1)}px) scale3d(${(0.5 + 0.5 * w).toFixed(3)},1,1)`;
      flow.style.setProperty("--in", w.toFixed(3));
    }
    const v = clamp01((s - 0.4) / 0.6);
    const rail = $(".rail", root), con = $(".console", root);
    if (rail) { rail.style.opacity = v.toFixed(3); rail.style.translate = v >= 1 ? "" : `${(16 * (1 - v)).toFixed(1)}px 0`; rail.style.visibility = v <= 0 ? "hidden" : ""; }
    if (con) { con.style.opacity = v.toFixed(3); con.style.translate = v >= 1 ? "" : `0 ${(12 * (1 - v)).toFixed(1)}px`; con.style.visibility = v <= 0 ? "hidden" : ""; }
    // the liquid body becomes the phone: the real 3D phone takes over, then its screen lights up
    const pp = $(".phonepos", root);
    if (pp) {
      pp.style.visibility = s < PHONE_AT ? "hidden" : "";
      const scr = $(".screen", root), u = clamp01((s - PHONE_AT) / (1 - PHONE_AT - 0.05));
      if (scr) scr.style.opacity = u >= 1 ? "" : u.toFixed(3);
      const rf = $(".reflect", root); if (rf) rf.style.opacity = (0.8 * u).toFixed(3);
    }
  }

  /* ---------- drum (Holo) ---------- */
  function paintFlow() {
    const flow = SK.host().querySelector(".c-mixc .flow"); if (!flow) return;
    const rows = layout().rows, els = flow.children;
    for (let i = 0; i < els.length; i++) {
      const el = els[i], v = rows[i].pos - M.y, a = Math.abs(v);
      if (a > FE + 40) { if (!el._off) { el._off = true; el.style.visibility = "hidden"; } continue; }
      if (el._off !== false) { el._off = false; el.style.visibility = ""; }
      let y = v, z = 0, rot = 0, o = 1;
      if (a > F) {
        const d = a - F, sg = Math.sign(v);
        y = sg * (F + d * 0.86); z = -d * 0.8; rot = -sg * Math.min(30, d * 0.2);
        const t = Math.min(1, (a - F) / (FE - F)); o = 1 - t * t * (3 - 2 * t);
      }
      el.style.transform = `translate3d(0,${y.toFixed(1)}px,${z.toFixed(1)}px) rotateX(${rot.toFixed(2)}deg)`;
      el.style.setProperty("--o", o.toFixed(3));
    }
    railSync();
  }
  function gate() {
    const flow = SK.host().querySelector(".c-mixc .flow"); if (!flow) return;
    const rows = layout().rows, act = document.activeElement;
    for (let i = 0; i < flow.children.length; i++) {
      const on = Math.abs(rows[i].pos - M.ty) < F + 30, el = flow.children[i];
      if (el._on === on) continue;
      el._on = on; el.classList.toggle("live", on);
      for (const b of el.querySelectorAll(".app")) if (b !== act) b.disabled = !on;
    }
  }
  function railSync() {
    const L = layout(), root = SK.host();
    let cur = null;
    if (M.jumpL) cur = M.jumpL;
    else if (M.y > 1) {
      const atEnd = M.y >= L.max - 1;
      for (let i = L.libTop + 1; i < L.rows.length; i++) {
        const r = L.rows[i], v = r.pos - M.y;
        if (atEnd) { if (v < F) cur = r.cells.reduce((l, c) => (c.chip ? c.chip : l), cur || r.L); }
        else if (v >= TOPV - (r.h + GAP) / 2) { cur = r.L; break; }
      }
    }
    if (cur !== M.railL) {
      M.railL = cur;
      $$(".c-mixc .rail [data-l]", root).forEach((b) => b.classList.toggle("on", b.dataset.l === cur));
    }
    const top = M.ty < L.libY - 40;
    if (top !== M.top) {
      M.top = top;
      const all = $(".c-mixc .rail .all", root);
      if (all) { all.innerHTML = top ? `All<b>${SK.APPS.length}</b>` : `Top`; all.setAttribute("aria-label", top ? `All ${SK.APPS.length} apps` : "Back to pinned apps"); }
    }
  }
  function scrollTo(y, instant) { M.ty = clampY(y); if (instant || reduce()) M.y = M.ty; gate(); kick(); }
  function reveal(i) {
    const r = layout().rows[i], v = r.pos - M.ty;
    if (v < TOPV) scrollTo(r.pos - TOPV); else if (v > BOTV) scrollTo(r.pos - BOTV);
  }
  function jump(L) {
    const i = layout().chipRow[L]; if (i == null) return;
    M.jumpL = L; scrollTo(layout().rows[i].pos - TOPV);
    const c = $(`.c-mixc .chip[data-l="${L}"]`, SK.host());
    if (c) { c.classList.remove("hit"); void c.offsetWidth; c.classList.add("hit"); }
  }

  /* ---------- one rAF loop: entrance timeline + tilt spring + drum scroll; runs only while something moves ---------- */
  function aim(e) {
    if (M.s < PHONE_AT) return;
    const t = M.tilt;
    if (e.target.closest(".face")) { t.tx = 0; t.ty = 0; }
    else {
      const dx = Math.max(-1, Math.min(1, (e.clientX - innerWidth / 2) / (innerWidth / 2)));
      const dy = Math.max(-1, Math.min(1, (e.clientY - innerHeight * 0.4) / (innerHeight / 2)));
      t.ty = dx * MAXT; t.tx = -dy * MAXT;
    }
    kick();
  }
  function kick() {
    if (reduce()) { const t = M.tilt; t.x = t.tx = 0; t.y = t.ty = 0; t.vx = t.vy = 0; M.y = M.ty; paint(); paintFlow(); return; }
    if (!M.raf) M.raf = requestAnimationFrame(step);
  }
  function timeline(now) {
    const A = M.anim; if (!A) return false;
    const t = now - A.t0;
    const d1 = T1 * (1 - A.a0), d2 = T2 * (1 - A.s0), at = A.a0 >= 1 ? 0 : Math.min(T2AT, d1);
    M.a = d1 > 0 ? A.a0 + (1 - A.a0) * eOut2(clamp01(t / d1)) : 1;
    M.s = d2 > 0 ? A.s0 + (1 - A.s0) * eOut2(clamp01((t - at) / d2)) : 1;
    if (!A.tilted && M.s >= PHONE_AT) { A.tilted = true; M.tilt.tx = REST.x; M.tilt.ty = REST.y; }
    if (M.s < PHONE_AT) Object.assign(M.tilt, { x: 0, y: 0, vx: 0, vy: 0, tx: 0, ty: 0 });
    const root = SK.host().querySelector(".c-mixc"); if (root) apply(root, M.a, M.s);
    if (M.a >= 1 && M.s >= 1) { M.anim = null; return false; }
    return true;
  }
  function step(now) {
    const animating = timeline(now);
    const t = M.tilt;
    t.vx = (t.vx + (t.tx - t.x) * 0.075) * 0.8;
    t.vy = (t.vy + (t.ty - t.y) * 0.075) * 0.8;
    t.x += t.vx; t.y += t.vy;
    const tiltDone = Math.abs(t.tx - t.x) < 0.01 && Math.abs(t.ty - t.y) < 0.01 && Math.abs(t.vx) < 0.01 && Math.abs(t.vy) < 0.01;
    if (tiltDone) { t.x = t.tx; t.y = t.ty; }
    const dy = M.ty - M.y, flowMoving = dy !== 0;
    if (flowMoving) M.y = Math.abs(dy) < 0.4 ? M.ty : M.y + dy * 0.2;
    paint();
    if (flowMoving) paintFlow();
    M.raf = !animating && tiltDone && M.y === M.ty ? 0 : requestAnimationFrame(step);
  }
  function paint() {
    const rig = SK.host().querySelector(".c-mixc .rig"); if (!rig) return;
    const t = M.tilt;
    rig.style.transform = `rotateX(${t.x.toFixed(3)}deg) rotateY(${t.y.toFixed(3)}deg)`;
    rig.style.setProperty("--gx", (t.y / MAXT).toFixed(3));
    rig.style.setProperty("--gy", (t.x / MAXT).toFixed(3));
  }

  /* ---------- the close: a frozen clone collapses back into the island (<= 200ms) ---------- */
  function killGhost() {
    const G = M.ghost; if (!G) return;
    cancelAnimationFrame(G.raf); G.el.remove(); M.ghost = null;
  }
  function closeGhost(sec, host) {
    killGhost();
    const el = document.createElement("div");
    el.setAttribute("aria-hidden", "true"); el.inert = true;
    el.style.cssText = "position:fixed;inset:0;z-index:20;pointer-events:none";
    el.appendChild(sec.cloneNode(true));
    document.body.appendChild(el);
    const root = el.firstChild;
    const G = M.ghost = { el, a0: M.a, s0: M.s, a: M.a, s: M.s, t0: performance.now(), raf: 0 };
    const d2 = C2 * G.s0, d1 = C1 * G.a0, at = Math.min(C1AT, d2);
    const tick = (now) => {
      const t = now - G.t0;
      G.s = d2 > 0 ? G.s0 * (1 - eOut2(clamp01(t / d2))) : 0;
      G.a = d1 > 0 ? G.a0 * (1 - eOut2(clamp01((t - at) / d1))) : 0;
      apply(root, G.a, G.s);
      if (G.a <= 0 && G.s <= 0) return killGhost();
      G.raf = requestAnimationFrame(tick);
    };
    apply(root, G.a, G.s);
    G.raf = requestAnimationFrame(tick);
    // the kit also calls teardown when switching concepts; then Start stays open and no collapse should show
    queueMicrotask(() => { if (host.classList.contains("open") && M.ghost === G) killGhost(); });
  }

  /* ---------- keys and wheel (Holo) ---------- */
  function arrow(e) {
    const b = document.activeElement, rowEl = b.closest(".row"), rows = layout().rows;
    const r = +rowEl.dataset.r, x = +b.dataset.x;
    const tilesOf = (i) => [...SK.host().querySelectorAll(`.c-mixc .row[data-r="${i}"] .app`)];
    let to = null;
    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      const d = e.key === "ArrowDown" ? 1 : -1;
      for (let i = r + d; i >= 0 && i < rows.length && !to; i += d) {
        const ts = tilesOf(i); if (!ts.length) continue;
        const same = ts.filter((t) => Math.sign(+t.dataset.x) === Math.sign(x));
        to = (same.length ? same : ts).reduce((m, t) => (Math.abs(+t.dataset.x - x) < Math.abs(+m.dataset.x - x) ? t : m));
      }
    } else {
      const d = e.key === "ArrowRight" ? 1 : -1;
      const side = tilesOf(r).filter((t) => Math.sign(+t.dataset.x) === Math.sign(x) && (+t.dataset.x - x) * d > 0);
      if (side.length) to = side.reduce((m, t) => (Math.abs(+t.dataset.x - x) < Math.abs(+m.dataset.x - x) ? t : m));
    }
    if (!to) return;
    e.preventDefault(); e.stopPropagation();
    M.jumpL = null;
    reveal(+to.closest(".row").dataset.r);
    to.disabled = false;
    to.focus({ preventScroll: true });
  }
  function onKey(e) {
    const root = SK.host();
    if (!SK.S.open || !root.querySelector(".c-mixc") || e.target.matches("input") || document.querySelector(".ctx") || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key.startsWith("Arrow") && document.activeElement?.matches(".c-mixc .flow .app")) return arrow(e);
    const page = 3 * (LIB.h + GAP);
    const k = { PageDown: M.ty + page, PageUp: M.ty - page, Home: 0, End: layout().max }[e.key];
    if (k == null) return;
    e.preventDefault(); M.jumpL = null; scrollTo(k);
    const a = document.activeElement;
    if (a?.matches(".c-mixc .flow .app") || !root.contains(a)) {
      const ts = $$(".c-mixc .row.live .app", root);
      const pick = ts.find((t) => layout().rows[+t.closest(".row").dataset.r].pos - M.ty >= TOPV - 60) || ts[0];
      pick?.focus({ preventScroll: true });
    }
  }
  function onWheel(e) {
    if (e.target.closest(".stack")) return;
    const k = e.deltaMode === 1 ? 40 : e.deltaMode === 2 ? innerHeight : 1;
    M.jumpL = null;
    scrollTo(M.ty + e.deltaY * k);
  }

  function syncTimes() {
    const root = SK.host(), c = SK.S.phone.call;
    const ck = $("[data-mx-clock]", root); if (ck) ck.textContent = hhmm();
    const pc = $(".c-mixc .isl [data-clock]", root); if (pc) pc.textContent = hhmm();
    const ct = $("[data-mx-calltime]", root); if (ct) ct.textContent = elapsed(c);
  }

  function after(host) {
    const sec = $(".c-mixc", host);
    const bar = document.querySelector(".topbar .island"); if (bar) bar.style.visibility = "hidden";
    if (reduce()) Object.assign(M.tilt, { x: 0, y: 0, tx: 0, ty: 0 });
    if (M.deep) { const m = M.deep; M.deep = null; if (m[1] === "at") { M.jumpL = m[2]; M.ty = M.y = clampY(layout().rows[layout().chipRow[m[2]]].pos - TOPV); } else M.ty = M.y = clampY(+m[2]); }
    M.railL = undefined; M.top = undefined;
    measure(sec);
    if (!M.live) {
      // a fresh open: pointer opens play the bloom (resuming a half-finished close if there is one); keyboard is instant
      M.live = true;
      const G = M.ghost, a0 = G ? G.a : 0, s0 = G ? G.s : 0;
      killGhost();
      if (host.classList.contains("anim") && !reduce()) {
        M.a = a0; M.s = s0;
        M.anim = { t0: performance.now(), a0, s0, tilted: s0 >= PHONE_AT };
        if (s0 < PHONE_AT) Object.assign(M.tilt, { x: 0, y: 0, vx: 0, vy: 0, tx: 0, ty: 0 });
      } else { M.a = M.s = 1; M.anim = null; }
    }
    apply(sec, M.a, M.s);
    paint(); paintFlow(); gate();
    if (M.anim) kick();
    if (!M.keyOn) { document.addEventListener("keydown", onKey, true); M.keyOn = true; }
    if (!M.tick) M.tick = setInterval(syncTimes, 1000);
    if (!M.onResize) { M.onResize = () => { const s2 = SK.host().querySelector(".c-mixc"); if (s2) { measure(s2); apply(s2, M.a, M.s); } }; addEventListener("resize", M.onResize); }
    sec.addEventListener("pointermove", aim, { passive: true });
    sec.addEventListener("pointerleave", () => { if (M.s < PHONE_AT) return; M.tilt.tx = REST.x; M.tilt.ty = REST.y; kick(); });
    sec.addEventListener("wheel", onWheel, { passive: true });
    sec.addEventListener("scroll", () => { sec.scrollTop = 0; sec.scrollLeft = 0; });
    sec.addEventListener("focusin", (e) => { const t = e.target.closest(".flow .app"); if (t) reveal(+t.closest(".row").dataset.r); });
    sec.addEventListener("click", (e) => {
      const b = e.target.closest("[data-act]");
      if (b) {
        const a = b.dataset.act;
        if (a === "mixc-tab") { M.tab = b.dataset.id; SK.render(); }
        else if (a === "mixc-all") { M.jumpL = null; scrollTo(M.top ? layout().libY : 0); }
        else if (a === "mixc-jump") jump(b.dataset.l);
        return;
      }
      if (!e.target.closest("button, input, form, .face, .chip, .hd, .console, .rail, .isl, .liq, .neck")) SK.closeStart();
    });
  }

  function teardown(host) {
    if (M.raf) cancelAnimationFrame(M.raf);
    M.raf = 0;
    if (M.keyOn) { document.removeEventListener("keydown", onKey, true); M.keyOn = false; }
    clearInterval(M.tick); M.tick = 0;
    if (M.onResize) { removeEventListener("resize", M.onResize); M.onResize = null; }
    const sec = host && host.querySelector(".c-mixc");
    // the ghost's pill sits exactly over the bar's island, so the island can come back right away
    const bar = document.querySelector(".topbar .island"); if (bar) bar.style.visibility = "";
    if (sec && M.geo && !reduce() && (M.a > 0 || M.s > 0)) closeGhost(sec, host);
    M.live = false; M.anim = null;
    M.y = M.ty = 0; M.jumpL = null;
    Object.assign(M.tilt, { x: REST.x, y: REST.y, tx: REST.x, ty: REST.y, vx: 0, vy: 0 });
  }

  window.CONCEPTS.mixc = { host: "full", render, after, teardown };
})();
