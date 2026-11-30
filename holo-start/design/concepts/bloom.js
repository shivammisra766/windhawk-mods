/* Concept "Island bloom": Start grows out of the top bar's island. The phone hangs from the island; pinned apps sit in
   capsule rails on the left, the library (category capsules that expand in place, or A to Z with a capsule scrubber)
   on the right. Host "top"; the section pulls itself up 8px so the shape hangs from the screen's top edge. */
(() => {
  const ORDER = ["AI", "Code", "Chat", "Web", "Media", "Office", "System"];
  const st = { lib: "cat", cat: "Code", ptab: "alerts", animT: 0 };
  let byCat = null;
  const cats = () => byCat || (byCat = (() => {
    const m = {}; ORDER.forEach((c) => (m[c] = []));
    window.SK.APPS.forEach((a) => m[window.SK.category(a.name)].push(a));
    return m;
  })());
  const hhmm = () => new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
  const elapsed = (c) => { if (!c.t0) return "0:00"; const s = Math.floor((Date.now() - c.t0) / 1000); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; };

  function island() {
    const SK = window.SK, p = SK.S.phone, c = p.call, E = SK.esc;
    if (c && c.state === "ringing") return `<div class="isl ring" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub">calling</span></div>`;
    if (c) return `<div class="isl live" role="status"><span class="dot"></span><b>${E(c.name)}</b><span class="sub" data-calltime>${elapsed(c)}</span></div>`;
    return `<div class="isl">${p.dnd ? SK.ic("moon") : ""}${p.ringing ? SK.ic("ring") : ""}<span data-clock>${hhmm()}</span></div>`;
  }

  function callCard() {
    const SK = window.SK, c = SK.S.phone.call, E = SK.esc;
    if (!c) return "";
    if (c.state === "ringing") return `<div class="bl-call ringing" role="alert"><div class="who"><b>${E(c.name)}</b><span>Incoming call</span></div>
      <button class="rej" data-act="reject" aria-label="Decline">${SK.ic("hang")}</button><button class="ans" data-act="answer" aria-label="Answer">${SK.ic("phone")}</button></div>`;
    return `<div class="bl-call"><div class="who"><b>${E(c.name)}</b><span>On call, audio on the phone</span></div>
      <button class="rej" data-act="end" aria-label="End call">${SK.ic("hang")}</button></div>`;
  }

  function phone() {
    const SK = window.SK, p = SK.S.phone, E = SK.esc;
    const link = p.link;
    const ctl = [["dnd", "moon", "Do not disturb", p.dnd], ["ring", "ring", p.ringing ? "Stop ringing" : "Ring phone", p.ringing], ["mirror", "mirror", "Mirror", null]]
      .map(([a, i, l, on]) => `<button data-act="${a}"${on === null ? "" : ` aria-pressed="${on}"`}><span class="o">${SK.ic(i)}</span><span>${l}</span></button>`).join("");
    const n = p.notifs.length;
    const tabs = `<div class="bl-tabs"><div class="seg" role="tablist" aria-label="Phone">
        <button role="tab" data-act="bloom-ptab" data-l="alerts" aria-selected="${st.ptab === "alerts"}">Alerts${n ? ` <i>${n}</i>` : ""}</button>
        <button role="tab" data-act="bloom-ptab" data-l="apps" aria-selected="${st.ptab === "apps"}">Apps</button></div>
        ${st.ptab === "alerts" && n ? '<button class="clear" data-act="clear">Clear all</button>' : ""}</div>`;
    const body = st.ptab === "alerts" ? SK.phNotifs() : SK.phApps();
    const offline = link === "offline" ? `<div class="bl-off">Phone is out of reach. Last seen 12 min ago; actions wait until it is back.</div>` : "";
    return `<div class="phone ${link}${p.call ? " oncall" : ""}" aria-label="${E(p.name)}, phone">
      <div class="screen">
        ${island()}
        <div class="ph-body">
          <div class="ph-h"><b>${E(p.name)}</b><span class="bat">${SK.bat()}</span></div>
          <div class="ph-link"><span class="ld"></span>${SK.linkWord()}</div>
          ${callCard()}
          <div class="bl-ctl">${ctl}</div>
          ${tabs}
          ${offline}
          <div class="ph-scroll scroll${link === "offline" ? " dim" : ""}">${body}</div>
          <div class="ph-foot"><span class="synthetic">Sample phone data</span><span class="home" aria-hidden="true"></span></div>
        </div>
      </div></div>`;
  }

  function library() {
    const SK = window.SK, E = SK.esc, C = cats();
    const chip = (a) => `<button class="app chip" data-app="${E(a.name)}" title="${E(a.name)}">${SK.appImg(a, 20)}<span>${E(a.name)}</span></button>`;
    if (st.lib === "cat") return ORDER.map((c) => {
      const as = C[c], open = st.cat === c;
      return `<div class="cap${open ? " open" : ""}" data-cat="${c}">
        <button class="cap-h" data-act="bloom-cat" data-l="${c}" aria-expanded="${open}"><b>${c}</b><span class="n">${as.length}</span>
          <span class="pv" aria-hidden="true">${open ? "" : as.slice(0, 4).map((a) => SK.appImg(a, 20)).join("")}</span><svg class="i chev" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 10l5 5 5-5"/></svg></button>
        ${open ? `<div class="chips">${as.map(chip).join("")}</div>` : ""}</div>`;
    }).join("");
    return SK.groups.map(([L, as]) => `<div class="grp" data-letter="${L}"><span class="lt">${L}</span><div class="chips">${as.map(chip).join("")}</div></div>`).join("");
  }

  function render() {
    const SK = window.SK, E = SK.esc, S = SK.S;
    const pinned = S.pinned.filter((n) => SK.byName[n]);
    const rails = []; for (let i = 0; i < pinned.length; i += 6) rails.push(pinned.slice(i, i + 6));
    const present = new Set(SK.groups.map(([L]) => L));
    const scrub = ["#", ...SK.LETTERS].map((L) => `<button data-act="bloom-az" data-l="${L}" ${present.has(L) ? "" : "disabled"} aria-label="Apps starting with ${L === "#" ? "a number" : L}">${L}</button>`).join("");
    const call = S.phone.call;
    return `<section class="c-bloom${call ? (call.state === "ringing" ? " ringing" : " live") : ""}" aria-label="Start">
      <div class="shape" aria-hidden="true"></div>
      <div class="bl-in">
        <div class="bl-wing left">
          <div class="readout" aria-hidden="true"><span class="k">Pinned</span><b>${pinned.length} apps</b></div>
          <div class="pins" role="group" aria-label="Pinned">${rails.map((r) => `<div class="rail">${r.map((n) => `<button class="app pin" data-app="${E(n)}" aria-label="${E(n)}">${SK.appImg(SK.byName[n], 36)}</button>`).join("")}</div>`).join("")}</div>
          <div class="bl-places">${SK.places(true)}</div>
          <div class="grow"></div>
          <footer class="bl-foot">${SK.me()}<div class="grow"></div>${SK.powerBtn()}</footer>
        </div>
        ${phone()}
        <div class="bl-wing right">
          <div class="lib-h"><div class="seg" role="tablist" aria-label="Library view">
            <button role="tab" data-act="bloom-lib" data-l="cat" aria-selected="${st.lib === "cat"}">Categories</button>
            <button role="tab" data-act="bloom-lib" data-l="az" aria-selected="${st.lib === "az"}">A to Z</button></div>
            <span class="count">${SK.APPS.length} apps</span></div>
          <div class="lib-b">
            <div class="bl-list scroll" role="group" aria-label="All apps">${library()}</div>
            <nav class="scrub" aria-label="Jump to letter">${scrub}</nav>
          </div>
        </div>
      </div>
    </section>`;
  }

  /* ---------- behaviour ---------- */
  const q = (s) => window.SK.host().querySelector(s);
  function markLetter() {
    const list = q(".bl-list"); if (!list) return;
    let cur = null;
    if (st.lib === "az") for (const g of list.querySelectorAll(".grp")) { if (g.offsetTop - 10 <= list.scrollTop) cur = g.dataset.letter; else break; }
    window.SK.host().querySelectorAll(".scrub button").forEach((b) => b.classList.toggle("on", b.dataset.l === cur));
  }
  function jump(L) {
    if (st.lib !== "az") { st.lib = "az"; window.SK.render(); }
    const list = q(".bl-list"), g = list && list.querySelector(`[data-letter="${CSS.escape(L)}"]`);
    if (g) list.scrollTop = g.offsetTop - 2;
    markLetter();
  }

  function after(host) {
    const SK = window.SK, root = host.querySelector(".c-bloom");
    const isl = document.querySelector(".topbar .island"); if (isl) isl.style.visibility = "hidden";
    if (host.classList.contains("anim") && !st.animT) st.animT = setTimeout(() => { host.classList.remove("anim"); st.animT = 0; }, 340);

    root.addEventListener("click", (e) => {
      const b = e.target.closest('[data-act^="bloom-"]'); if (!b) return;
      e.stopPropagation();
      const a = b.dataset.act, L = b.dataset.l;
      if (a === "bloom-ptab") { st.ptab = L; SK.render(); q(".ph-scroll").scrollTop = 0; }
      else if (a === "bloom-lib") { if (st.lib !== L) { st.lib = L; SK.render(); q(".bl-list").scrollTop = 0; markLetter(); } }
      else if (a === "bloom-cat") {
        st.cat = st.cat === L ? null : L; SK.render();
        const list = q(".bl-list"), cap = list.querySelector(`.cap[data-cat="${L}"]`);
        if (st.cat && cap) list.scrollTop = Math.max(0, cap.offsetTop - 4); else list.scrollTop = 0;
      } else if (a === "bloom-az") jump(L);
    });

    /* readout: the capsule above the rails names whatever pinned app is under the pointer or focus */
    const ro = root.querySelector(".readout"), rb = ro.querySelector("b"), pins = root.querySelector(".pins");
    const dflt = rb.textContent;
    const show = (n) => { rb.textContent = n || dflt; ro.classList.toggle("named", !!n); };
    pins.addEventListener("pointerover", (e) => { const b = e.target.closest(".pin"); if (b) show(b.dataset.app); });
    pins.addEventListener("pointerleave", () => { const a = document.activeElement; show(a && a.classList.contains("pin") && pins.contains(a) ? a.dataset.app : ""); });
    root.addEventListener("focusin", (e) => { if (e.target.classList.contains("pin")) show(e.target.dataset.app); });
    root.addEventListener("focusout", (e) => { if (e.target.classList.contains("pin") && !(e.relatedTarget && e.relatedTarget.classList.contains("pin"))) show(""); });
    const a = document.activeElement; if (a && a.classList.contains("pin") && pins.contains(a)) show(a.dataset.app);

    /* A to Z scrubber: scroll spy + drag to scrub */
    const list = root.querySelector(".bl-list"), scrub = root.querySelector(".scrub");
    list.addEventListener("scroll", markLetter, { passive: true });
    let drag = false;
    scrub.addEventListener("pointerdown", (e) => { if (st.lib !== "az") return; drag = true; scrub.setPointerCapture(e.pointerId); });
    scrub.addEventListener("pointermove", (e) => {
      if (!drag) return;
      const r = scrub.getBoundingClientRect(), y = Math.min(r.bottom - 2, Math.max(r.top + 2, e.clientY));
      const b = document.elementFromPoint(r.left + r.width / 2, y); const btn = b && b.closest(".scrub button");
      if (btn && !btn.disabled) jump(btn.dataset.l);
    });
    const stop = () => { drag = false; };
    scrub.addEventListener("pointerup", stop); scrub.addEventListener("pointercancel", stop);
    markLetter();
  }

  function teardown(host) {
    const isl = document.querySelector(".topbar .island"); if (isl) isl.style.visibility = "";
    clearTimeout(st.animT); st.animT = 0;
    if (host) host.classList.remove("anim");
  }

  window.CONCEPTS = window.CONCEPTS || {};
  window.CONCEPTS.bloom = { host: "top", render, after, teardown };
})();
