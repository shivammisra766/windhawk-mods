/* Holo phone: a spatial Start. The desktop dims into cobalt space, a 3D phone stands centre stage and
   every app sits on two curved glass wings around it. The wings are one continuous drum: the pinned
   apps come first, then the whole A-Z library as the same glass tiles. Scrolling rolls both wings
   together; rows read left wing -> right wing across the phone, and rows near the top and bottom
   edges curl away into depth. The phone never moves and stays usable the whole time. */
(() => {
  window.CONCEPTS = window.CONCEPTS || {};
  const REST = { x: 3, y: -5 };
  const MAXT = 8;
  const H = {
    tab: "alerts",   // phone screen tab
    settled: false,  // entrance played; later re-renders must not replay it
    keyOn: false,
    raf: 0,
    tilt: { x: REST.x, y: REST.y, vx: 0, vy: 0, tx: REST.x, ty: REST.y },
    y: 0, ty: 0,     // drum scroll (px of flow), current and target
    jumpL: null,     // letter picked on the rail; it stays lit until the next free scroll
    railL: undefined, top: undefined,
  };
  const reduce = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  const $ = (s, r) => r.querySelector(s);
  const $$ = (s, r) => [...r.querySelectorAll(s)];

  /* ---------- geometry ---------- */
  const R = 760;          // radius of the wing cylinder (px); its axis sits at the viewer
  const F = 190;          // flat band: rows within +-F of the drum centre are face-on and fully lit
  const FE = 320;         // by here a row has curled away and faded out
  const TOPV = -F + 48;   // where a jumped-to row lands (top of the flat band)
  const BOTV = F - 48;    // the last row stops here
  const PIN = { w: 108, h: 104, phi: 19.5, step: 9.4 };
  const LIB = { w: 92, h: 96, phi: 17.5, step: 7.6, per: 4 };
  const GAP = 8;
  const place = (phi) => {
    const rad = (phi * Math.PI) / 180;
    return `translate3d(${(R * Math.sin(rad)).toFixed(1)}px,0,${(R * (1 - Math.cos(rad))).toFixed(1)}px) rotateY(${(-phi).toFixed(2)}deg)`;
  };

  /* rows of the drum, built once from the data: pinned (as before: 3 columns per wing, filled column by
     column), a header, then the library: letter chip + apps flowing 8 per row, 4 per wing. */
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
    // row centres along the flow; the middle pinned row sits at 0 (the drum centre) when y = 0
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

  // prototype-only deep links for screenshots: ?c=holo&holo=apps | controls | call | at-S | y-900
  { const q = new URLSearchParams(location.search).get("holo") || "";
    if (["apps", "controls"].includes(q)) H.tab = q;
    if (q === "call") setTimeout(() => document.getElementById("sim-call")?.click(), 0);
    const m = q.match(/^(at|y)-(\w+)$/);
    if (m) H.deep = m; }

  /* ---------- markup ---------- */
  function cellHtml(c, row) {
    const T = row.kind === "pin" ? PIN : LIB, d = `--d:${c.k};transform:${place(c.phi)};left:${-T.w / 2}px;top:${-T.h / 2}px`;
    if (c.chip) return `<div class="chip" role="heading" aria-level="3" data-l="${c.chip}" style="${d}"><b>${c.chip}</b><span>${c.n} app${c.n > 1 ? "s" : ""}</span></div>`;
    const a = SK.byName[c.app], n = SK.esc(c.app);
    return `<button class="app tile ${row.kind}" data-app="${n}" title="${n}" aria-label="${n}" data-x="${c.phi}" style="${d}">${SK.appImg(a, row.kind === "pin" ? 44 : 36)}<span>${n}</span></button>`;
  }
  function flowHtml() {
    const L = layout();
    return L.rows.map((r, i) => {
      if (r.kind === "head") return `<div class="row head" data-r="${i}">
        <div class="hd" style="transform:${place(-29)}"><b>All apps</b></div>
        <div class="hd" style="transform:${place(29)}"><span>${SK.APPS.length} apps, A to Z. Scroll to browse</span></div></div>`;
      return `<div class="row ${r.kind}" data-r="${i}">${r.cells.map((c) => cellHtml(c, r)).join("")}</div>`;
    }).join("");
  }

  function screen() {
    const P = SK.S.phone, t = H.tab, now = new Date();
    const link = P.link === "connected" ? "" : `<span class="lk ${P.link}">${P.link === "reconnecting" ? "Reconnecting" : "Offline"}</span>`;
    const tabs = [["alerts", `Alerts${P.notifs.length ? ` ${P.notifs.length}` : ""}`], ["apps", "Apps"], ["controls", "Controls"]]
      .map(([k, l]) => `<button role="tab" aria-selected="${t === k}" data-act="holo-tab" data-id="${k}">${l}</button>`).join("");
    let body;
    if (t === "alerts") body = SK.phNotifs() + (P.notifs.length ? `<button class="clear" data-act="clear">Clear all</button>` : "");
    else if (t === "apps") body = SK.phApps() + `<span class="synthetic">Phone apps are sample data</span>`;
    else body = `${SK.phActs()}
      <div class="stat"><div><b>${P.battery}%</b><span>${P.charging ? "Charging" : "On battery"}</span></div><div class="cell"><i style="width:${P.battery}%"></i></div></div>
      <div class="stat"><div><b>${P.link === "connected" ? "Linked" : P.link === "reconnecting" ? "Linking" : "Offline"}</b><span>${SK.linkWord()}</span></div></div>
      <span class="synthetic">Phone content is sample data</span>`;
    return `<div class="sbar"><span>${SK.esc(P.name)}</span><span class="r">${link}${SK.bat()}</span></div>
      <div class="clock" data-clock>${now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false })}</div>
      <div class="date">${now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</div>
      ${SK.phCall()}
      <div class="phtabs" role="tablist" aria-label="Phone">${tabs}</div>
      <div class="stack scroll${P.link === "offline" ? " off" : ""}">${body}</div>`;
  }

  function render() {
    const P = SK.S.phone;
    const present = new Set(SK.groups.map(([L]) => L));
    const slices = Array.from({ length: 8 }, (_, i) => `<i class="slice" style="transform:translateZ(${-(i + 1) * 2}px)"></i>`).join("");
    return `<section class="c-holo${H.settled ? " settled" : ""}${P.call && P.call.state === "ringing" ? " ringing" : ""}" aria-label="Start">
      <div class="space" aria-hidden="true"><i class="floor"></i></div>
      <div class="stage">
        <div class="world">
          <div class="flow" role="group" aria-label="Pinned and all apps">${flowHtml()}</div>
          <div class="phonepos"><div class="enter"><div class="rig">
            ${slices}
            <div class="face" aria-label="${SK.esc(P.name)}"><div class="screen">${screen()}</div><i class="gloss" aria-hidden="true"></i></div>
          </div></div><i class="reflect" aria-hidden="true"></i></div>
        </div>
      </div>
      <nav class="rail" aria-label="All apps by letter">
        <button class="all" data-act="holo-all"></button>
        ${SK.LETTERS.map((L) => `<button data-act="holo-jump" data-l="${L}" ${present.has(L) ? "" : "disabled"} aria-label="Apps starting with ${L}">${L}</button>`).join("")}
      </nav>
      <div class="console">${SK.me()}<span class="sep"></span>${SK.places(false)}<span class="sep"></span>${SK.powerBtn()}</div>
    </section>`;
  }

  /* ---------- drum: paint rows at the current scroll ---------- */
  function paintFlow() {
    const flow = SK.host().querySelector(".c-holo .flow"); if (!flow) return;
    const rows = layout().rows, els = flow.children;
    for (let i = 0; i < els.length; i++) {
      const el = els[i], v = rows[i].pos - H.y, a = Math.abs(v);
      if (a > FE + 40) { if (!el._off) { el._off = true; el.style.visibility = "hidden"; } continue; }
      if (el._off !== false) { el._off = false; el.style.visibility = ""; }
      let y = v, z = 0, rot = 0, o = 1;
      if (a > F) {
        // past the flat band a row slows, sinks back and leans away: the drum's edge
        const d = a - F, s = Math.sign(v);
        y = s * (F + d * 0.86); z = -d * 0.8; rot = -s * Math.min(30, d * 0.2); // top rows lean back, bottom rows lean forward-down
        const t = Math.min(1, (a - F) / (FE - F)); o = 1 - t * t * (3 - 2 * t);
      }
      el.style.transform = `translate3d(0,${y.toFixed(1)}px,${z.toFixed(1)}px) rotateX(${rot.toFixed(2)}deg)`;
      el.style.setProperty("--o", o.toFixed(3));
    }
    railSync();
  }

  // tiles that are curled away cannot be clicked or reached by the kit's arrow keys; judged at the
  // scroll target so a tile being scrolled to is already live
  function gate() {
    const flow = SK.host().querySelector(".c-holo .flow"); if (!flow) return;
    const rows = layout().rows, act = document.activeElement;
    for (let i = 0; i < flow.children.length; i++) {
      const on = Math.abs(rows[i].pos - H.ty) < F + 30, el = flow.children[i];
      if (el._on === on) continue;
      el._on = on; el.classList.toggle("live", on);
      for (const b of el.querySelectorAll(".app")) if (b !== act) b.disabled = !on;
    }
  }

  function railSync() {
    const L = layout(), root = SK.host();
    let cur = null;
    if (H.jumpL) cur = H.jumpL;
    else if (H.y > 1) {
      // the letter of the top row in the flat band; at the very end, the last letter that is in view
      const atEnd = H.y >= L.max - 1;
      for (let i = L.libTop + 1; i < L.rows.length; i++) {
        const r = L.rows[i], v = r.pos - H.y;
        if (atEnd) { if (v < F) cur = r.cells.reduce((l, c) => (c.chip ? c.chip : l), cur || r.L); }
        else if (v >= TOPV - (r.h + GAP) / 2) { cur = r.L; break; }
      }
    }
    if (cur !== H.railL) {
      H.railL = cur;
      $$(".rail [data-l]", root).forEach((b) => b.classList.toggle("on", b.dataset.l === cur));
    }
    const top = H.ty < L.libY - 40;
    if (top !== H.top) {
      H.top = top;
      const all = $(".rail .all", root);
      if (all) all.innerHTML = top ? `All<b>${SK.APPS.length}</b>` : `Top`;
      if (all) all.setAttribute("aria-label", top ? `All ${SK.APPS.length} apps` : "Back to pinned apps");
    }
  }

  function scrollTo(y, instant) {
    H.ty = clampY(y);
    if (instant || reduce()) H.y = H.ty;
    gate(); kick();
  }
  // bring a flow row into the flat band
  function reveal(i) {
    const r = layout().rows[i], v = r.pos - H.ty;
    if (v < TOPV) scrollTo(r.pos - TOPV);
    else if (v > BOTV) scrollTo(r.pos - BOTV);
  }
  function jump(L) {
    const i = layout().chipRow[L]; if (i == null) return;
    H.jumpL = L; scrollTo(layout().rows[i].pos - TOPV);
    const c = $(`.chip[data-l="${L}"]`, SK.host());
    if (c) { c.classList.remove("hit"); void c.offsetWidth; c.classList.add("hit"); }
  }

  /* ---------- one rAF loop: tilt spring + drum scroll, runs only while something moves ---------- */
  function aim(e) {
    const t = H.tilt;
    if (e.target.closest(".face")) { t.tx = 0; t.ty = 0; } // faces you, flat and crisp, while you use it
    else {
      const dx = Math.max(-1, Math.min(1, (e.clientX - innerWidth / 2) / (innerWidth / 2)));
      const dy = Math.max(-1, Math.min(1, (e.clientY - innerHeight * 0.44) / (innerHeight / 2)));
      t.ty = dx * MAXT; t.tx = -dy * MAXT;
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
    const dy = H.ty - H.y, flowMoving = dy !== 0;
    if (flowMoving) H.y = Math.abs(dy) < 0.4 ? H.ty : H.y + dy * 0.2;
    paint();
    if (flowMoving) paintFlow();
    H.raf = tiltDone && H.y === H.ty ? 0 : requestAnimationFrame(step);
  }
  function paint() {
    const rig = SK.host().querySelector(".c-holo .rig"); if (!rig) return;
    const t = H.tilt;
    rig.style.transform = `rotateX(${t.x.toFixed(3)}deg) rotateY(${t.y.toFixed(3)}deg)`;
    rig.style.setProperty("--gx", (t.y / MAXT).toFixed(3));
    rig.style.setProperty("--gy", (t.x / MAXT).toFixed(3));
  }

  /* ---------- keys and wheel ---------- */
  // arrows inside the wings walk the drum grid (scrolling as needed); at a wing's inner or outer edge
  // they fall through to the kit's geometric move, which reaches the phone, the rail or the console
  function arrow(e) {
    const b = document.activeElement, rowEl = b.closest(".row"), rows = layout().rows;
    const r = +rowEl.dataset.r, x = +b.dataset.x;
    const tilesOf = (i) => [...SK.host().querySelectorAll(`.c-holo .row[data-r="${i}"] .app`)];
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
    if (!to) return; // let the kit handle it
    e.preventDefault(); e.stopPropagation();
    H.jumpL = null;
    reveal(+to.closest(".row").dataset.r);
    to.disabled = false;
    to.focus({ preventScroll: true });
  }
  function onKey(e) {
    const root = SK.host();
    if (!SK.S.open || !root.querySelector(".c-holo") || e.target.matches("input") || document.querySelector(".ctx") || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key.startsWith("Arrow") && document.activeElement?.matches(".c-holo .flow .app")) return arrow(e);
    const page = 3 * (LIB.h + GAP);
    const k = { PageDown: H.ty + page, PageUp: H.ty - page, Home: 0, End: layout().max }[e.key];
    if (k == null) return;
    e.preventDefault(); H.jumpL = null; scrollTo(k);
    // keep keyboard focus on a live tile
    const a = document.activeElement;
    if (a?.matches(".c-holo .flow .app") || !root.contains(a)) {
      const ts = $$(".c-holo .row.live .app", root);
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

  function after(root) {
    const sec = $(".c-holo", root);
    if (reduce()) Object.assign(H.tilt, { x: 0, y: 0, tx: 0, ty: 0 });
    if (H.deep) { const m = H.deep; H.deep = null; if (m[1] === "at") { H.jumpL = m[2]; H.ty = H.y = clampY(layout().rows[layout().chipRow[m[2]]].pos - TOPV); } else H.ty = H.y = clampY(+m[2]); }
    H.railL = undefined; H.top = undefined;
    paint(); paintFlow(); gate();
    if (!H.settled) setTimeout(() => { H.settled = true; SK.host().querySelector(".c-holo")?.classList.add("settled"); }, 420);
    if (!H.keyOn) { document.addEventListener("keydown", onKey, true); H.keyOn = true; }
    sec.addEventListener("pointermove", aim, { passive: true });
    sec.addEventListener("pointerleave", () => { H.tilt.tx = REST.x; H.tilt.ty = REST.y; kick(); });
    sec.addEventListener("wheel", onWheel, { passive: true });
    sec.addEventListener("scroll", () => { sec.scrollTop = 0; sec.scrollLeft = 0; }); // overflow is hidden; never let focus scroll it
    sec.addEventListener("focusin", (e) => { const t = e.target.closest(".flow .app"); if (t) reveal(+t.closest(".row").dataset.r); });
    sec.addEventListener("click", (e) => {
      const b = e.target.closest("[data-act]");
      if (b) {
        const a = b.dataset.act;
        if (a === "holo-tab") { H.tab = b.dataset.id; SK.render(); }
        else if (a === "holo-all") { H.jumpL = null; scrollTo(H.top ? layout().libY : 0); }
        else if (a === "holo-jump") jump(b.dataset.l);
        return; // kit actions are handled by proto.js
      }
      if (!e.target.closest("button, input, form, .face, .chip, .hd, .console, .rail")) SK.closeStart();
    });
  }

  function teardown() {
    if (H.raf) cancelAnimationFrame(H.raf);
    H.raf = 0;
    if (H.keyOn) { document.removeEventListener("keydown", onKey, true); H.keyOn = false; }
    H.settled = false; H.y = H.ty = 0; H.jumpL = null;
    Object.assign(H.tilt, { x: REST.x, y: REST.y, tx: REST.x, ty: REST.y, vx: 0, vy: 0 });
  }

  window.CONCEPTS.holo = { host: "full", render, after, teardown };
})();
