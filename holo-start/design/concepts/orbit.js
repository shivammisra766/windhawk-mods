/* Orbit: a radial launcher. Core (time, account, power), ring 1 = pinned, ring 2 = categories that fan their apps
   out along outer arcs, places and the phone as satellites. Same family as the Alt+Tab radial switcher. */
(() => {
  const st = { cat: null, phone: false, played: false, callRef: null, init: false, raf: 0, hov: 0, px: 0, py: 0, tx: 0, ty: 0, fitBound: null };
  const R1 = 210, R2 = 305, RA = 382, RB = 578, ROW = 30, TOP = -306, BOT = 330;
  const CAT_ANG = { AI: 112, Code: 132, Chat: 152, Web: 172, Media: 192, Office: 212, System: 232 };
  const CAT_COL = { AI: "#c9b0ff", Code: "#93b6ff", Chat: "#86d9ea", Web: "#93e2bd", Media: "#ffb3cf", Office: "#ffd38e", System: "#c3cae6" };
  const PLACE_ANG = [258, 274, 290, 306];
  const rad = (d) => (d * Math.PI) / 180;
  const pt = (r, d) => [r * Math.cos(rad(d)), -r * Math.sin(rad(d))];
  const at = (x, y) => `left:${x.toFixed(1)}px;top:${y.toFixed(1)}px`;
  const arc = (r, a0, a1) => { const [x0, y0] = pt(r, a0), [x1, y1] = pt(r, a1); return `M${x0.toFixed(1)} ${y0.toFixed(1)} A${r} ${r} 0 0 0 ${x1.toFixed(1)} ${y1.toFixed(1)}`; };
  const hhmm = () => new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  const dateStr = () => new Date().toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" });
  let byCat = null;
  const cats = () => byCat || (byCat = Object.fromEntries(SK.CATS.map((c) => [c, SK.APPS.filter((a) => SK.category(a.name) === c)])));

  /* ---------- fan: a category's apps as curved lists hugging arcs at RA (and RB when long) ---------- */
  function fanHTML(c, fresh) {
    if (!c) return "";
    const apps = cats()[c], n = apps.length, cap = Math.floor((BOT - TOP) / ROW);
    const cols = n > cap ? 2 : 1, per = Math.ceil(n / cols), h = per * ROW;
    const catY = pt(R2, CAT_ANG[c])[1];
    const cy = Math.min(BOT - h / 2, Math.max(TOP + h / 2, catY));
    let rows = "", arcs = "", k = 0;
    for (let col = 0; col < cols; col++) {
      const R = col ? RB : RA, part = apps.slice(col * per, col * per + per);
      const ys = part.map((_, i) => cy - h / 2 + ROW / 2 + i * ROW);
      part.forEach((a, i) => {
        const y = ys[i], x = -Math.sqrt(R * R - y * y);
        rows += `<div class="o-slot" style="${at(x, y)};--i:${k++}"><button class="app o-row" data-app="${SK.esc(a.name)}" title="${SK.esc(a.name)}">${SK.appImg(a, 24)}<span>${SK.esc(a.name)}</span></button></div>`;
      });
      const y0 = ys[0] - ROW / 2, y1 = ys[ys.length - 1] + ROW / 2;
      const x0 = -Math.sqrt(R * R - y0 * y0), x1 = -Math.sqrt(R * R - y1 * y1);
      arcs += `<path d="M${x0.toFixed(1)} ${y0.toFixed(1)} A${R} ${R} 0 0 0 ${x1.toFixed(1)} ${y1.toFixed(1)}"/>`;
    }
    return `<div class="o-fan${fresh ? " fresh" : ""}" style="--c:${CAT_COL[c]}" role="group" aria-label="${c} apps, ${n}">
      <svg class="o-fanarc" viewBox="-700 -450 1400 900" aria-hidden="true">${arcs}</svg>${rows}</div>`;
  }

  /* ---------- phone, small (satellite) and large (forward) ---------- */
  function satHTML() {
    const p = SK.S.phone, c = p.call, [x, y] = pt(R2, 0);
    const dots = p.notifs.slice(0, 5).map((n) => `<i style="background:${n.color}"></i>`).join("");
    const body = c ? `<span class="o-dev-call">${SK.esc(c.name)}</span><span class="o-dev-n">${c.state === "ringing" ? "Calling" : "On call"}</span>`
      : `<span class="o-dev-time">${hhmm()}</span><span class="o-dots">${dots}</span><span class="o-dev-n">${p.notifs.length ? p.notifs.length + (p.notifs.length === 1 ? " alert" : " alerts") : "No alerts"}</span>`;
    return `<button class="o-sat link-${p.link}${c ? " calling" : ""}" data-act="phone-open" style="${at(x, y)}" aria-label="${SK.esc(p.name)}, ${p.battery}%, ${SK.linkWord()}. Bring the phone forward">
      <span class="o-dev"><span class="o-dev-bar">${SK.bat()}</span>${body}</span><span class="o-sat-name">${SK.esc(p.name)}</span></button>`;
  }
  function bigHTML() {
    const p = SK.S.phone;
    const fresh = !st.phoneShown; st.phoneShown = true;
    return `<section class="o-phone link-${p.link}${fresh ? " fresh" : ""}" aria-label="Phone, ${SK.esc(p.name)}">
      <div class="o-screen">
        <div class="o-sbar"><span>${SK.esc(p.name)}</span><span>${p.link === "connected" ? "" : SK.linkWord() + ", "}${SK.bat()}</span></div>
        <div class="o-phead"><div><div class="o-pclock" data-clock>${hhmm()}</div><div class="o-pdate">${dateStr()}</div></div>
          <button class="o-back" data-act="phone-close" aria-label="Send the phone back to orbit" title="Back to orbit">${SK.ic("x")}</button></div>
        ${SK.phCall()}${SK.phActs()}
        <div class="o-pscroll scroll">
          <div class="o-phd"><span>Notifications</span>${p.notifs.length ? '<button data-act="clear">Clear all</button>' : ""}</div>
          <div class="o-nlist">${SK.phNotifs()}</div>
          <div class="o-phd"><span>Phone apps</span><span class="synthetic">Sample data</span></div>${SK.phApps()}
        </div>
      </div></section>`;
  }

  function render() {
    const p = SK.S.phone;
    if (!st.init) {
      st.init = true;
      const h = new URLSearchParams(location.hash.slice(1));
      if (SK.CATS.includes(h.get("cat"))) st.cat = h.get("cat");
      if (h.get("phone")) st.phone = true;
      if (h.get("call")) p.call = { name: "Amma", state: "ringing" }; /* verification hooks: #cat=Code&phone=1&call=1&link=offline */
      if (h.get("link")) p.link = h.get("link");
    }
    if (p.call && st.callRef !== p.call) { st.callRef = p.call; st.phone = true; }
    if (!p.call) st.callRef = null;
    if (!st.phone) st.phoneShown = false;
    const C = cats();

    const ringSvg = `<svg class="o-rings" viewBox="-700 -450 1400 900" aria-hidden="true">
      <circle class="r1" r="${R1}"/><circle class="r2" r="${R2}"/>
      ${SK.CATS.map((c) => `<path class="seg${st.cat === c ? " on" : ""}" data-c="${c}" style="--c:${CAT_COL[c]}" d="${arc(R2, CAT_ANG[c] - 8.6, CAT_ANG[c] + 8.6)}"/>`).join("")}
      <line class="tether link-${p.link}" x1="128" y1="0" x2="${st.phone ? 250 : R2 - 46}" y2="0"/></svg>`;
    const catBtns = SK.CATS.map((c) => { const [x, y] = pt(R2, CAT_ANG[c]);
      return `<button class="o-cat${st.cat === c ? " on" : ""}" data-act="cat" data-l="${c}" aria-expanded="${st.cat === c}" style="${at(x, y)};--c:${CAT_COL[c]}">${c}<small>${C[c].length}</small></button>`; }).join("");
    const placeBtns = SK.places(true).split("</button>").filter((s) => s.trim()).map((b, i) => { const [x, y] = pt(R2, PLACE_ANG[i]);
      return `<div class="o-place" style="${at(x, y)}">${b}</button></div>`; }).join("");
    const pins = SK.S.pinned.map((n, i) => { const a = SK.byName[n]; if (!a) return ""; const [x, y] = pt(R1, 90 - (360 / SK.S.pinned.length) * i);
      return `<button class="app o-pin" data-app="${SK.esc(n)}" style="${at(x, y)}" aria-label="${SK.esc(n)}">${SK.appImg(a, 44)}</button>`; }).join("");

    return `<section class="c-orbit${st.played ? " settled" : ""}${st.phone ? " phone-fwd" : ""}" aria-label="Start">
      <div class="o-stage">
        <div class="o-layer o-l2"><div class="o-in">${ringSvg}${catBtns}${placeBtns}${st.phone ? "" : satHTML()}
          <p class="o-hint" style="${at(0, R2 + 62)}">Hover a kind to fan out its apps. Type to search.</p></div></div>
        <div class="o-layer o-l1"><div class="o-in" role="group" aria-label="Pinned">${pins}</div></div>
        <div class="o-layer o-lf">${fanHTML(st.cat, false)}</div>
        <div class="o-core"><div class="o-time" data-clock>${hhmm()}</div><div class="o-say" aria-live="polite">${dateStr()}</div>
          <div class="o-acct">${SK.me()}${SK.powerBtn()}</div></div>
        ${st.phone ? bigHTML() : ""}
      </div>
    </section>`;
  }

  function setCat(root, c, fresh = true) {
    if (st.cat === c) return;
    st.cat = c;
    root.querySelector(".o-lf").innerHTML = fanHTML(c, fresh);
    root.querySelectorAll(".o-cat").forEach((b) => { const on = b.dataset.l === c; b.classList.toggle("on", on); b.setAttribute("aria-expanded", on); });
    root.querySelectorAll(".o-rings .seg").forEach((s) => s.classList.toggle("on", s.dataset.c === c));
  }

  const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  const fitScale = () => Math.min(1, (innerHeight - 110) / 730, innerWidth / 1420).toFixed(3);
  function loop() {
    st.px += (st.tx - st.px) * 0.12; st.py += (st.ty - st.py) * 0.12;
    const root = SK.host().querySelector(".c-orbit");
    if (root) { root.style.setProperty("--px", st.px.toFixed(4)); root.style.setProperty("--py", st.py.toFixed(4)); }
    st.raf = Math.abs(st.tx - st.px) + Math.abs(st.ty - st.py) > 0.002 ? requestAnimationFrame(loop) : 0;
  }

  function after(host) {
    const root = host.querySelector(".c-orbit"); if (!root) return;
    root.style.setProperty("--s", fitScale());
    root.style.setProperty("--px", st.px.toFixed(4)); root.style.setProperty("--py", st.py.toFixed(4));
    st.played = true;
    const say = root.querySelector(".o-say"), date = dateStr();

    root.addEventListener("click", (e) => {
      const b = e.target.closest("[data-act]");
      if (b) {
        const a = b.dataset.act;
        if (a === "cat") setCat(root, b.dataset.l);
        else if (a === "phone-open") { st.phone = true; SK.render(false); host.querySelector(".o-back")?.focus({ preventScroll: true }); }
        else if (a === "phone-close") { st.phone = false; SK.render(false); host.querySelector(".o-sat")?.focus({ preventScroll: true }); }
        return;
      }
      if (!e.target.closest("button, input, form, a, .o-core, .o-phone")) SK.closeStart();
    });
    root.addEventListener("pointerover", (e) => {
      const pin = e.target.closest(".o-pin"); if (pin) say.textContent = pin.dataset.app;
      const cat = e.target.closest(".o-cat");
      if (cat) { clearTimeout(st.hov); st.hov = setTimeout(() => setCat(root, cat.dataset.l), 90); }
    });
    root.addEventListener("pointerout", (e) => {
      if (e.target.closest(".o-pin")) say.textContent = date;
      if (e.target.closest(".o-cat")) clearTimeout(st.hov);
    });
    root.addEventListener("focusin", (e) => {
      const t = e.target;
      if (t.classList.contains("o-pin")) say.textContent = t.dataset.app;
      else say.textContent = date;
      if (t.classList.contains("o-cat") && t.matches(":focus-visible")) setCat(root, t.dataset.l);
      if (t.classList.contains("o-sat") && t.matches(":focus-visible")) { st.phone = true; SK.render(false); host.querySelector(".o-back")?.focus({ preventScroll: true }); }
    });
    if (!reduced()) {
      root.addEventListener("pointermove", (e) => {
        st.tx = (e.clientX / innerWidth - 0.5) * 2; st.ty = (e.clientY / innerHeight - 0.5) * 2;
        if (!st.raf) st.raf = requestAnimationFrame(loop);
      });
    }
    if (!st.fitBound) {
      st.fitBound = () => SK.host().querySelector(".c-orbit")?.style.setProperty("--s", fitScale());
      addEventListener("resize", st.fitBound);
    }
  }

  function teardown() {
    cancelAnimationFrame(st.raf); clearTimeout(st.hov);
    if (st.fitBound) { removeEventListener("resize", st.fitBound); st.fitBound = null; }
    Object.assign(st, { raf: 0, played: false, phone: false, cat: null, callRef: null, phoneShown: false, px: 0, py: 0, tx: 0, ty: 0 });
  }

  window.CONCEPTS = window.CONCEPTS || {};
  window.CONCEPTS.orbit = { host: "full", render, after, teardown };
})();
