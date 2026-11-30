/* Holo in bloom (mix A): Start blooms out of the top bar's island as one near-black liquid shape fused to the
   top edge (Island bloom), and inside that shape lives Holo's world: a 3D phone hanging from the island and
   swinging gently toward the pointer, with two curved glass-tile wings that hold the whole library as one
   drum (pinned first, then A-Z with letter tiles). Depth happens inside the shape: the shape is the stage,
   with its own perspective; the ground is the bloom's near-black, lit only by soft cobalt glows for state.
   The phone's own island pill sits exactly where the bar's island was and carries time / call / DND. */
(() => {
  window.CONCEPTS = window.CONCEPTS || {};
  const REST = { x: -1.5, y: -4 };
  const MAXX = 4, MAXY = 8;   // tilt limits (deg); the phone hangs from its top edge, so X tilt stays small
  const H = {
    tab: "alerts",
    keyOn: false, raf: 0, animT: 0,
    tilt: { x: REST.x, y: REST.y, vx: 0, vy: 0, tx: REST.x, ty: REST.y },
    y: 0, ty: 0,      // drum scroll (px of flow), current and target
    jumpL: null,      // letter picked on the rail; lit until the next free scroll
    railL: undefined, top: undefined,
  };
  const reduce = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  const $ = (s, r) => r.querySelector(s);
  const $$ = (s, r) => [...r.querySelectorAll(s)];
  const root = () => SK.host().querySelector(".c-mixa");

  /* ---------- geometry (the shape is 1300 x 700; the drum is sized to stay inside it) ---------- */
  const R = 640;          // wing cylinder radius
  const CY = 312;         // drum centre, px from the top of the shape (the phone's middle)
  const F = 160;          // flat band: rows within +-F of the centre are face-on and fully lit
  const FE = 262;         // by here a row has curled away and faded out (top: the shape's top edge is close)
  const FB = 178, FEB = 338; // the bottom has more room, so the next rows peek out below the flat band
  const TOPV = -F + 44;   // where a jumped-to row lands
  const BOTV = F - 44;    // the last row stops here
  const PIN = { w: 104, h: 100, phi: 19.6, step: 10.2 };
  const LIB = { w: 84, h: 92, phi: 17.8, step: 8.1, per: 4 };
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
          const k = s === 0 ? cols - 1 - c : c; // ring index, 0 = next to the phone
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

  // prototype-only deep links for screenshots: ?c=mixa&mixa=apps | call | at-S | y-900
  { const q = new URLSearchParams(location.search).get("mixa") || "";
    if (q === "apps") H.tab = "apps";
    if (q === "call") setTimeout(() => document.getElementById("sim-call")?.click(), 300);
    const m = q.match(/^(at|y)-(\w+)$/);
    if (m) H.deep = m; }

  /* ---------- markup ---------- */
  function cellHtml(c, row) {
    const T = row.kind === "pin" ? PIN : LIB, d = `--d:${c.k};transform:${place(c.phi)};left:${-T.w / 2}px;top:${-T.h / 2}px`;
    if (c.chip) return `<div class="chip" role="heading" aria-level="3" data-l="${c.chip}" style="${d}"><b>${c.chip}</b><span>${c.n} app${c.n > 1 ? "s" : ""}</span></div>`;
    const a = SK.byName[c.app], n = SK.esc(c.app);
    return `<button class="app tile ${row.kind}" data-app="${n}" title="${n}" aria-label="${n}" data-x="${c.phi}" style="${d}">${SK.appImg(a, row.kind === "pin" ? 40 : 32)}<span>${n}</span></button>`;
  }
  function flowHtml() {
    return layout().rows.map((r, i) => {
      if (r.kind === "head") return `<div class="row head" data-r="${i}">
        <div class="hd" style="transform:${place(-30)}"><b>All apps</b></div>
        <div class="hd" style="transform:${place(30)}"><span>${SK.APPS.length} apps, A to Z</span></div></div>`;
      return `<div class="row ${r.kind}" data-r="${i}">${r.cells.map((c) => cellHtml(c, r)).join("")}</div>`;
    }).join("");
  }

  const hhmm = () => new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  const elapsed = (c) => { if (!c.t0) return "0:00"; const s = Math.floor((Date.now() - c.t0) / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };

  // the phone's island: sits exactly where the bar's island was (top 8, centred, 150 x 34)
  function island() {
    const p = SK.S.phone, c = p.call, E = SK.esc;
    if (c && c.state === "ringing") return `<div class="isl ring" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub">calling</span></div>`;
    if (c) return `<div class="isl live" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub" data-calltime>${elapsed(c)}</span></div>`;
    const st = [p.dnd ? `<span class="st" title="Do not disturb is on">${SK.ic("moon")}</span>` : "", p.ringing ? `<span class="st" title="Phone is ringing">${SK.ic("ring")}</span>` : ""].join("");
    return `<div class="isl">${st}<span data-clock>${hhmm()}</span></div>`;
  }
  function callCard() {
    const c = SK.S.phone.call, E = SK.esc;
    if (!c) return "";
    if (c.state === "ringing") return `<div class="mx-call ringing" role="alert"><div class="who"><b>${E(c.name)}</b><span>Incoming call</span></div>
      <button class="rej" data-act="reject" aria-label="Decline" title="Decline">${SK.ic("hang")}</button><button class="ans" data-act="answer" aria-label="Answer" title="Answer">${SK.ic("phone")}</button></div>`;
    return `<div class="mx-call"><div class="who"><b>${E(c.name)}</b><span>On call, audio on the phone</span></div>
      <button class="rej" data-act="end" aria-label="End call" title="End call">${SK.ic("hang")}</button></div>`;
  }

  function screen() {
    const P = SK.S.phone, E = SK.esc, n = P.notifs.length;
    const date = new Date().toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" });
    const ctl = [["dnd", "moon", "Do not disturb", P.dnd], ["ring", "ring", P.ringing ? "Stop ringing" : "Ring phone", P.ringing], ["mirror", "mirror", "Mirror", null]]
      .map(([a, i, l, on]) => `<button data-act="${a}"${on === null ? "" : ` aria-pressed="${on}"`}><span class="o">${SK.ic(i)}</span><span>${l}</span></button>`).join("");
    const tabs = [["alerts", `Alerts${n ? ` <i>${n}</i>` : ""}`], ["apps", "Apps"]]
      .map(([k, l]) => `<button role="tab" aria-selected="${H.tab === k}" data-act="mixa-tab" data-id="${k}">${l}</button>`).join("");
    const body = H.tab === "alerts" ? SK.phNotifs() : SK.phApps();
    return `${island()}
      <div class="ph-h"><b>${E(P.name)}</b><span class="bat">${SK.bat()}</span></div>
      <div class="ph-link"><span class="ld"></span><span>${SK.linkWord()}</span><span class="dt">${date}</span></div>
      ${callCard()}
      <div class="mx-ctl">${ctl}</div>
      <div class="mx-tabs"><div class="seg" role="tablist" aria-label="Phone">${tabs}</div>
        ${H.tab === "alerts" && n ? '<button class="clear" data-act="clear">Clear all</button>' : ""}</div>
      ${P.link === "offline" ? `<div class="mx-off">Phone is out of reach. Actions wait until it is back.</div>` : ""}
      <div class="stack scroll${P.link === "offline" ? " off" : ""}">${body}</div>
      <div class="ph-foot"><span class="synthetic">Sample phone data</span><span class="home" aria-hidden="true"></span></div>`;
  }

  function render() {
    const P = SK.S.phone, c = P.call;
    const present = new Set(SK.groups.map(([L]) => L));
    const slices = Array.from({ length: 7 }, (_, i) => `<i class="slice" style="transform:translateZ(${-(i + 1) * 2}px)"></i>`).join("");
    return `<section class="c-mixa${c ? (c.state === "ringing" ? " ringing" : " live") : ""} ${P.link}" aria-label="Start">
      <div class="shape" aria-hidden="true"></div>
      <div class="stage">
        <i class="glow" aria-hidden="true"></i>
        <div class="world">
          <div class="flow" role="group" aria-label="Pinned and all apps">${flowHtml()}</div>
          <div class="phonepos"><div class="enter"><div class="rig">
            ${slices}
            <div class="face" aria-label="${SK.esc(P.name)}, phone"><div class="screen">${screen()}</div><i class="gloss" aria-hidden="true"></i></div>
          </div></div></div>
        </div>
        <nav class="rail" aria-label="All apps by letter">
          <button class="all" data-act="mixa-all"></button>
          ${SK.LETTERS.map((L) => `<button data-act="mixa-jump" data-l="${L}" ${present.has(L) ? "" : "disabled"} aria-label="Apps starting with ${L}">${L}</button>`).join("")}
        </nav>
        <div class="console">${SK.me()}<span class="sep"></span>${SK.places(false)}<span class="sep"></span>${SK.powerBtn()}</div>
      </div>
    </section>`;
  }

  /* ---------- drum ---------- */
  function paintFlow() {
    const r0 = root(), flow = r0 && $(".flow", r0); if (!flow) return;
    const rows = layout().rows, els = flow.children;
    for (let i = 0; i < els.length; i++) {
      const el = els[i], v = rows[i].pos - H.y, a = Math.abs(v);
      if (a > (v > 0 ? FEB : FE) + 40) { if (!el._off) { el._off = true; el.style.visibility = "hidden"; } continue; }
      if (el._off !== false) { el._off = false; el.style.visibility = ""; }
      let y = v, z = 0, rot = 0, o = 1;
      const f = v > 0 ? FB : F, fe = v > 0 ? FEB : FE;
      if (a > f) {
        const d = a - f, s = Math.sign(v);
        y = s * (f + d * 0.98); z = -d * 0.9; rot = -s * Math.min(24, d * 0.18);
        const t = Math.min(1, (a - f) / (fe - f)); o = 1 - t * t * (3 - 2 * t);
      }
      el.style.transform = `translate3d(0,${y.toFixed(1)}px,${z.toFixed(1)}px) rotateX(${rot.toFixed(2)}deg)`;
      el.style.setProperty("--o", o.toFixed(3));
    }
    railSync();
  }
  // curled-away tiles cannot be clicked or reached by arrow keys; judged at the scroll target
  function gate() {
    const r0 = root(), flow = r0 && $(".flow", r0); if (!flow) return;
    const rows = layout().rows, act = document.activeElement;
    for (let i = 0; i < flow.children.length; i++) {
      const dv = rows[i].pos - H.ty, on = dv > -F - 30 && dv < FB + 20, el = flow.children[i];
      if (el._on === on) continue;
      el._on = on; el.classList.toggle("live", on);
      for (const b of el.querySelectorAll(".app")) if (b !== act) b.disabled = !on;
    }
  }
  function railSync() {
    const L = layout(), r0 = root(); if (!r0) return;
    let cur = null;
    if (H.jumpL) cur = H.jumpL;
    else if (H.y > 1) {
      const atEnd = H.y >= L.max - 1;
      for (let i = L.libTop + 1; i < L.rows.length; i++) {
        const r = L.rows[i], v = r.pos - H.y;
        if (atEnd) { if (v < F) cur = r.cells.reduce((l, c) => (c.chip ? c.chip : l), cur || r.L); }
        else if (v >= TOPV - (r.h + GAP) / 2) { cur = r.L; break; }
      }
    }
    if (cur !== H.railL) {
      H.railL = cur;
      $$(".rail [data-l]", r0).forEach((b) => b.classList.toggle("on", b.dataset.l === cur));
    }
    const top = H.ty < L.libY - 40;
    if (top !== H.top) {
      H.top = top;
      const all = $(".rail .all", r0);
      if (all) { all.innerHTML = top ? `All<b>${SK.APPS.length}</b>` : `Top`; all.setAttribute("aria-label", top ? `All ${SK.APPS.length} apps` : "Back to pinned apps"); }
    }
  }
  function scrollTo(y, instant) {
    H.ty = clampY(y);
    if (instant || reduce()) H.y = H.ty;
    gate(); kick();
  }
  function reveal(i) {
    const r = layout().rows[i], v = r.pos - H.ty;
    if (v < TOPV) scrollTo(r.pos - TOPV);
    else if (v > BOTV) scrollTo(r.pos - BOTV);
  }
  function jump(L) {
    const i = layout().chipRow[L]; if (i == null) return;
    H.jumpL = L; scrollTo(layout().rows[i].pos - TOPV);
    const c = $(`.chip[data-l="${L}"]`, root());
    if (c) { c.classList.remove("hit"); void c.offsetWidth; c.classList.add("hit"); }
  }

  /* ---------- one rAF loop: tilt spring + drum scroll, runs only while something moves ---------- */
  function aim(e) {
    const t = H.tilt;
    if (H.hold) return;
    if (e.target.closest(".face")) { t.tx = 0; t.ty = 0; } // hangs still and faces you while you use it
    else {
      const b = root().getBoundingClientRect();
      const dx = Math.max(-1, Math.min(1, (e.clientX - (b.left + b.width / 2)) / (b.width / 2)));
      const dy = Math.max(-1, Math.min(1, (e.clientY - (b.top + CY)) / (b.height / 2)));
      t.ty = dx * MAXY; t.tx = -dy * MAXX;
    }
    kick();
  }
  function kick() {
    if (reduce()) { const t = H.tilt; t.x = t.tx = 0; t.y = t.ty = 0; t.vx = t.vy = 0; H.y = H.ty; paint(); paintFlow(); return; }
    if (!H.raf) H.raf = requestAnimationFrame(step);
  }
  function step() {
    const t = H.tilt;
    t.vx = (t.vx + (t.tx - t.x) * 0.075) * 0.8;
    t.vy = (t.vy + (t.ty - t.y) * 0.075) * 0.8;
    t.x += t.vx; t.y += t.vy;
    const tiltDone = Math.abs(t.tx - t.x) < 0.01 && Math.abs(t.ty - t.y) < 0.01 && Math.abs(t.vx) < 0.01 && Math.abs(t.vy) < 0.01;
    if (tiltDone) { t.x = t.tx; t.y = t.ty; }
    const dy = H.ty - H.y, moving = dy !== 0;
    if (moving) H.y = Math.abs(dy) < 0.4 ? H.ty : H.y + dy * 0.2;
    paint();
    if (moving) paintFlow();
    H.raf = tiltDone && H.y === H.ty ? 0 : requestAnimationFrame(step);
  }
  function paint() {
    const r0 = root(), rig = r0 && $(".rig", r0); if (!rig) return;
    const t = H.tilt;
    rig.style.transform = `rotateX(${t.x.toFixed(3)}deg) rotateY(${t.y.toFixed(3)}deg)`;
    rig.style.setProperty("--gx", (t.y / MAXY).toFixed(3));
    rig.style.setProperty("--gy", (t.x / MAXX).toFixed(3));
  }

  /* ---------- keys and wheel ---------- */
  // arrows inside the wings walk the drum grid (scrolling as needed); at a wing's edge they fall through to
  // the kit's geometric move, which reaches the phone, the rail or the console
  function arrow(e) {
    const b = document.activeElement, rowEl = b.closest(".row"), rows = layout().rows;
    const r = +rowEl.dataset.r, x = +b.dataset.x;
    const tilesOf = (i) => [...root().querySelectorAll(`.row[data-r="${i}"] .app`)];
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
    H.jumpL = null;
    reveal(+to.closest(".row").dataset.r);
    to.disabled = false;
    to.focus({ preventScroll: true });
  }
  function onKey(e) {
    const host = SK.host();
    if (!SK.S.open || !root() || e.target.matches("input") || document.querySelector(".ctx") || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key.startsWith("Arrow") && document.activeElement?.matches(".c-mixa .flow .app")) return arrow(e);
    const page = 3 * (LIB.h + GAP);
    const k = { PageDown: H.ty + page, PageUp: H.ty - page, Home: 0, End: layout().max }[e.key];
    if (k == null) return;
    e.preventDefault(); H.jumpL = null; scrollTo(k);
    const a = document.activeElement;
    if (a?.matches(".c-mixa .flow .app") || !host.contains(a)) {
      const ts = $$(".c-mixa .row.live .app", host);
      const pick = ts.find((t) => layout().rows[+t.closest(".row").dataset.r].pos - H.ty >= TOPV - 60) || ts[0];
      pick?.focus({ preventScroll: true });
    }
  }
  function onWheel(e) {
    if (e.target.closest(".stack")) return; // the phone's own list scrolls normally
    const k = e.deltaMode === 1 ? 40 : e.deltaMode === 2 ? innerHeight : 1;
    H.jumpL = null;
    scrollTo(H.ty + e.deltaY * k);
  }

  function after(host) {
    const sec = $(".c-mixa", host);
    const isl = document.querySelector(".topbar .island");
    if (isl) {
      // centre the bloom under wherever the bar's island actually is, so the phone's island lands on it exactly
      const b = isl.getBoundingClientRect();
      if (b.width) sec.style.translate = `${Math.round(b.left + b.width / 2 - innerWidth / 2)}px 0`;
      isl.style.visibility = "hidden";
    }
    if (host.classList.contains("anim") && !H.animT) H.animT = setTimeout(() => { host.classList.remove("anim"); H.animT = 0; }, 360);
    if (reduce()) Object.assign(H.tilt, { x: 0, y: 0, tx: 0, ty: 0 });
    if (H.deep) { const m = H.deep; H.deep = null; if (m[1] === "at") { H.jumpL = m[2]; H.ty = H.y = clampY(layout().rows[layout().chipRow[m[2]]].pos - TOPV); } else H.ty = H.y = clampY(+m[2]); }
    H.railL = undefined; H.top = undefined;
    paint(); paintFlow(); gate();
    if (!H.keyOn) { document.addEventListener("keydown", onKey, true); H.keyOn = true; }
    sec.addEventListener("pointermove", aim, { passive: true });
    // a press on the phone freezes its swing, so a button never slides out from under a click
    sec.addEventListener("pointerdown", (e) => { if (!e.target.closest(".face")) return; const t = H.tilt; H.hold = true; t.tx = t.x; t.ty = t.y; t.vx = t.vy = 0; }, true);
    if (!H.upOn) { H.upOn = () => { H.hold = false; }; addEventListener("pointerup", H.upOn, true); addEventListener("pointercancel", H.upOn, true); }
    sec.addEventListener("pointerleave", () => { H.tilt.tx = REST.x; H.tilt.ty = REST.y; kick(); });
    sec.addEventListener("wheel", onWheel, { passive: true });
    const stage = $(".stage", sec);
    stage.addEventListener("scroll", () => { stage.scrollTop = 0; stage.scrollLeft = 0; }); // overflow is clipped; never let focus scroll it
    sec.addEventListener("focusin", (e) => { const t = e.target.closest(".flow .app"); if (t) reveal(+t.closest(".row").dataset.r); });
    sec.addEventListener("click", (e) => {
      const b = e.target.closest('[data-act^="mixa-"]'); if (!b) return;
      e.stopPropagation();
      const a = b.dataset.act;
      if (a === "mixa-tab") { H.tab = b.dataset.id; SK.render(); const s = $(".c-mixa .stack", SK.host()); if (s) s.scrollTop = 0; }
      else if (a === "mixa-all") { H.jumpL = null; scrollTo(H.top ? layout().libY : 0); }
      else if (a === "mixa-jump") jump(b.dataset.l);
    });
  }

  function teardown(host) {
    const isl = document.querySelector(".topbar .island"); if (isl) isl.style.visibility = "";
    clearTimeout(H.animT); H.animT = 0;
    if (host) host.classList.remove("anim");
    if (H.raf) cancelAnimationFrame(H.raf);
    H.raf = 0;
    if (H.keyOn) { document.removeEventListener("keydown", onKey, true); H.keyOn = false; }
    if (H.upOn) { removeEventListener("pointerup", H.upOn, true); removeEventListener("pointercancel", H.upOn, true); H.upOn = null; }
    H.hold = false; H.y = H.ty = 0; H.jumpL = null;
    Object.assign(H.tilt, { x: REST.x, y: REST.y, tx: REST.x, ty: REST.y, vx: 0, vy: 0 });
  }

  window.CONCEPTS.mixa = { host: "top", render, after, teardown };
})();
