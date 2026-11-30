/* Concept "Horizon": the whole library on one curved band (a cylinder seen from inside) above the dock,
   the phone standing over it like a sun on the horizon. Host "full". */
(() => {
  const K = () => window.SK;
  const SP = 54;          // slot width at the centre of the band, px
  const ICON = 44;        // icon size, px
  const MAG = 0.85;       // extra scale at the magnification peak
  const SIG = 1.45;       // magnification spread, in slots
  const HOME = 11.5;       // band offset that shows places + all pinned apps

  /* module state survives re-renders; reset on teardown */
  const ST = { offset: null, vel: 0, target: null, G: 0, c: 0, px: null, py: null, kbd: false, kc: 0,
    expanded: false, raf: 0, drag: null, suppress: false, enterT: 0, leaveT: 0, wheelT: 0, entered: false, letter: "", onResize: null };
  const GEO = {};
  let root = null, band = null, els = [], kinds = [], shown = [], label = null, bigL = null, bigSub = null, scrub = null, scrubBtns = [];
  let firstIdx = {}, N = 0;

  const erf = (x) => { const t = 1 / (1 + 0.3275911 * Math.abs(x)); const y = 1 - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * Math.exp(-x * x); return x >= 0 ? y : -y; };
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const lo = () => HOME, hi = () => Math.max(HOME, N - 1 - HOME);

  /* ---------- projection: items sit on a cylinder of radius A whose axis is in front of the screen ---------- */
  const kOf = (t) => GEO.P / (GEO.P - GEO.A * (1 - Math.cos(t)));
  const xOf = (t) => GEO.A * Math.sin(t) * kOf(t);
  function thetaAt(xr) { let a = -1.3, b = 1.3; for (let i = 0; i < 30; i++) { const m = (a + b) / 2; if (xOf(m) < xr) a = m; else b = m; } return (a + b) / 2; }
  const yAt = (localY, t) => GEO.eye + (localY - GEO.eye) * kOf(t);
  function geo() {
    const W = innerWidth, H = innerHeight;
    GEO.W = W; GEO.H = H; GEO.cx = W / 2;
    GEO.base = H - 150;               // bottom of the icons at the band's centre
    GEO.eye = Math.round(H * 0.38);   // eye height: the band sits below it, so it bows down into an arch
    GEO.A = Math.max(900, W * 0.78);  // cylinder radius
    GEO.P = GEO.A * 1.25;             // perspective distance (eye sits behind the axis)
    GEO.step = SP / GEO.A;
    GEO.edge = thetaAt(W / 2 + 30);
  }

  /* ---------- markup ---------- */
  function bandItems() {
    const S = K().S, out = [];
    [["gear", "Settings"], ["folder", "File Explorer"], ["down", "Downloads"], ["doc", "Documents"]].forEach(([k, n]) => out.push({ k: "place", n, icon: k }));
    out.push({ k: "div", n: "Pinned" });
    S.pinned.forEach((n) => { if (K().byName[n]) out.push({ k: "app", n }); });
    out.push({ k: "div", n: "All apps" });
    K().groups.forEach(([L, as]) => as.forEach((a, i) => out.push({ k: "app", n: a.name, L, first: i === 0 })));
    return out;
  }
  function itemHtml(it, i) {
    const esc = K().esc;
    if (it.k === "place") return `<button class="hz-it hz-place" data-i="${i}" data-place="${esc(it.n)}" aria-label="${esc(it.n)}"><span class="disc">${K().ic(it.icon)}</span></button>`;
    if (it.k === "div") return `<div class="hz-it hz-div" data-i="${i}" aria-hidden="true"><i></i><span>${esc(it.n)}</span></div>`;
    return `<button class="app hz-it" data-i="${i}" data-app="${esc(it.n)}" aria-label="${esc(it.n)}">${K().appImg(K().byName[it.n], ICON)}</button>`;
  }
  function miniPhone() {
    const p = K().S.phone, esc = K().esc, now = new Date(), c = p.call;
    const call = c ? `<span class="m-call ${c.state}">${K().ic(c.state === "ringing" ? "phone" : "hang")}${c.state === "ringing" ? "Incoming" : "On call"}: ${esc(c.name)}</span>` : "";
    const prev = p.notifs.slice(0, 3).map((n) => `<span class="m-n"><i style="background:${n.color}">${esc(n.app[0])}</i><b>${esc(n.title)}</b><em>${esc(n.text)}</em></span>`).join("");
    return `<button class="hz-mini" data-act="hz-open" aria-label="Open phone, ${esc(p.name)}, ${p.battery}%, ${p.notifs.length} notifications">
      <span class="m-screen">
        <span class="m-bar"><span>${esc(p.name)}</span><span class="bat">${K().bat()}</span></span>
        <span class="m-clock" data-clock>${now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false })}</span>
        <span class="m-date">${now.toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" })}</span>
        <span class="m-link ${p.link}"><i></i>${K().linkWord()}</span>
        ${call}
        <span class="m-ns">${prev || '<span class="m-empty">No notifications</span>'}</span>
        <span class="m-more">${p.notifs.length > 3 ? `${p.notifs.length - 3} more on the phone` : "Open for full control"}</span>
      </span></button>`;
  }
  function fullPhone() {
    const p = K().S.phone, esc = K().esc;
    return `<div class="hz-full" role="group" aria-label="Phone, full control">
      <div class="f-screen">
        <header class="f-hd"><div><b>${esc(p.name)}</b><span class="m-link ${p.link}"><i></i>${K().linkWord()}</span></div>
          <span class="bat">${K().bat()}${p.charging ? " charging" : ""}</span>
          <button class="f-x" data-act="hz-close" aria-label="Fold the phone away" title="Fold away">${K().ic("x")}</button></header>
        ${K().phCall()}
        ${K().phActs()}
        <div class="f-sub"><span>Notifications</span>${p.notifs.length ? '<button data-act="clear">Clear all</button>' : ""}</div>
        <div class="f-notifs scroll" style="${p.link === "offline" ? "opacity:.55" : ""}">${K().phNotifs()}</div>
        <div class="f-sub"><span>Phone apps</span><span class="synthetic">Phone content is sample data</span></div>
        ${K().phApps()}
      </div></div>`;
  }
  function render() {
    const SKk = K(), S = SKk.S;
    if (ST.offset === null) { ST.offset = HOME; ST.target = null; ST.vel = 0; ST.G = 0; ST.expanded = false; }
    if (S.phone.call && S.phone.call.state === "ringing") ST.expanded = true;
    if (S.phone.replying) ST.expanded = true;
    const items = bandItems();
    const letters = [["home", "Home"], ...SKk.groups.map(([L]) => [L, L])];
    return `<section class="c-horizon${ST.expanded ? " ph-open" : ""}${S.phone.call && S.phone.call.state === "ringing" ? " ringing" : ""}" aria-label="Start">
      <div class="hz-sky" aria-hidden="true"><div class="aur a1"></div><div class="aur a2"></div></div>
      <svg class="hz-ground" aria-hidden="true"><defs>
        <linearGradient id="hzr" x1="0" x2="1"><stop offset="0" stop-color="#7b6cff" stop-opacity="0"/><stop offset=".28" stop-color="#9fb2ff" stop-opacity=".75"/><stop offset=".5" stop-color="#ffffff"/><stop offset=".72" stop-color="#b9a8ff" stop-opacity=".75"/><stop offset="1" stop-color="#7b6cff" stop-opacity="0"/></linearGradient>
        <linearGradient id="hzg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0b0f33" stop-opacity=".5"/><stop offset=".55" stop-color="#05071a" stop-opacity=".88"/><stop offset="1" stop-color="#03040f" stop-opacity=".96"/></linearGradient>
        <filter id="hzb" x="-5%" y="-300%" width="110%" height="700%"><feGaussianBlur stdDeviation="4"/></filter></defs>
        <path class="fill" fill="url(#hzg)"/><path class="glow" stroke="url(#hzr)" stroke-width="7" fill="none" filter="url(#hzb)" opacity=".9"/><path class="line" stroke="url(#hzr)" stroke-width="1.6" fill="none"/></svg>
      <div class="hz-big" aria-hidden="true"><b></b><span></span></div>
      <p class="hz-hint">Scroll, drag or use the arrow keys to spin the band. Type to search.</p>
      <div class="hz-sun">
        <div class="hz-halo" aria-hidden="true"></div>
        ${miniPhone()}
        ${fullPhone()}
        <div class="hz-plinth">${SKk.me()}<span class="hz-plinth-top" aria-hidden="true"></span>${SKk.powerBtn()}</div>
      </div>
      <div class="hz-band" role="group" aria-label="Apps, pinned first then A to Z">${items.map(itemHtml).join("")}</div>
      <div class="hz-label" aria-hidden="true"></div>
      <nav class="hz-scrub" aria-label="Jump to letter">${letters.map(([L, t]) => `<button data-act="hz-jump" data-l="${L}" aria-label="${L === "home" ? "Home: places and pinned apps" : "Apps starting with " + L}">${L === "home" ? SKk.ic("pin") : t}</button>`).join("")}</nav>
    </section>`;
  }

  /* ---------- per-frame band layout (one rAF, runs only while something moves) ---------- */
  function kick() { if (!ST.raf) ST.raf = requestAnimationFrame(frame); }
  function frame() {
    ST.raf = 0;
    if (!band || !band.isConnected) return;
    let moving = false;
    if (!(ST.drag && ST.drag.active)) {
      if (ST.target !== null) {
        const d = ST.target - ST.offset; ST.offset += d * 0.2;
        if (Math.abs(d) < 0.003) { ST.offset = ST.target; ST.target = null; } else moving = true;
      } else if (Math.abs(ST.vel) > 0.003) {
        ST.offset += ST.vel; ST.vel *= 0.93; moving = true;
        if (ST.offset < lo() || ST.offset > hi()) { ST.vel = 0; ST.target = clamp(ST.offset, lo(), hi()); }
      } else if (ST.offset < lo() || ST.offset > hi()) { ST.target = clamp(ST.offset, lo(), hi()); moving = true; }
    }
    let gt = 0, c = ST.c;
    if (ST.px !== null && inZone(ST.px, ST.py)) { gt = 1; c = ST.offset + thetaAt(ST.px - GEO.cx) / GEO.step; }
    else if (ST.kbd) { gt = 1; c = ST.kc; }
    ST.c = c;
    ST.G += (gt - ST.G) * 0.28; if (Math.abs(gt - ST.G) > 0.003) moving = true; else ST.G = gt;
    layoutItems();
    if (moving) kick();
  }
  function inZone(x, y) {
    if (ST.drag && ST.drag.active) return false;
    if (root && root.classList.contains("ph-open") && Math.abs(x - GEO.cx) < 210 && y < GEO.base - 70) return false;
    const t = thetaAt(x - GEO.cx), top = GEO.base - (ST.G > 0.4 ? SP * 1.9 : SP + 8);
    return y > yAt(top, t) && y < yAt(GEO.base + 16, t);
  }
  function layoutItems() {
    const g = ST.G * MAG, A = GEO.A, span = GEO.edge + 0.06;
    const from = Math.max(0, Math.floor(ST.offset - span / GEO.step - 3)), to = Math.min(N - 1, Math.ceil(ST.offset + span / GEO.step + 3));
    let best = -1, bestD = 9;
    for (let i = 0; i < N; i++) {
      const el = els[i];
      if (i < from || i > to) { if (shown[i]) { el.classList.add("off"); shown[i] = false; } continue; }
      const u = (i - ST.c) / SIG;
      const m = 1 + g * Math.exp(-u * u);
      const p = i + g * SIG * 0.8862 * erf(u);
      const t = (p - ST.offset) * GEO.step;
      if (Math.abs(t) > span) { if (shown[i]) { el.classList.add("off"); shown[i] = false; } continue; }
      if (!shown[i]) { el.classList.remove("off"); shown[i] = true; }
      el.style.transform = `translateZ(${A}px) rotateY(${(-t).toFixed(5)}rad) translateZ(${-A}px) scale(${m.toFixed(4)})`;
      el.style.opacity = clamp((GEO.edge + 0.04 - Math.abs(t)) / 0.1, 0, 1).toFixed(3);
      el.style.zIndex = Math.round(m * 20);
      const d = Math.abs(i - ST.c);
      if (kinds[i] !== "div" && d < bestD) { bestD = d; best = i; }
    }
    if (ST.G > 0.5 && best >= 0 && bestD < 0.75) {
      const u = (best - ST.c) / SIG, m = 1 + g * Math.exp(-u * u), p = best + g * SIG * 0.8862 * erf(u), t = (p - ST.offset) * GEO.step;
      const x = GEO.cx + xOf(t), y = yAt(GEO.base - 6 - ICON * m, t);
      const name = els[best].getAttribute("aria-label");
      if (label.textContent !== name) label.textContent = name;
      label.style.transform = `translate(${x.toFixed(1)}px, ${(y - 10).toFixed(1)}px) translate(-50%, -100%)`;
      label.classList.add("on");
    } else label.classList.remove("on");
    // current letter = the item at the centre of the band
    const ci = clamp(Math.round(ST.offset), 0, N - 1);
    let L = "home", at = -1;
    for (const [k, v] of Object.entries(firstIdx)) if (k !== "home" && v <= ci && v > at) { L = k; at = v; }
    if (L !== ST.letter) setLetter(L);
  }
  function setLetter(L) {
    ST.letter = L;
    const g = K().groups.find(([l]) => l === L);
    bigL.textContent = L === "home" ? "Home" : L;
    root.querySelector(".hz-big").classList.toggle("word", L === "home");
    bigSub.textContent = L === "home" ? `Places and ${K().S.pinned.length} pinned apps` : `${g[1].length} app${g[1].length === 1 ? "" : "s"}`;
    scrubBtns.forEach((b) => b.classList.toggle("on", b.dataset.l === L));
  }

  /* ---------- static geometry: ridge, ground, scrubber ---------- */
  function placeStatic() {
    const W = GEO.W, H = GEO.H, svg = root.querySelector(".hz-ground");
    svg.setAttribute("viewBox", `0 0 ${W} ${H}`); svg.setAttribute("width", W); svg.setAttribute("height", H);
    const ridgeY = GEO.base - SP - 8, pts = [];
    for (let x = -24; x <= W + 24; x += 24) pts.push([x, yAt(ridgeY, thetaAt(x - GEO.cx))]);
    const line = "M" + pts.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join(" L");
    svg.querySelector(".line").setAttribute("d", line);
    svg.querySelector(".glow").setAttribute("d", line);
    svg.querySelector(".fill").setAttribute("d", `${line} L${W + 24} ${H + 10} L-24 ${H + 10} Z`);
    band.style.perspective = GEO.P + "px";
    band.style.perspectiveOrigin = `50% ${GEO.eye}px`;
    els.forEach((el) => { el.style.top = GEO.base - SP + "px"; });
    root.style.setProperty("--hz-ridge", `${H - ridgeY}px`);
    const n = scrubBtns.length, sw = Math.min(W - 420, 1060), x0 = GEO.cx - sw / 2;
    scrubBtns.forEach((b, i) => {
      const x = x0 + (sw * i) / (n - 1), t = thetaAt(x - GEO.cx);
      b.style.left = x.toFixed(1) + "px"; b.style.top = yAt(GEO.base + 30, t).toFixed(1) + "px";
    });
  }

  /* ---------- interaction ---------- */
  const idxOf = (el) => +el.dataset.i;
  function goTo(i) { ST.vel = 0; ST.target = clamp(i, lo(), hi()); kick(); }
  function jump(L) { goTo(L === "home" ? HOME : firstIdx[L]); }
  function setOpen(v) {
    const S = K().S;
    if (!v && ((S.phone.call && S.phone.call.state === "ringing") || S.phone.replying)) v = true;
    if (v === ST.expanded && root.classList.contains("ph-open") === v) return;
    ST.expanded = v;
    root.classList.add("hz-anim"); clearTimeout(ST.animT); ST.animT = setTimeout(() => root?.classList.remove("hz-anim"), 320);
    root.classList.toggle("ph-open", v);
    kick();
  }
  function focusIdx(j) {
    const el = els[j]; if (!el) return;
    el.classList.remove("off"); shown[j] = true;
    ST.kbd = true; ST.kc = j; ST.px = null; goTo(j);
    el.focus({ preventScroll: true });
  }
  function walk(cur, dir) {
    let j = idxOf(cur) + dir;
    while (j >= 0 && j < N && kinds[j] === "div") j += dir;
    if (j >= 0 && j < N) focusIdx(j);
  }

  function after(host) {
    root = host.querySelector(".c-horizon"); band = root.querySelector(".hz-band");
    els = [...band.querySelectorAll(".hz-it")]; N = els.length; shown = els.map(() => true);
    kinds = els.map((e) => (e.classList.contains("hz-div") ? "div" : e.classList.contains("hz-place") ? "place" : "app"));
    label = root.querySelector(".hz-label"); bigL = root.querySelector(".hz-big b"); bigSub = root.querySelector(".hz-big span");
    scrub = root.querySelector(".hz-scrub"); scrubBtns = [...scrub.querySelectorAll("button")];
    firstIdx = { home: 0 };
    bandItems().forEach((it, i) => { if (it.first) firstIdx[it.L] = i; });
    ST.letter = "";
    if (!ST.entered && host.classList.contains("anim")) root.classList.add("hz-enter");
    ST.entered = true;
    geo(); placeStatic(); frame();

    const sun = root.querySelector(".hz-sun"), mini = root.querySelector(".hz-mini");
    // phone: hover or click expands it, leaving folds it away (not while ringing, replying, or keyboard-focused inside)
    mini.addEventListener("pointerenter", () => { clearTimeout(ST.leaveT); ST.enterT = setTimeout(() => setOpen(true), 110); });
    mini.addEventListener("pointerleave", () => clearTimeout(ST.enterT));
    sun.addEventListener("pointerenter", () => clearTimeout(ST.leaveT));
    sun.addEventListener("pointerleave", () => {
      clearTimeout(ST.enterT);
      ST.leaveT = setTimeout(() => {
        const a = document.activeElement;
        if (a && sun.contains(a) && (a.matches("input") || a.matches(":focus-visible"))) return;
        setOpen(false);
      }, 380);
    });
    mini.addEventListener("click", (e) => { e.stopPropagation(); setOpen(true); setTimeout(() => root?.querySelector(".hz-full .ph-acts button, .hz-full button")?.focus({ preventScroll: true }), 0); });
    root.querySelector(".f-x").addEventListener("click", (e) => { e.stopPropagation(); setOpen(false); mini.focus({ preventScroll: true }); });

    // scrubber: click or hover-scrub
    scrub.addEventListener("click", (e) => { const b = e.target.closest("[data-l]"); if (b) { e.stopPropagation(); jump(b.dataset.l); } });
    scrub.addEventListener("pointermove", (e) => { if (e.pointerType === "touch") return; const b = e.target.closest("[data-l]"); if (b && !b.classList.contains("on")) jump(b.dataset.l); });
    scrub.addEventListener("focusin", (e) => { const b = e.target.closest("[data-l]"); if (b && b.matches(":focus-visible")) jump(b.dataset.l); });

    // pointer: magnification + drag-to-spin with momentum
    root.addEventListener("pointermove", (e) => {
      ST.px = e.clientX; ST.py = e.clientY; ST.kbd = false;
      const d = ST.drag;
      if (d && e.pointerId === d.id) {
        const dx = e.clientX - d.x;
        if (!d.active && Math.abs(dx) > 6) { d.active = true; root.setPointerCapture(e.pointerId); root.classList.add("dragging"); ST.target = null; ST.vel = 0; }
        if (d.active) {
          const now = performance.now(), raw = d.o0 - dx / SP;
          const o = raw < lo() ? lo() - (lo() - raw) * 0.35 : raw > hi() ? hi() + (raw - hi()) * 0.35 : raw;
          d.v = d.v * 0.5 + ((o - ST.offset) / Math.max(8, now - d.t)) * 16 * 0.5; d.t = now;
          ST.offset = o;
        }
      }
      kick();
    });
    root.addEventListener("pointerleave", () => { ST.px = null; kick(); });
    root.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || e.target.closest(".hz-sun, .hz-scrub")) return;
      ST.drag = { id: e.pointerId, x: e.clientX, o0: ST.offset, t: performance.now(), v: 0, active: false };
    });
    const endDrag = (e) => {
      const d = ST.drag; if (!d || e.pointerId !== d.id) return;
      ST.drag = null;
      if (d.active) { ST.vel = clamp(d.v, -1.6, 1.6); ST.suppress = true; setTimeout(() => (ST.suppress = false), 60); root.classList.remove("dragging"); kick(); }
    };
    root.addEventListener("dragstart", (e) => e.preventDefault());
    root.addEventListener("pointerup", endDrag); root.addEventListener("pointercancel", endDrag);
    root.addEventListener("click", (e) => { if (ST.suppress) { e.stopPropagation(); e.preventDefault(); ST.suppress = false; } }, true);
    // empty sky closes Start
    root.addEventListener("click", (e) => {
      if (!(e.target === root || e.target === band || e.target.closest(".hz-sky, .hz-ground"))) return;
      if (e.clientY < yAt(GEO.base - SP - 8, thetaAt(e.clientX - GEO.cx))) K().closeStart();
    });
    // wheel / touchpad spins the band (the phone's own lists keep normal scrolling)
    root.addEventListener("wheel", (e) => {
      if (e.target.closest(".hz-full")) return;
      e.preventDefault();
      let d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      if (e.deltaMode === 1) d *= 36;
      ST.vel = 0; ST.target = clamp((ST.target ?? ST.offset) + (d / SP) * 0.85, lo() - 0.4, hi() + 0.4);
      clearTimeout(ST.wheelT); ST.wheelT = setTimeout(() => { if (ST.target !== null) ST.target = clamp(ST.target, lo(), hi()); kick(); }, 140);
      kick();
    }, { passive: false });
    // keyboard: arrows walk the band (the focused item comes to the centre), Home/End, PageUp/PageDown by letter
    root.addEventListener("keydown", (e) => {
      const it = e.target.closest?.(".hz-it");
      if (!it) return;
      if (e.key === "ArrowLeft" || e.key === "ArrowRight") { e.preventDefault(); e.stopPropagation(); walk(it, e.key === "ArrowRight" ? 1 : -1); }
      else if (e.key === "Home" || e.key === "End") { e.preventDefault(); focusIdx(e.key === "Home" ? 0 : N - 1); }
      else if (e.key === "PageDown" || e.key === "PageUp") {
        e.preventDefault();
        const keys = ["home", ...K().groups.map(([l]) => l)], cur = Math.max(0, keys.indexOf(ST.letter));
        const L = keys[clamp(cur + (e.key === "PageDown" ? 1 : -1), 0, keys.length - 1)];
        focusIdx(L === "home" ? 5 : firstIdx[L]);
      }
    });
    root.addEventListener("focusin", (e) => {
      const it = e.target.closest(".hz-it");
      if (it && it.matches(":focus-visible")) { ST.kbd = true; ST.kc = idxOf(it); if (Math.abs(ST.kc - ST.offset) > 8) goTo(ST.kc); kick(); }
      else if (!it && ST.kbd) { ST.kbd = false; kick(); }
      if (e.target.closest(".hz-full") && !ST.expanded) setOpen(true);
    });
    root.addEventListener("focusout", (e) => {
      if (!sun.contains(e.target) || sun.contains(e.relatedTarget) || !e.relatedTarget) return;
      if (ST.expanded && !sun.matches(":hover")) setOpen(false);
    });
    if (!ST.onResize) { ST.onResize = () => { if (root && root.isConnected) { geo(); placeStatic(); frame(); } }; addEventListener("resize", ST.onResize); }
  }
  function teardown() {
    cancelAnimationFrame(ST.raf); ST.raf = 0;
    clearTimeout(ST.enterT); clearTimeout(ST.leaveT); clearTimeout(ST.wheelT); clearTimeout(ST.animT);
    if (ST.onResize) { removeEventListener("resize", ST.onResize); ST.onResize = null; }
    Object.assign(ST, { offset: null, vel: 0, target: null, G: 0, px: null, py: null, kbd: false, expanded: false, drag: null, entered: false, letter: "" });
    root = band = null; els = [];
  }

  window.CONCEPTS = window.CONCEPTS || {};
  window.CONCEPTS.horizon = { host: "full", render, after, teardown };
})();
