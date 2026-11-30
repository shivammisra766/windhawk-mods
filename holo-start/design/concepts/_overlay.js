/* Shared floating phone, in Island bloom's language. Works for every concept.
   - Drag a concept's phone out of Start: a near-black liquid neck stretches from where the phone was to the full-size
     phone under the pointer; past a threshold (or once it leaves Start) the neck snaps and the phone flies free.
     Dropping back on Start cancels: the neck pulls the phone home.
   - Drop it near the top bar's island (magnet zone) and it hangs from the top edge like Island bloom, its own island
     pill sitting exactly where the bar's pill was. Pull it down past a threshold to tear it free again; drag a
     floating phone by its grip into the zone to hang it back.
   Liquid is SVG path geometry (no blur filter); one rAF loop that only runs while something moves. */
(() => {
  const SRC = ".c-bloom .phone, .o-phone, .o-sat, .phonepos .face, .hz-mini, .hz-full, .cst-moon, .cst-phone";
  const KEY = "po.v2";
  const SIZES = [0.82, 1, 1.18];
  const SNAP = 200;     // gap between socket and phone at which a drag-out neck snaps
  const PULL = 130;     // pull-down distance at which a hung phone tears free
  const FIL = 24;       // fillet radius where the hung phone meets the top edge
  const SLOW = Math.max(1, +new URLSearchParams(location.search).get("poslow") || 1); // review only: slows the liquid down for frame captures
  const RM = matchMedia("(prefers-reduced-motion: reduce)");
  const K = () => window.SK;
  const O = Object.assign({ mode: "hub", x: -1, y: -1, land: false, top: true, size: 1, tab: "alerts", hung: false }, load(), { open: false, ripple: null });
  let el = null, goo = null, mag = null, timer = null;
  let D = null, raf = 0, ptr = { x: 0, y: 0 };

  function load() { try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch { return {}; } }
  function save() { try { const { mode, x, y, land, top, size, tab, hung } = O; localStorage.setItem(KEY, JSON.stringify({ mode, x, y, land, top, size, tab, hung })); } catch {} }
  const hhmm = () => new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  const elapsed = (c) => { if (!c.t0) return "0:00"; const s = Math.floor((Date.now() - c.t0) / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };
  const clamp01 = (v) => Math.min(1, Math.max(0, v));
  const lerp = (a, b, t) => a + (b - a) * t;
  const easeOut = (t) => 1 - Math.pow(1 - t, 3);
  const liquid = () => !RM.matches;

  /* ================= markup ================= */
  function screenSize() { const w = O.land ? 540 : 292, h = O.land ? 270 : 540; return [w * SIZES[O.size], h * SIZES[O.size]]; }

  function island() {
    const p = K().S.phone, c = p.call, E = K().esc, ic = K().ic;
    const rec = O.mode === "mirror" ? '<i class="po-rec" title="Screen is being mirrored"></i>' : "";
    if (c && c.state === "ringing") return `<div class="po-isl ring" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub">calling</span></div>`;
    if (c) return `<div class="po-isl live" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub" data-po-calltime>${elapsed(c)}</span>${rec}</div>`;
    return `<div class="po-isl">${p.dnd ? ic("moon") : ""}${p.ringing ? ic("ring") : ""}<span data-po-clock>${hhmm()}</span>${rec}</div>`;
  }

  function mirrorScreen() {
    const p = K().S.phone, t = hhmm();
    const apps = p.apps.map(([n, c]) => `<button data-po="tap" data-name="${n}"><i style="background:${c}">${n[0]}</i><span>${n}</span></button>`).join("");
    return `<div class="po-m ${O.land ? "land" : ""}" data-po="surface">
      <div class="po-m-status"><span>${t}</span><span>${p.battery}%</span></div>
      <div class="po-m-clock">${t}</div>
      <div class="po-m-grid">${apps}</div>
      ${O.ripple ? `<span class="po-ripple" style="left:${O.ripple[0]}px;top:${O.ripple[1]}px"></span>` : ""}
      <div class="po-m-live"><i></i>Mirroring, sample screen</div></div>`;
  }
  function hubScreen() {
    const S = K().S, p = S.phone, t = O.tab, n = p.notifs.length;
    const body = t === "alerts" ? K().phNotifs() : t === "apps" ? K().phApps() : K().phActs();
    return `<div class="po-hub ${p.link}">
      <div class="po-hub-hd"><b>${K().esc(p.name)}</b><span class="bat">${K().bat()}</span></div>
      <div class="po-link"><span class="ld"></span>${K().linkWord()}</div>
      ${K().phCall()}
      <div class="po-tabrow"><div class="po-tabs" role="tablist" aria-label="Phone">${[["alerts", "Alerts"], ["apps", "Apps"], ["controls", "Controls"]].map(([k, l]) =>
        `<button role="tab" data-po="tab" data-t="${k}" aria-selected="${t === k}">${l}${k === "alerts" && n ? ` <i>${n}</i>` : ""}</button>`).join("")}</div>
        ${t === "alerts" && n ? '<button class="po-clear" data-act="clear">Clear all</button>' : ""}</div>
      <div class="po-body${p.link === "offline" ? " dim" : ""}">${body}</div>
      <div class="po-foot"><span>Sample phone data</span><i aria-hidden="true"></i></div></div>`;
  }
  function html() {
    const p = K().S.phone, [w, h] = screenSize(), ic = K().ic, E = K().esc;
    const nav = O.mode === "mirror" ? `<div class="po-nav" role="toolbar" aria-label="Phone buttons">
        <button data-po="key" data-k="Back" title="Back" aria-label="Back">${ic("back")}</button>
        <button data-po="key" data-k="Home" title="Home" aria-label="Home"><svg class="i" viewBox="0 0 24 24"><circle cx="12" cy="12" r="5"/></svg></button>
        <button data-po="key" data-k="Recent apps" title="Recent apps" aria-label="Recent apps"><svg class="i" viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2"/></svg></button>
        <span class="po-sep"></span>
        <button data-po="key" data-k="Volume down" title="Volume down" aria-label="Volume down"><svg class="i" viewBox="0 0 24 24"><path d="M4 10h3l4-4v12l-4-4H4z"/><path d="M15 12h5"/></svg></button>
        <button data-po="key" data-k="Volume up" title="Volume up" aria-label="Volume up"><svg class="i" viewBox="0 0 24 24"><path d="M4 10h3l4-4v12l-4-4H4z"/><path d="M15 12h5M17.5 9.5v5"/></svg></button>
        <button data-po="rotate" title="Rotate" aria-label="Rotate">${ic("restart")}</button>
        <button data-po="shot" title="Screenshot to clipboard" aria-label="Screenshot to clipboard"><svg class="i" viewBox="0 0 24 24"><rect x="4" y="6" width="16" height="12" rx="2"/><circle cx="12" cy="12" r="3"/></svg></button>
      </div>` : "";
    return `<div class="po-top ${p.link}" data-po="grip" title="${O.hung ? "Pull down to float the phone" : "Drag to move. Drop at the top centre to hang it from the island"}">
        <span class="po-side l"><span class="po-ld"></span><span class="nm">${E(p.name)}</span></span>${island()}<span class="po-side r">${K().bat()}</span></div>
      <div class="po-bar" data-po="grip">
        <div class="po-seg" role="radiogroup" aria-label="Phone view">
          <button role="radio" aria-checked="${O.mode === "hub"}" data-po="mode" data-m="hub">Hub</button>
          <button role="radio" aria-checked="${O.mode === "mirror"}" data-po="mode" data-m="mirror">Mirror</button></div>
        <span class="po-grow"></span>
        <button class="po-ic" data-po="top" aria-pressed="${O.top}" title="${O.top ? "Always on top: on" : "Always on top: off"}" aria-label="Always on top">${ic("pin")}</button>
        <button class="po-ic" data-po="size" title="Size" aria-label="Size ${["small", "medium", "large"][O.size]}">${["S", "M", "L"][O.size]}</button>
        <button class="po-ic" data-po="back" title="Put back into Start" aria-label="Put back into Start">${ic("x")}</button></div>
      <div class="po-screen${O.land ? " land" : ""}" style="width:${w}px;height:${h}px">${O.mode === "mirror" ? mirrorScreen() : hubScreen()}</div>
      ${nav}`;
  }

  /* ================= placement ================= */
  // the element sits at 0,0 and is placed only with a transform; V is what is on screen right now
  const V = { px: 0, py: 0, s: 1, ox: 0, oy: 0, op: 1, wob: 0 };
  function wobble(dt) { dt /= SLOW; if (dt > 700) { V.wob = 0; return 1; } return 1 + 0.035 * Math.exp(-dt / 110) * Math.cos(dt / 26); }
  function apply() {
    const w = V.wob ? wobble(performance.now() - V.wob) : 1;
    el.style.transformOrigin = `${V.ox.toFixed(1)}px ${V.oy.toFixed(1)}px`;
    el.style.transform = `translate3d(${V.px.toFixed(1)}px, ${V.py.toFixed(1)}px, 0) scale(${(V.s * w).toFixed(4)})`;
    el.style.opacity = V.op >= 1 ? "" : V.op.toFixed(3);
  }
  function islRect() {
    const i = document.querySelector(".topbar .island");
    const r = i ? i.getBoundingClientRect() : null;
    return r && r.width ? r : { left: innerWidth / 2 - 75, right: innerWidth / 2 + 75, top: 8, bottom: 42, width: 150, height: 34 };
  }
  function dockPos() { const r = islRect(); return [Math.round(r.left + r.width / 2 - el.offsetWidth / 2), 0]; }
  function clampXY(x, y) { return [Math.min(Math.max(8, x), innerWidth - el.offsetWidth - 8), Math.min(Math.max(48, y), innerHeight - el.offsetHeight - 8)]; }
  function rest() {
    V.s = 1; V.op = 1; V.ox = el.offsetWidth / 2; V.oy = 0;
    if (O.hung) [V.px, V.py] = dockPos();
    else { [O.x, O.y] = clampXY(O.x, O.y); V.px = O.x; V.py = O.y; }
    apply();
  }
  const vrect = () => { const w = el.offsetWidth, h = el.offsetHeight, s = V.s; const l = V.px + V.ox * (1 - s), t = V.py + V.oy * (1 - s); return { left: l, top: t, width: w * s, height: h * s, right: l + w * s, bottom: t + h * s }; };
  function inZone(x, y) { const r = islRect(), cx = r.left + r.width / 2; return Math.abs(x - cx) < 170 && y < r.bottom + 70; }
  function setHungClass(on) { el?.classList.toggle("hung", on); document.body.classList.toggle("po-hung", on); }

  /* ================= render ================= */
  function draw() {
    if (!O.open || !el) return;
    const keep = el.querySelector(".po-body")?.scrollTop;
    el.className = "po" + (O.top ? " ontop" : "") + (O.hung && (!D || D.kind !== "pull") ? " hung" : "") + (D && D.kind !== "press" ? " dragging" : "");
    el.setAttribute("aria-label", O.hung ? "Phone, hanging from the island" : "Phone, floating");
    el.innerHTML = html();
    if (keep) el.querySelector(".po-body").scrollTop = keep;
    if (!D || D.kind === "press") rest();
    el.querySelector(".replybox input")?.focus();
  }
  function tickClock() {
    if (!el) return;
    const c = K().S.phone.call;
    el.querySelectorAll("[data-po-clock]").forEach((e) => (e.textContent = hhmm()));
    if (c && c.state === "active") el.querySelectorAll("[data-calltime], [data-po-calltime]").forEach((e) => (e.textContent = elapsed(c)));
  }
  function ensureEl() {
    if (el) return;
    el = document.createElement("section"); el.className = "po"; document.body.append(el); bind();
    clearInterval(timer); timer = setInterval(tickClock, 1000);
  }
  function open(mode, cx, cy) {
    if (mode) O.mode = mode;
    if (O.open && el) { if (mode === "hub") O.land = false; draw(); save(); return; }
    ensureEl(); O.open = true;
    draw();
    if (cx != null) { O.hung = false; O.x = cx - el.offsetWidth / 2; O.y = cy - 24; }
    else if (O.x < 0) { O.x = innerWidth - el.offsetWidth - 28; O.y = 96; }
    setHungClass(O.hung); rest(); save();
    if (liquid()) el.animate([{ opacity: 0, transform: el.style.transform + " scale(0.96)" }, { opacity: 1, transform: el.style.transform }], { duration: 200, easing: "cubic-bezier(0.23,1,0.32,1)" });
  }
  function close() {
    O.open = false; clearInterval(timer); stopLoop(); D = null;
    document.body.classList.remove("po-hung", "po-magnet");
    el?.remove(); el = null; goo?.remove(); goo = null; mag?.remove(); mag = null;
  }
  function dock() { if (!O.open) open(); O.hung = true; setHungClass(true); draw(); save(); }
  window.PhoneOverlay = { open, close, dock, get isOpen() { return O.open; }, get isHung() { return O.open && O.hung; } };
  window.SK_afterRender = () => { if (O.open) draw(); };
  addEventListener("resize", () => { if (O.open && !D) rest(); });

  /* ================= liquid geometry (SVG paths) ================= */
  function ensureGoo() {
    if (goo) return;
    goo = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    goo.setAttribute("class", "po-goo"); goo.setAttribute("aria-hidden", "true");
    goo.innerHTML = '<path class="n0"/><path class="n1"/><path class="n2"/><rect class="pud" width="0" height="0"/>';
    document.body.append(goo);
    // the magnet preview outline is drawn above the phone so it reads even while the phone covers the spot
    mag = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    mag.setAttribute("class", "po-mag"); mag.setAttribute("aria-hidden", "true"); mag.innerHTML = '<path class="mag"/>';
    document.body.append(mag);
  }
  const f = (x, y) => `${x.toFixed(1)} ${y.toFixed(1)}`;
  // A tapered neck from A to B: ends of half-width ha / hb meet their bodies with concave (quarter-circle) fillets,
  // the waist hm thins toward the middle. Built in the A->B frame (u along, n across), right side out, left side back.
  // tA / tB: the body surface direction at each end (defaults to square-on), so the fillets land flush on it
  function neck(A, B, ha, hm, hb, tA, tB) {
    const dx = B.x - A.x, dy = B.y - A.y, d = Math.hypot(dx, dy);
    if (d < 4) return "";
    const ux = dx / d, uy = dy / d, nx = -uy, ny = ux, h2 = d / 2, hw = hm * 0.85;
    const fa = Math.min(d * 0.3, Math.max(8, ha - hm)), fb = Math.min(d * 0.3, Math.max(8, Math.abs(hb - hm)));
    const surf = (t) => { if (!t) return { x: nx, y: ny }; const k = t.x * nx + t.y * ny; return Math.abs(k) < 0.45 ? { x: nx, y: ny } : { x: t.x * Math.sign(k), y: t.y * Math.sign(k) }; };
    const SA = surf(tA), SB = surf(tB);
    const on = (O, S, w, sg) => f(O.x + S.x * w * sg, O.y + S.y * w * sg);
    const P = (u, n, sg) => f(A.x + ux * u + nx * n * sg, A.y + uy * u + ny * n * sg);
    const side = (sg) => [on(A, SA, ha, sg), on(A, SA, lerp(ha, hm, 0.55), sg), P(fa * 0.45, hm, sg), P(fa, hm, sg),
      P(fa + (h2 - fa) * 0.5, hm, sg), P(h2 - (h2 - fa) * 0.3, hw, sg), P(h2, hw, sg),
      P(h2 + (h2 - fb) * 0.3, hw, sg), P(d - fb - (h2 - fb) * 0.5, hm, sg), P(d - fb, hm, sg),
      P(d - fb * 0.45, hm, sg), on(B, SB, lerp(hb, hm, 0.55), sg), on(B, SB, hb, sg)];
    const R = side(1), L = side(-1).reverse();
    let p = "M" + R[0];
    for (let i = 1; i < R.length; i += 3) p += " C" + R[i] + " " + R[i + 1] + " " + R[i + 2];
    p += " L" + L[0];
    for (let i = 1; i < L.length; i += 3) p += " C" + L[i] + " " + L[i + 1] + " " + L[i + 2];
    return p + " Z";
  }
  // a retracting drop: base half-width hb at P, pointing along (ux,uy) for len px, rounded tip
  function tongue(P, ux, uy, len, hb) {
    if (len < 3) return "";
    return neck(P, { x: P.x + ux * len, y: P.y + uy * len }, hb, Math.max(2, hb * 0.34), 2.5);
  }
  function silhouette(x, w, h) { // the hung outline: fused to the top edge with concave fillets
    const r = 40;
    return `M${f(x - FIL, 0)} Q${f(x, 0)} ${f(x, FIL)} L${f(x, h - r)} Q${f(x, h)} ${f(x + r, h)} L${f(x + w - r, h)} Q${f(x + w, h)} ${f(x + w, h - r)} L${f(x + w, FIL)} Q${f(x + w, 0)} ${f(x + w + FIL, 0)} Z`;
  }
  function setGoo(k, d) { const p = (k === "mag" ? mag : goo)?.querySelector("." + k); if (p) p.setAttribute("d", d || ""); }
  function setPud(b, q) { // the socket blob, scaled by q around its centre
    const c = goo?.querySelector(".pud"); if (!c) return;
    if (!b || q <= 0.01) { c.setAttribute("width", 0); c.setAttribute("height", 0); return; }
    const w = b.w * q, h = b.h * q, x = b.x + (b.w - w) / 2, y = b.y + (b.h - h) / 2;
    c.setAttribute("x", x.toFixed(1)); c.setAttribute("y", y.toFixed(1)); c.setAttribute("width", w.toFixed(1)); c.setAttribute("height", h.toFixed(1)); c.setAttribute("rx", Math.min(b.r * q, w / 2, h / 2).toFixed(1));
  }
  function clearGoo() { ["mag", "n0", "n1", "n2"].forEach((k) => setGoo(k, "")); setPud(null); goo && (goo.style.opacity = ""); }
  // where the ray from the rect's centre toward (tx,ty) leaves the rect, inset by `ins`
  function edge(r, tx, ty, ins) {
    const cx = r.left + r.width / 2, cy = r.top + r.height / 2, dx = tx - cx, dy = ty - cy;
    const hw = Math.max(1, r.width / 2 - ins), hh = Math.max(1, r.height / 2 - ins);
    const k = Math.min(hw / Math.max(Math.abs(dx), 1e-6), hh / Math.max(Math.abs(dy), 1e-6), 1);
    return { x: cx + dx * k, y: cy + dy * k };
  }
  function edgeR(r, tx, ty, ins, rad) { // edge(), kept off the rounded corners
    const p = edge(r, tx, ty, ins);
    if (Math.abs(p.x - r.left) <= ins + 0.5 || Math.abs(p.x - r.left - r.width) <= ins + 0.5) { p.y = Math.min(Math.max(p.y, r.top + rad), r.top + r.height - rad); p.t = { x: 0, y: 1 }; }
    else { p.x = Math.min(Math.max(p.x, r.left + rad), r.left + r.width - rad); p.t = { x: 1, y: 0 }; }
    return p;
  }
  function magnetPreview(on) {
    document.body.classList.toggle("po-magnet", on);
    if (!goo) return;
    if (!on) { setGoo("mag", ""); return; }
    const [x] = dockPos(); setGoo("mag", silhouette(x, el.offsetWidth, el.offsetHeight));
  }
  // the island reaching down: a neck from the top edge (under the island) to the phone's top
  function topNeck(k, t) {
    const r = islRect(), v = vrect(), w = v.width / 2;
    const A = { x: r.left + r.width / 2, y: -6 }, B = { x: v.left + w, y: v.top + 26 * V.s }, H = { x: 1, y: 0 };
    setGoo(k, neck(A, B, lerp(w + FIL, 34, t), lerp(w * 0.98, 7, Math.pow(t, 0.7)), lerp(w, 38, t), H, H));
  }

  /* ================= the drag engine (one rAF loop, only while something moves) ================= */
  function startLoop() { if (!raf) raf = requestAnimationFrame(frame); }
  function stopLoop() { cancelAnimationFrame(raf); raf = 0; }
  function frame(now) {
    raf = 0;
    if (!D || !el || D.kind === "press") return;
    const dt = Math.min(48, D.last ? now - D.last : 16); D.last = now;
    const k = 1 - Math.exp(-dt / 45); // pointer-follow smoothing
    if (D.kind === "out") frameOut(now, k);
    else if (D.kind === "pull") framePull(now);
    else if (D.kind === "move") frameMove(now, k);
    else if (D.kind === "settle") frameSettle(now);
    if (D && el) { apply(); startLoop(); }
  }

  /* ---- 1. drag a concept's phone out of Start ---- */
  document.addEventListener("pointerdown", (e) => {
    const host = document.getElementById("start");
    if (D || !host || !host.classList.contains("open") || e.button !== 0) return;
    const src = e.target.closest(SRC);
    if (!src || !host.contains(src)) return;
    const ctl = e.target.closest("button, input, form, .app, [data-act], .scroll, [class*='body'], [class*='list']");
    if (ctl && ctl !== src && src.contains(ctl) && !ctl.matches(SRC)) return; // controls inside the phone keep working
    const panel = host.firstElementChild;
    D = { kind: "press", sx: e.clientX, sy: e.clientY, src, host, panel, full: host.classList.contains("full") || panel.offsetWidth > innerWidth - 40 };
    ptr = { x: e.clientX, y: e.clientY };
  }, true);

  function beginOut() {
    const R = D.src.getBoundingClientRect();
    const prev = O.open ? { hung: O.hung, x: O.x, y: O.y } : null;
    if (prev) { el.remove(); el = null; goo?.remove(); goo = null; mag?.remove(); mag = null; O.open = false; }
    O.hung = false; document.body.classList.remove("po-hung");
    Object.assign(D, { kind: "out", R, prev, attached: true, ever: false, snap: null, magnet: false, last: 0 });
    ensureEl(); O.open = true; draw();
    const w = el.offsetWidth, h = el.offsetHeight;
    // hold the phone at the same relative spot it was grabbed on the source
    const rx = clamp01((D.sx - R.left) / R.width), ry = clamp01((D.sy - R.top) / R.height);
    V.ox = w * lerp(0.2, 0.8, rx); V.oy = Math.min(h * lerp(0.05, 0.5, ry), 140);
    V.op = 1; V.wob = 0;
    if (liquid()) { V.s = Math.min(1, Math.max(0.3, Math.max(R.width / w, R.height / h))); V.px = D.sx - V.ox; V.py = D.sy - V.oy; }
    else { V.s = 1; V.px = ptr.x - V.ox; V.py = ptr.y - V.oy; }
    apply();
    if (!liquid()) el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 140 });
    D.src.classList.add("po-vacated"); D.host.classList.add("po-dragging");
    ensureGoo(); goo.classList.add("on");
  }
  function unvacate() { D?.src?.classList.remove("po-vacated"); D?.host?.classList.remove("po-dragging"); }
  function nearSource(x, y) { const R = D.R; return x > R.left - 40 && x < R.right + 40 && y > R.top - 40 && y < R.bottom + 40; }
  function insideStart(x, y) { // where dropping cancels
    if (nearSource(x, y)) return true;
    if (D.full) return false;
    const P = D.panel.getBoundingClientRect();
    return x >= P.left && x <= P.right && y >= P.top && y <= P.bottom;
  }
  // The vacated socket is a near-black blob in the source's place; as you pull, it drains toward the side facing the
  // phone and stretches into a neck that thins with distance.
  function outNeck(back = 0) {
    const R = D.R, v = vrect(), pc = { x: v.left + v.width / 2, y: v.top + v.height / 2 };
    // the gap between socket and phone drives everything: while the phone still overlaps its socket the socket stays
    // whole (the phone peels off it); once clear, the socket drains toward the phone into a neck that thins
    const gx = Math.max(R.left - v.right, v.left - R.right, 0), gy = Math.max(R.top - v.bottom, v.top - R.bottom, 0);
    const pull = clamp01(Math.hypot(gx, gy) / SNAP) * (1 - back);
    const e = easeOut(clamp01(0.65 * pull + 0.35 * Math.hypot(ptr.x - D.sx, ptr.y - D.sy) / 420) * (1 - back)); // the socket starts draining at once
    const A0 = edge(R, pc.x, pc.y, 18), ha = Math.min(lerp(44, 20, pull), R.width / 2, R.height / 2);
    const blob = { x: lerp(R.left, A0.x - ha, e), y: lerp(R.top, A0.y - ha, e), w: lerp(R.width, 2 * ha, e), h: lerp(R.height, 2 * ha, e), r: Math.min(R.width, R.height) / 2 * lerp(0.2, 1, e) };
    const br = { left: blob.x, top: blob.y, width: blob.w, height: blob.h };
    // both ends sit on the bodies' straight edges so the concave fillets show outside them
    const A = edgeR(br, pc.x, pc.y, 2, Math.min(blob.r, blob.w / 2 - 1, blob.h / 2 - 1)), B = edgeR(v, A.x, A.y, 4, 46 * V.s);
    const d = Math.hypot(B.x - A.x, B.y - A.y), t = pull;
    return { A, B, tA: A.t, tB: B.t, d, t, pull, blob, ha, hm: lerp(26, 4.5, Math.pow(t, 0.8)), hb: lerp(54, 30, t) };
  }
  function frameOut(now, k) {
    let gx = ptr.x - V.ox, gy = ptr.y - V.oy;
    if (D.magnet) { const [dx, dy] = dockPos(); gx = lerp(gx, dx, 0.6); gy = lerp(gy, dy, 0.6); }
    if (liquid()) { V.px += (gx - V.px) * k; V.py += (gy - V.py) * k; V.s += (1 - V.s) * Math.min(1, k * 1.4); }
    else { V.px = gx; V.py = gy; }
    const N = outNeck();
    const zone = inZone(ptr.x, ptr.y);
    // the neck snaps and the phone flies free: far enough from its socket, out of Start, or reaching the island
    if (D.attached && (N.pull >= 1 || (!D.full && !insideStart(ptr.x, ptr.y)) || (zone && !nearSource(ptr.x, ptr.y)))) snapNow(now, N);
    else if (!D.attached && !zone && nearSource(ptr.x, ptr.y) && N.pull < 0.5) { D.attached = true; D.snap = null; } // brought home: it re-attaches
    D.magnet = D.ever && !D.attached && zone;
    magnetPreview(D.magnet);
    if (!liquid()) return;
    if (D.attached) { setGoo("n0", neck(N.A, N.B, N.ha, N.hm, N.hb, N.tA, N.tB)); setPud(N.blob, 1); }
    else if (D.magnet) topNeck("n0", 0.4);
    else setGoo("n0", "");
    drawSnap(now);
  }
  function snapNow(now, N) {
    D.attached = false; D.ever = true;
    if (liquid()) { const v = vrect(); D.snap = { t0: now, N, bo: { x: N.B.x - v.left, y: N.B.y - v.top } }; V.wob = now; }
    setGoo("n0", "");
  }
  function drawSnap(now) { // both halves of a snapped neck recoil into their bodies with a small spring
    const s = D.snap;
    if (!s) { setGoo("n1", ""); setGoo("n2", ""); if (!D.attached) setPud(null); return; }
    const e = clamp01((now - s.t0) / (300 * SLOW)), q = 1 - easeOut(e), N = s.N;
    const ux = (N.B.x - N.A.x) / (N.d || 1), uy = (N.B.y - N.A.y) / (N.d || 1);
    const v = vrect(), B = { x: v.left + s.bo.x, y: v.top + s.bo.y };
    const spring = 1 + 0.18 * Math.sin(e * Math.PI) * (1 - e); // a short overshoot as each half recoils
    setGoo("n1", tongue(N.A, ux, uy, N.d * 0.45 * q * spring, N.ha * (0.5 + 0.5 * q)));
    setGoo("n2", tongue(B, -ux, -uy, N.d * 0.32 * q * spring, N.hb * (0.55 + 0.45 * q)));
    if (N.blob) setPud(N.blob, q); else setPud(null);
    if (e >= 1) { D.snap = null; setGoo("n1", ""); setGoo("n2", ""); setPud(null); }
  }
  function endOut() {
    magnetPreview(false);
    const now = performance.now();
    if (D.magnet) { unvacate(); K().closeStart(); settleTo("dock"); return; }
    if (!D.attached || !insideStart(ptr.x, ptr.y)) { // free: it stays where it was dropped (a still-attached neck snaps now)
      if (D.attached) snapNow(now, outNeck());
      unvacate(); K().closeStart();
      const v = vrect(); O.hung = false;
      [O.x, O.y] = clampXY(v.left + (v.width - el.offsetWidth) / 2, v.top);
      settleTo("float"); return;
    }
    // dropped back on Start: the neck pulls the phone home and the socket fills again
    if (!liquid()) return finishCancel();
    const R = D.R, w = el.offsetWidth, h = el.offsetHeight, s1 = Math.max(0.2, Math.min(R.width / w, R.height / h));
    tween({ px: R.left + R.width / 2 - V.ox, py: R.top + R.height * 0.4 - V.oy, s: s1 }, 280, (e) => {
      const N = outNeck(e);
      setGoo("n0", neck(N.A, N.B, N.ha, N.hm, N.hb, N.tA, N.tB)); setPud(N.blob, 1);
      V.op = e < 0.55 ? 1 : Math.max(0, 1 - (e - 0.55) / 0.45);
      goo.style.opacity = e < 0.7 ? "" : Math.max(0, 1 - (e - 0.7) / 0.3);
    }, finishCancel);
  }
  function finishCancel() {
    const prev = D?.prev; unvacate(); D = null; stopLoop(); close();
    if (prev) { O.hung = prev.hung; O.x = prev.x; O.y = prev.y; open(); }
  }

  /* ---- settle: tween V to a target, with optional per-frame liquid ---- */
  function tween(to, dur, each, done) {
    Object.assign(D, { kind: "settle", tw: { from: { px: V.px, py: V.py, s: V.s, op: V.op }, to, t0: performance.now(), dur: dur * SLOW, each, done } });
    startLoop();
  }
  function frameSettle(now) {
    const T = D.tw, e = clamp01((now - T.t0) / T.dur), q = easeOut(e);
    for (const k in T.to) V[k] = lerp(T.from[k], T.to[k], q);
    T.each?.(e);
    if (D.snap) drawSnap(now);
    if (e >= 1) T.done();
  }
  function reorigin() { const v = vrect(); V.ox = el.offsetWidth / 2; V.oy = 0; V.px = v.left + v.width / 2 - V.ox; V.py = v.top; }
  function settleTo(kind) {
    reorigin();
    if (kind === "dock") {
      O.hung = true; const [dx, dy] = dockPos();
      if (!liquid()) return finishSettle();
      tween({ px: dx, py: dy, s: 1, op: 1 }, 300, (e) => { topNeck("n0", clamp01(0.8 - e)); if (e > 0.85) setHungClass(true); }, finishSettle);
    } else {
      if (!liquid()) return finishSettle();
      tween({ px: O.x, py: O.y, s: 1, op: 1 }, 300, null, finishSettle);
    }
  }
  function finishSettle() {
    D = null; stopLoop(); clearGoo(); goo?.classList.remove("on");
    V.wob = 0; setHungClass(O.hung); save(); draw();
  }

  /* ---- 2. the floating or hung phone, by its grip ---- */
  function bind() {
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-po]");
      if (b) {
        const k = b.dataset.po;
        if (k === "mode") { O.mode = b.dataset.m; if (O.mode === "hub") O.land = false; draw(); save(); }
        else if (k === "tab") { O.tab = b.dataset.t; draw(); save(); }
        else if (k === "top") { O.top = !O.top; draw(); save(); K().toast(O.top ? "Phone stays above other windows" : "Phone behaves like a normal window"); }
        else if (k === "size") { O.size = (O.size + 1) % 3; draw(); save(); }
        else if (k === "back") { close(); K().toast("Phone put back into Start"); }
        else if (k === "rotate") { O.land = !O.land; draw(); save(); }
        else if (k === "shot") K().toast("Phone screenshot copied");
        else if (k === "key") K().toast(`${b.dataset.k} sent to the phone`);
        else if (k === "tap" || k === "surface") {
          const m = el.querySelector(".po-m"), r = m.getBoundingClientRect(), s = r.width / m.offsetWidth || 1;
          O.ripple = [(e.clientX - r.left) / s, (e.clientY - r.top) / s]; draw(); setTimeout(() => { O.ripple = null; }, 400);
          if (k === "tap") K().toast(`Tap sent: ${b.dataset.name}`);
        }
        return;
      }
      const a = e.target.closest("[data-act]");
      if (a) { e.stopPropagation(); K().act(a.dataset.act, a); draw(); }
    });
    el.addEventListener("submit", (e) => {
      e.preventDefault(); const fm = e.target, v = fm.querySelector("input").value.trim(); if (!v) return;
      const p = K().S.phone; p.sent[+fm.dataset.id] = v; p.replying = null; draw(); K().toast("Reply sent from your phone");
    });
    el.addEventListener("pointerdown", (e) => {
      if (D || e.button !== 0 || !e.target.closest('[data-po="grip"]') || e.target.closest("button")) return;
      e.preventDefault(); e.stopPropagation();
      ptr = { x: e.clientX, y: e.clientY };
      D = { kind: O.hung ? "pull" : "move", sx: e.clientX, sy: e.clientY, last: 0, ox: e.clientX - V.px, oy: e.clientY - V.py, magnet: false };
      el.classList.add("dragging", "moving"); ensureGoo(); goo.classList.add("on");
      startLoop();
    });
  }
  function framePull(now) {
    const [dx0, dy0] = dockPos(), dy = Math.max(0, ptr.y - D.sy), dx = ptr.x - D.sx, t = clamp01(dy / PULL);
    if (dy > 3) el.classList.remove("hung"); // the liquid neck takes over from the fillets
    V.px = dx0 + dx * (liquid() ? 0.2 + 0.6 * t : 1); V.py = dy0 + dy * (liquid() ? 0.92 : 1);
    if (liquid() && dy > 3) topNeck("n0", t); else setGoo("n0", "");
    if (dy >= PULL) { // tears free: the bar's island comes back and the phone floats under the pointer
      O.hung = false; document.body.classList.remove("po-hung");
      if (liquid()) {
        const r = islRect(), v = vrect(), A = { x: r.left + r.width / 2, y: -6 }, B = { x: v.left + v.width / 2, y: v.top + 26 };
        D.snap = { t0: now, N: { A, B, d: Math.hypot(B.x - A.x, B.y - A.y), ha: 34, hb: 38 }, bo: { x: v.width / 2, y: 26 }, };
        V.wob = now;
      }
      setGoo("n0", "");
      Object.assign(D, { kind: "move", ox: ptr.x - V.px, oy: ptr.y - V.py });
    }
  }
  function frameMove(now, k) {
    let tx = ptr.x - D.ox, ty = ptr.y - D.oy;
    D.magnet = inZone(ptr.x, ptr.y) && Math.hypot(ptr.x - D.sx, ptr.y - D.sy) > 6;
    if (D.magnet) { const [dx, dy] = dockPos(); tx = lerp(tx, dx, 0.6); ty = lerp(ty, dy, 0.6); }
    if (liquid() && D.magnet) { V.px += (tx - V.px) * k; V.py += (ty - V.py) * k; } else { V.px = tx; V.py = ty; }
    magnetPreview(D.magnet);
    if (liquid()) { if (D.magnet) topNeck("n0", 0.4); else setGoo("n0", ""); drawSnap(now); }
  }
  function endGrip() {
    magnetPreview(false); el.classList.remove("moving");
    if (D.kind === "pull") { // released before tearing free: springs back into the island
      if (!liquid()) return finishSettle();
      const [dx, dy] = dockPos();
      tween({ px: dx, py: dy, s: 1, op: 1 }, 240, (e) => { topNeck("n0", clamp01((V.py - dy) / PULL)); if (e > 0.9) el.classList.add("hung"); }, finishSettle);
      return;
    }
    if (D.magnet) return settleTo("dock");
    O.hung = false; [O.x, O.y] = clampXY(V.px, V.py);
    if (!liquid() || (Math.abs(O.x - V.px) < 1 && Math.abs(O.y - V.py) < 1 && !D.snap)) return finishSettle();
    tween({ px: O.x, py: O.y, s: 1, op: 1 }, 200, null, finishSettle);
  }

  document.addEventListener("pointermove", (e) => {
    if (!D) return;
    ptr = { x: e.clientX, y: e.clientY };
    if (D.kind === "press") { if (Math.hypot(e.clientX - D.sx, e.clientY - D.sy) < 10) return; beginOut(); }
    if (D.kind !== "settle") startLoop();
  }, true);
  function release(e) {
    if (!D) return;
    if (D.kind === "press") { D = null; return; }
    if (D.kind === "settle") return;
    if (e) {
      ptr = { x: e.clientX, y: e.clientY };
      const swallow = (ev) => { ev.stopPropagation(); ev.preventDefault(); };
      document.addEventListener("click", swallow, { capture: true, once: true });
      setTimeout(() => document.removeEventListener("click", swallow, true), 0);
    }
    stopLoop(); frame(performance.now()); // take the last pointer position
    if (!D || D.kind === "settle") return;
    if (D.kind === "out") endOut(); else endGrip();
  }
  document.addEventListener("pointerup", release, true);
  document.addEventListener("pointercancel", () => release(null), true);

  // keyboard: Ctrl+Shift+P pops the phone out of an open Start (back where it last was); again puts it back
  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey && e.shiftKey && (e.key === "P" || e.key === "p")) {
      const host = document.getElementById("start");
      if (host?.classList.contains("open")) { e.preventDefault(); e.stopPropagation(); K().closeStart(); open(); }
      else if (O.open) { e.preventDefault(); close(); }
    }
  }, true);

  // review hook: ?c=<id>&po=hub|mirror|land|hung opens the phone on load
  const q = new URLSearchParams(location.search).get("po");
  if (q) addEventListener("load", () => setTimeout(() => {
    K().closeStart(); O.land = q === "land"; O.hung = q === "hung";
    open(q === "mirror" || q === "land" ? "mirror" : "hub");
  }, 50));
})();
