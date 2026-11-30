/* Start concepts prototype: shared state, four renderers, keyboard model, Command Palette hand-off. */
(() => {
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  const APPS = window.APPS;
  const byName = Object.fromEntries(APPS.map((a) => [a.name, a]));

  /* ---------- icons (authored, one stroke weight) ---------- */
  const P = {
    power: '<path d="M12 3v8"/><path d="M6.4 6.6a8 8 0 1 0 11.2 0"/>',
    lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
    out: '<path d="M14 4h4a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-4"/><path d="M9 8l-4 4 4 4"/><path d="M5 12h10"/>',
    gear: '<circle cx="12" cy="12" r="3"/><path d="M12 2.8v2.4M12 18.8v2.4M4.2 7.5l2.1 1.2M17.7 15.3l2.1 1.2M4.2 16.5l2.1-1.2M17.7 8.7l2.1-1.2"/><circle cx="12" cy="12" r="6.5"/>',
    down: '<path d="M12 4v11"/><path d="M7 10l5 5 5-5"/><path d="M5 20h14"/>',
    doc: '<path d="M7 3h7l5 5v13H7z"/><path d="M14 3v5h5"/><path d="M10 13h6M10 17h6"/>',
    folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    bolt: '<path d="M13 3L6 13h5l-1 8 7-10h-5z"/>',
    phone: '<path d="M5 4h3l2 5-2.5 1.5a11 11 0 0 0 6 6L15 14l5 2v3a2 2 0 0 1-2 2A16 16 0 0 1 3 6a2 2 0 0 1 2-2"/>',
    hang: '<path d="M3 14.5c5-5 13-5 18 0l-2.2 2.6-3.6-1.4v-2.6a12 12 0 0 0-6.4 0v2.6l-3.6 1.4z"/>',
    moon: '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5"/>',
    ring: '<path d="M6 16V11a6 6 0 0 1 12 0v5l2 2H4z"/><path d="M10 21h4"/>',
    mirror: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
    x: '<path d="M6 6l12 12M18 6L6 18"/>',
    send: '<path d="M4 12l16-8-6 16-2-6z"/>',
    restart: '<path d="M4 12a8 8 0 1 0 2.4-5.7"/><path d="M4 4v4h4"/>',
    sleep: '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5"/>',
    grid: '<rect x="4" y="4" width="6" height="6" rx="1.5"/><rect x="14" y="4" width="6" height="6" rx="1.5"/><rect x="4" y="14" width="6" height="6" rx="1.5"/><rect x="14" y="14" width="6" height="6" rx="1.5"/>',
    shield: '<path d="M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z"/>',
    pin: '<path d="M9 4h6l-1 6 3 3H7l3-3z"/><path d="M12 13v7"/>',
    back: '<path d="M15 6l-6 6 6 6"/>',
    win: '<rect x="3" y="3" width="8.2" height="8.2" rx="1.2"/><rect x="12.8" y="3" width="8.2" height="8.2" rx="1.2"/><rect x="3" y="12.8" width="8.2" height="8.2" rx="1.2"/><rect x="12.8" y="12.8" width="8.2" height="8.2" rx="1.2"/>',
  };
  const ic = (k, cls = "i") => `<svg class="${cls}" viewBox="0 0 24 24" aria-hidden="true">${P[k]}</svg>`;

  /* ---------- state ---------- */
  const S = {
    concept: new URLSearchParams(location.search).get("c") || localStorage.getItem("concept") || "lake",
    pinned: ["File Explorer", "Brave", "Microsoft Edge", "Terminal", "Visual Studio Code", "Cursor", "Claude", "ChatGPT", "PF Chat", "Telegram Desktop", "Discord", "Docker Desktop", "Postman", "Steam", "Stremio", "VLC media player", "Word", "Excel"],
    open: false,
    indexPage: 0,
    indexView: "apps",
    standTab: "alerts",
    stdView: "pinned",
    phone: {
      name: "Pixel 8", battery: 64, charging: true, link: "connected", dnd: false, ringing: false, call: null, replying: null, sent: {},
      notifs: [
        { id: 1, app: "WhatsApp", color: "#1fa855", title: "Amma", text: "Did you eat? Call me when you are free", min: 2, reply: true },
        { id: 2, app: "Telegram", color: "#2a9ad8", title: "Rahul", text: "pushing the build tonight? the mesh branch still has the hotspot thing", min: 11, reply: true },
        { id: 3, app: "Messages", color: "#4f7cf0", title: "AX-HDFCBK", text: "Rs 1,240.00 debited from a/c XX4521 on 30-11 to SWIGGY. Not you? Call 1800-202-6161", min: 26, reply: false },
        { id: 4, app: "Gmail", color: "#d94a3d", title: "GitHub", text: "[pctracker] All checks passed on features/mesh", min: 48, reply: false },
        { id: 5, app: "Calendar", color: "#7d5bd6", title: "Standup", text: "10:30 to 10:45, Google Meet", min: 124, reply: false },
      ],
      apps: [["WhatsApp", "#1fa855"], ["Instagram", "#c13584"], ["Spotify", "#1db954"], ["Maps", "#34a853"], ["Camera", "#5f6368"], ["GPay", "#4285f4"], ["Swiggy", "#fc8019"], ["YouTube", "#e62117"], ["Gmail", "#d94a3d"], ["Telegram", "#2a9ad8"], ["Photos", "#f4b400"], ["Uber", "#222222"]],
    },
  };
  const letterOf = (n) => (/[a-z]/i.test(n[0]) ? n[0].toUpperCase() : "#");
  const groups = (() => { const g = {}; APPS.forEach((a) => (g[letterOf(a.name)] ||= []).push(a)); return Object.entries(g).sort(([a], [b]) => a.localeCompare(b)); })();
  const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("");
  const tabColor = (i) => `hsl(${248 - i * 6.2} 62% ${70 + (i % 2) * 4}%)`;
  const ago = (m) => (m < 1 ? "now" : m < 60 ? `${m} min` : `${Math.round(m / 60)} h`);

  /* ---------- shared fragments ---------- */
  const appImg = (a, size) => `<img src="${esc(a.icon)}" width="${size}" height="${size}" alt="">`;
  const tile = (n, cls = "tile") => { const a = byName[n]; return a ? `<button class="app ${cls}" data-app="${esc(n)}">${appImg(a, 48)}<span>${esc(n)}</span></button>` : ""; };
  const row = (a, cls) => `<button class="app ${cls}" data-app="${esc(a.name)}">${appImg(a, 24)}<span>${esc(a.name)}</span></button>`;
  const places = (labels = true) => [["gear", "Settings"], ["folder", "File Explorer"], ["down", "Downloads"], ["doc", "Documents"]]
    .map(([k, n]) => `<button class="${labels ? "" : "ic"}" data-place="${n}" title="${n}" aria-label="${n}">${ic(k)}${labels ? `<span>${n}</span>` : ""}</button>`).join("");
  const me = () => `<button class="me" data-act="account" aria-haspopup="menu"><i>S</i><span>Shiva</span></button>`;
  const powerBtn = () => `<button class="ic" data-act="power" aria-haspopup="menu" title="Power" aria-label="Power">${ic("power")}</button>`;

  function phCall() {
    const c = S.phone.call; if (!c) return "";
    if (c.state === "ringing") return `<div class="ph-call" role="alert"><div class="who"><b>${esc(c.name)}</b><span>Incoming call</span></div>
      <button class="rej" data-act="reject" aria-label="Decline">${ic("hang")}</button><button class="ans" data-act="answer" aria-label="Answer">${ic("phone")}</button></div>`;
    return `<div class="ph-call"><div class="who"><b>${esc(c.name)}</b><span>On call, <span data-calltime>0:00</span></span></div>
      <button class="end" data-act="end" aria-label="End call">${ic("hang")}</button></div>`;
  }
  function phActs() {
    const p = S.phone;
    return `<div class="ph-acts">
      <button data-act="dnd" aria-pressed="${p.dnd}">${ic("moon")}<span>Do not disturb</span></button>
      <button data-act="ring" aria-pressed="${p.ringing}">${ic("ring")}<span>${p.ringing ? "Stop ringing" : "Ring phone"}</span></button>
      <button data-act="mirror">${ic("mirror")}<span>Mirror</span></button></div>`;
  }
  function phNotif(n) {
    const p = S.phone, sent = p.sent[n.id];
    const acts = n.reply && !sent && p.replying !== n.id ? `<div class="acts"><button data-act="reply" data-id="${n.id}">Reply</button><button data-act="open-notif" data-id="${n.id}">Open on phone</button></div>`
      : !n.reply ? `<div class="acts"><button data-act="open-notif" data-id="${n.id}">Open on phone</button></div>` : "";
    const box = p.replying === n.id ? `<form class="replybox" data-id="${n.id}"><input aria-label="Reply to ${esc(n.title)}" placeholder="Reply to ${esc(n.title)}" maxlength="500"><button type="submit">Send</button></form>` : "";
    return `<article class="ph-notif" data-n="${n.id}"><div class="mono" style="background:${n.color}">${esc(n.app[0])}</div>
      <div class="meta"><span>${esc(n.app)}</span><span>${ago(n.min)}</span></div>
      <button class="x" data-act="dismiss" data-id="${n.id}" aria-label="Dismiss">${ic("x")}</button>
      <b>${esc(n.title)}</b><p>${esc(n.text)}</p>${sent ? `<div class="sent">Sent: ${esc(sent)}</div>` : ""}${acts}${box}</article>`;
  }
  const phNotifs = () => S.phone.notifs.length ? S.phone.notifs.map(phNotif).join("") : `<div class="ph-empty">No phone notifications.</div>`;
  const phApps = () => `<div class="ph-apps">${S.phone.apps.map(([n, c]) => `<button data-act="phone-app" data-name="${n}"><div class="mono" style="background:${c}">${n[0]}</div><span>${n}</span></button>`).join("")}</div>`;
  const bat = () => `${S.phone.charging ? ic("bolt") : ""}${S.phone.battery}%`;
  const linkWord = () => ({ connected: "Connected", reconnecting: "Reconnecting", offline: "Last seen 12 min ago" }[S.phone.link]);

  /* ---------- A. Waterline ---------- */
  function renderLake() {
    const deep = groups.map(([L, as]) => `<h3>${L}</h3>${as.map((a) => row(a, "row")).join("")}`).join("");
    const link = S.phone.link;
    const dash = link === "reconnecting" ? 'stroke-dasharray="5 5"' : "";
    const half = link === "offline" ? 'y1="5" y2="5" opacity=".45"' : 'y1="5" y2="5"';
    return `<section class="c-lake${S.phone.call ? " phone-lead" : ""}" aria-label="Start">
      <div class="well">
        <div class="surface" role="group" aria-label="Pinned">${S.pinned.map((n) => tile(n)).join("")}</div>
        <div class="ridge" aria-hidden="true">
          <svg viewBox="0 0 600 34" preserveAspectRatio="none"><defs>
            <linearGradient id="rg" x1="0" x2="1"><stop offset="0" stop-color="#6d7cff" stop-opacity="0"/><stop offset=".35" stop-color="#c9d2ff"/><stop offset=".6" stop-color="#ffffff"/><stop offset="1" stop-color="#7f8fff" stop-opacity=".15"/></linearGradient>
            <filter id="gl" x="-5%" y="-200%" width="110%" height="500%"><feGaussianBlur stdDeviation="3"/></filter></defs>
            <path d="M0 30 C 150 30 230 26 330 14 S 470 2 600 4" stroke="url(#rg)" stroke-width="5" fill="none" filter="url(#gl)" opacity=".45"/>
            <path d="M0 30 C 150 30 230 26 330 14 S 470 2 600 4" stroke="url(#rg)" stroke-width="1.2" fill="none"/></svg>
          <span class="label">All apps, ${APPS.length}</span></div>
        <div class="deep scroll" role="group" aria-label="All apps" style="display:grid;grid-template-columns:repeat(3,1fr);align-content:start;gap:0 6px">${deep.replace(/<h3>/g, '<h3 style="grid-column:1/-1">')}</div>
      </div>
      <aside class="shore" aria-label="Phone">
        <header>${ic("phone")}<b>${esc(S.phone.name)}</b><span class="bat">${bat()}</span></header>
        <div class="link"><svg viewBox="0 0 70 10" aria-hidden="true"><line x1="0" x2="70" ${half} stroke="${link === "offline" ? "#8f9bd6" : "#a9b8ff"}" stroke-width="${link === "connected" ? 2 : 1.5}" ${dash}/></svg>${linkWord()}</div>
        ${phCall()}${phActs()}
        <div class="notifs scroll" style="${link === "offline" ? "opacity:.5" : ""}"><div class="hd"><span>Notifications</span>${S.phone.notifs.length ? '<button data-act="clear">Clear all</button>' : ""}</div>${phNotifs()}
          <div class="hd" style="margin-top:8px"><span>Phone apps</span><span class="synthetic">sample data</span></div>${phApps()}</div>
      </aside>
      <footer class="foot">${me()}<div class="grow"></div>${places(false)}<span style="width:10px"></span>${powerBtn()}</footer>
    </section>`;
  }
  function afterLake(root) {
    const deep = $(".deep", root), lake = $(".c-lake", root), shore = $(".shore", root);
    const sink = () => {
      const h = deep.clientHeight, st = deep.scrollTop;
      $$(".row", deep).forEach((r) => {
        const rel = Math.min(1, Math.max(0, (r.offsetTop - deep.offsetTop - st) / h));
        r.style.opacity = (1 - 0.5 * rel).toFixed(2);
        r.style.filter = `saturate(${(1 - 0.75 * rel).toFixed(2)})`;
      });
    };
    deep.addEventListener("scroll", sink, { passive: true }); sink();
    shore.addEventListener("pointerenter", () => lake.classList.add("phone-lead"));
    shore.addEventListener("pointerleave", () => { if (!S.phone.call && !shore.contains(document.activeElement)) lake.classList.remove("phone-lead"); });
    $(".well", root).addEventListener("pointerenter", () => { if (!S.phone.call) lake.classList.remove("phone-lead"); });
  }

  /* ---------- B. Thumb index ---------- */
  const PAGE_CAP = 62;
  const pages = (() => {
    const out = []; let cur = [], used = 0;
    for (const [L, as] of groups) {
      const need = as.length + 1.6;
      if (used + need > PAGE_CAP && cur.length) { out.push(cur); cur = []; used = 0; }
      cur.push([L, as]); used += need;
    }
    if (cur.length) out.push(cur);
    return out;
  })();
  const pageOfLetter = (L) => pages.findIndex((pg) => pg.some(([l]) => l === L));
  function renderIndex() {
    const view = S.indexView, pg = pages[S.indexPage] || pages[0];
    const range = `${pg[0][0]} to ${pg[pg.length - 1][0]}`;
    const right = view === "apps"
      ? `<h2>All apps<small>${range}, page ${S.indexPage + 1} of ${pages.length}. Scroll or Page Down turns the page.</small></h2>
         <div class="idx" style="column-fill:auto;height:100%">${pg.map(([L, as]) => `<h3 style="--tab:${tabColor(Math.max(0, LETTERS.indexOf(L)))}" id="ix-${L}">${L}</h3>${as.map((a) => row(a, "ent")).join("")}`).join("")}</div>`
      : `<h2>${esc(S.phone.name)}<small>${linkWord()}</small></h2>
         <div class="phonepage"><div class="col scroll" style="${S.phone.link === "offline" ? "opacity:.5" : ""}">${phCall()}<div class="sub">Notifications ${S.phone.notifs.length ? '<button data-act="clear" style="float:right;font-weight:400;color:#cfcbbf">Clear all</button>' : ""}</div>${phNotifs()}</div>
         <div class="col"><div class="stat"><b>${S.phone.battery}%</b><span>${S.phone.charging ? "Charging" : "On battery"}</span></div>${phActs()}<div class="sub">Phone apps <span class="synthetic" style="float:right">sample data</span></div>${phApps()}</div></div>`;
    const present = new Set(groups.map(([L]) => L));
    const tabs = LETTERS.map((L, i) => `<button class="tab${present.has(L) ? "" : " empty"}${view === "apps" && pages[S.indexPage].some(([l]) => l === L) ? " on" : ""}" style="--tab:${tabColor(i)}" data-act="tab" data-l="${L}" ${present.has(L) ? "" : "disabled"} aria-label="Apps starting with ${L}">${L}</button>`).join("");
    return `<section class="c-index" aria-label="Start" style="position:relative">
      <div class="page left"><h2>Favourites<small>Right-click any app for Run as administrator</small></h2>
        <div class="favs">${S.pinned.map((n) => { const a = byName[n]; return a ? `<button class="app fav" data-app="${esc(n)}">${appImg(a, 28)}<span>${esc(n)}</span></button>` : ""; }).join("")}</div>
        <div class="places">${places(true)}</div>
        <div class="acct">${me()}<button class="ic" data-act="lock" title="Lock" aria-label="Lock">${ic("lock")}</button>${powerBtn()}</div></div>
      <div class="page right" style="position:relative">${right}</div>
      <nav class="tabs" aria-label="Index">${tabs}<button class="tab phone${view === "phone" ? " on" : ""}" data-act="tab-phone">Phone${S.phone.call ? " (call)" : ""}</button></nav>
      <div class="peek" aria-hidden="true"></div>
    </section>`;
  }
  function afterIndex(root) {
    const peek = $(".peek", root);
    $$(".tab[data-l]", root).forEach((t) => {
      t.addEventListener("pointerenter", () => { if (t.disabled) return; peek.textContent = t.dataset.l; peek.style.setProperty("--tab", t.style.getPropertyValue("--tab")); peek.classList.add("on"); });
      t.addEventListener("pointerleave", () => peek.classList.remove("on"));
    });
    let lock = 0;
    $(".right", root).addEventListener("wheel", (e) => {
      if (S.indexView !== "apps" || Date.now() - lock < 260) return;
      const d = Math.sign(e.deltaY); const n = Math.min(pages.length - 1, Math.max(0, S.indexPage + d));
      if (n !== S.indexPage) { lock = Date.now(); S.indexPage = n; render(); }
    }, { passive: true });
  }

  /* ---------- C. The stand ---------- */
  const COL_ROWS = 9;
  function renderStand() {
    const cols = [];
    for (const [L, as] of groups) for (let i = 0; i < as.length; i += COL_ROWS) cols.push(`<div class="col" ${i === 0 ? `id="sc-${L}"` : ""}>${i === 0 ? `<h3>${L}</h3>` : '<h3 aria-hidden="true">&nbsp;</h3>'}${as.slice(i, i + COL_ROWS).map((a) => row(a, "ent")).join("")}</div>`);
    const present = new Set(groups.map(([L]) => L));
    const now = new Date();
    const t = S.standTab;
    return `<section class="c-stand" aria-label="Start">
      <div class="phone" aria-label="Phone"><div class="screen">
        <div class="sbar"><span>${esc(S.phone.name)}</span><span>${S.phone.link === "connected" ? "" : linkWord() + " "}${bat()}</span></div>
        <div class="clock" data-clock>${now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false })}</div>
        <div class="date">${now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</div>
        ${phCall()}
        <div class="phtabs" role="tablist"><button role="tab" aria-selected="${t === "alerts"}" data-act="stand-tab" data-t="alerts">Alerts</button><button role="tab" aria-selected="${t === "apps"}" data-act="stand-tab" data-t="apps">Apps</button><button role="tab" aria-selected="${t === "controls"}" data-act="stand-tab" data-t="controls">Controls</button></div>
        <div class="stack scroll" style="${S.phone.link === "offline" ? "opacity:.5" : ""}">${t === "alerts" ? phNotifs() + (S.phone.notifs.length ? '<button data-act="clear" style="font-size:12px;color:#d3d7ea;padding:4px">Clear all</button>' : "") : t === "apps" ? phApps() + '<span class="synthetic">sample data</span>' : phActs()}</div>
      </div></div>
      <div class="desk">
        <div class="shelf" role="group" aria-label="Pinned">${S.pinned.map((n) => tile(n)).join("")}</div>
        <div class="drawer"><nav class="alpha" aria-label="Jump to letter">${LETTERS.map((L) => `<button data-act="jump" data-l="${L}" ${present.has(L) ? "" : "disabled"}>${L}</button>`).join("")}</nav>
          <div class="cols" role="group" aria-label="All apps">${cols.join("")}</div></div>
      </div>
      <footer class="foot">${me()}<div class="grow"></div>${places(false)}<span style="width:10px"></span>${powerBtn()}</footer>
    </section>`;
  }
  function afterStand(root) {
    const cols = $(".cols", root);
    cols.addEventListener("wheel", (e) => { if (Math.abs(e.deltaY) > Math.abs(e.deltaX)) { cols.scrollLeft += e.deltaY; e.preventDefault(); } }, { passive: false });
  }

  /* ---------- D. Standard ---------- */
  function renderStd() {
    const v = S.stdView;
    let body;
    if (v === "pinned") body = `<div class="hd"><b>Pinned</b><button data-act="std" data-v="all">All apps</button></div><div class="grid">${S.pinned.map((n) => tile(n)).join("")}</div>
        <div class="hd" style="margin-top:18px"><b>${esc(S.phone.name)}, ${S.phone.battery}%${S.phone.charging ? ", charging" : ""}</b><button data-act="std" data-v="phone">Open phone</button></div>
        <div style="display:flex;flex-direction:column;gap:6px">${phCall()}${S.phone.notifs.slice(0, 1).map(phNotif).join("") || '<div class="ph-empty">No phone notifications.</div>'}</div>
        <div class="places">${places(true)}</div>`;
    else if (v === "all") body = `<div class="hd"><b>All apps</b><button data-act="std" data-v="pinned">Back</button></div><div class="list scroll">${groups.map(([L, as]) => `<h3>${L}</h3>${as.map((a) => row(a, "ent")).join("")}`).join("")}</div>`;
    else body = `<div class="hd"><b>${esc(S.phone.name)}, ${bat()}</b><button data-act="std" data-v="pinned">Back</button></div><div class="phonebox scroll">${phCall()}${phActs()}${phNotifs()}<b style="font-size:13px;margin-top:6px">Phone apps <span class="synthetic">sample data</span></b>${phApps()}</div>`;
    return `<section class="c-std" aria-label="Start"><div class="body">${body}</div><footer class="foot">${me()}<div class="grow"></div>${powerBtn()}</footer></section>`;
  }

  /* ---------- render + host ---------- */
  const R = { lake: [renderLake, afterLake], index: [renderIndex, afterIndex], stand: [renderStand, afterStand], std: [renderStd, null] };
  for (const [k, v] of Object.entries(window.CONCEPTS || {})) R[k] = [v.render, v.after || null, v.host || "", v.teardown || null];
  const segIds = $$(".proto .seg button").map((b) => b.dataset.c);
  if (!segIds.includes(S.concept)) S.concept = segIds[0];
  const host = $("#start");
  let lastConcept = null;
  function render(keepFocus = true) {
    if (!S.open) { window.SK_afterRender?.(); return; }
    const f = keepFocus && document.activeElement && host.contains(document.activeElement) ? focusKey(document.activeElement) : null;
    const scrolls = $$(".scroll, .cols", host).map((e) => e.scrollTop + "," + e.scrollLeft);
    if (lastConcept && lastConcept !== S.concept) R[lastConcept][3]?.(host);
    lastConcept = S.concept;
    host.className = ["open", host.classList.contains("anim") ? "anim" : "", R[S.concept][2] || ""].filter(Boolean).join(" ");
    host.innerHTML = R[S.concept][0]();
    R[S.concept][1]?.(host);
    $$(".scroll, .cols", host).forEach((e, i) => { if (scrolls[i]) { const [t, l] = scrolls[i].split(","); e.scrollTop = +t; e.scrollLeft = +l; } });
    if (f) { const el = $(f, host); el?.focus({ preventScroll: true }); }
    const inp = $(".replybox input", host); if (inp) inp.focus();
    $$(".proto .seg button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.c === S.concept));
    $(".dock .start").setAttribute("aria-expanded", S.open);
    window.SK_afterRender?.();
  }
  const focusKey = (el) => el.dataset.app ? `[data-app="${CSS.escape(el.dataset.app)}"]` : el.dataset.act ? `[data-act="${el.dataset.act}"]${el.dataset.id ? `[data-id="${el.dataset.id}"]` : ""}${el.dataset.l ? `[data-l="${el.dataset.l}"]` : ""}` : null;

  function openStart(viaPointer) {
    if (S.open) return;
    S.open = true; host.className = "open" + (viaPointer ? " anim" : "");
    render(false);
    const first = $(".app", host); first?.focus({ preventScroll: true });
  }
  function closeStart() { if (lastConcept) R[lastConcept][3]?.(host); lastConcept = null; S.open = false; host.className = ""; closeMenu(); $(".dock .start").setAttribute("aria-expanded", "false"); }
  const toggleStart = (p) => (S.open ? closeStart() : openStart(p));

  /* ---------- kit for plug-in concepts (window.CONCEPTS) ---------- */
  const CAT_RULES = [
    ["AI", /^(Claude|ChatGPT)$/],
    ["Code", /Visual Studio|Cursor|Terminal|PowerShell|Command Prompt|Docker|Postman|Node\.js|Python|IDLE|WSL|MongoDB|Command Palette|Wintoys/],
    ["Chat", /Telegram|Discord|PF Chat|Phone Link|Outlook/],
    ["Web", /Brave|Edge|Google Drive|Cloudflare|Tailscale|Free Download|Microsoft Store/],
    ["Media", /VLC|Stremio|Moviesflix|Photos|Camera|Media Player|Steam|Game Bar|Clock|Live captions/],
    ["Office", /Word|Excel|PowerPoint|OneNote|Notepad|Sticky|Paint|Calculator|Power Automate|Office|7-Zip|File Explorer|Character Map/],
  ];
  const category = (n) => (CAT_RULES.find(([, r]) => r.test(n)) || ["System"])[0];
  window.SK = { S, APPS, byName, groups, LETTERS, ic, esc, appImg, tile, row, places, me, powerBtn, phCall, phActs, phNotif, phNotifs, phApps, bat, linkWord, ago,
    category, CATS: ["AI", "Code", "Chat", "Web", "Media", "Office", "System"], render: (k) => render(k !== false), act: (a, el) => act(a, el, null), launch: (n, a) => launch(n, a), closeStart: () => closeStart(), toast: (m) => toast(m), host: () => host };

  /* ---------- toast ---------- */
  let tt; const toast = (m) => { const t = $(".toast"); t.textContent = m; t.hidden = false; clearTimeout(tt); tt = setTimeout(() => (t.hidden = true), 1800); };
  const launch = (n, admin) => { closeStart(); closePal(); toast(admin ? `Opening ${n} as administrator (UAC prompt)` : `Opening ${n}`); };

  /* ---------- menus ---------- */
  let menu = null;
  function openMenu(x, y, items, opener) {
    closeMenu();
    menu = document.createElement("div"); menu.className = "ctx"; menu.setAttribute("role", "menu");
    menu.innerHTML = items.map((it) => it === "-" ? "<hr>" : `<button role="menuitem" data-i="${it.id}">${ic(it.icon)}${esc(it.label)}${it.kbd ? `<kbd>${it.kbd}</kbd>` : ""}</button>`).join("");
    document.body.append(menu);
    const r = menu.getBoundingClientRect();
    menu.style.left = Math.min(x, innerWidth - r.width - 8) + "px"; menu.style.top = Math.min(y, innerHeight - r.height - 8) + "px";
    menu._items = items; menu._opener = opener;
    menu.querySelector("button").focus();
  }
  function closeMenu() { if (menu) { const o = menu._opener; menu.remove(); menu = null; o?.focus?.({ preventScroll: true }); } }
  function appMenu(el, x, y) {
    const n = el.dataset.app, pinned = S.pinned.includes(n);
    openMenu(x, y, [
      { id: "open", icon: "grid", label: "Open", kbd: "Enter", run: () => launch(n) },
      { id: "admin", icon: "shield", label: "Run as administrator", kbd: "Ctrl+Shift+Enter", run: () => launch(n, true) },
      { id: "loc", icon: "folder", label: "Open file location", run: () => { closeStart(); toast(`Showing ${n} in File Explorer`); } },
      "-",
      { id: "pin", icon: "pin", label: pinned ? "Unpin from Start" : "Pin to Start", run: () => { S.pinned = pinned ? S.pinned.filter((p) => p !== n) : [...S.pinned, n]; render(); toast(pinned ? `Unpinned ${n}` : `Pinned ${n}`); } },
    ], el);
  }
  document.addEventListener("click", (e) => {
    if (menu && menu.contains(e.target)) { const b = e.target.closest("button[data-i]"); if (b) { const it = menu._items.find((i) => i.id === b.dataset.i); closeMenu(); it.run(); } return; }
    if (menu) closeMenu();
  }, true);

  /* ---------- actions ---------- */
  let callTimer = null;
  function act(a, el, ev) {
    const p = S.phone, id = +el.dataset.id;
    switch (a) {
      case "account": { const r = el.getBoundingClientRect(); openMenu(r.left, r.top - 130, [
        { id: "lock", icon: "lock", label: "Lock", kbd: "Win+L", run: () => { closeStart(); toast("Locked"); } },
        { id: "out", icon: "out", label: "Sign out", run: () => { closeStart(); toast("Signing out"); } },
        { id: "acct", icon: "gear", label: "Account settings", run: () => { closeStart(); toast("Opening Settings, Accounts"); } }], el); break; }
      case "power": { const r = el.getBoundingClientRect(); openMenu(r.left - 150, r.top - 130, [
        { id: "sleep", icon: "sleep", label: "Sleep", run: () => { closeStart(); toast("Sleeping"); } },
        { id: "restart", icon: "restart", label: "Restart", run: () => { closeStart(); toast("Restarting"); } },
        { id: "off", icon: "power", label: "Shut down", run: () => { closeStart(); toast("Shutting down"); } }], el); break; }
      case "lock": closeStart(); toast("Locked"); break;
      case "dnd": p.dnd = !p.dnd; render(); toast(p.dnd ? "Phone: Do not disturb on" : "Phone: Do not disturb off"); break;
      case "ring": p.ringing = !p.ringing; render(); toast(p.ringing ? "Ringing your phone" : "Stopped ringing"); break;
      case "mirror": if (window.PhoneOverlay) { closeStart(); window.PhoneOverlay.open("mirror"); } else { closeStart(); toast("Opening the phone mirror"); } break;
      case "dismiss": p.notifs = p.notifs.filter((n) => n.id !== id); render(); break;
      case "clear": p.notifs = []; render(); break;
      case "reply": p.replying = id; render(); break;
      case "open-notif": closeStart(); toast("Opened on the phone"); break;
      case "phone-app": closeStart(); toast(`Opening ${el.dataset.name} on the phone`); break;
      case "answer": p.call.state = "active"; p.call.t0 = Date.now(); render(); tickCall(); break;
      case "reject": p.call = null; render(); toast("Call declined"); break;
      case "end": p.call = null; clearInterval(callTimer); render(); toast("Call ended"); break;
      case "tab": S.indexView = "apps"; S.indexPage = pageOfLetter(el.dataset.l); render(); { const h = $("#ix-" + el.dataset.l, host); if (h) { h.animate([{ opacity: 0.2 }, { opacity: 1 }], { duration: 300 }); } } break;
      case "tab-phone": S.indexView = "phone"; render(); break;
      case "stand-tab": S.standTab = el.dataset.t; render(); break;
      case "jump": { const c = $("#sc-" + el.dataset.l, host); const cols = $(".cols", host); if (c) cols.scrollLeft = c.offsetLeft - 10; $$(".alpha button", host).forEach((b) => b.classList.toggle("on", b === el)); break; }
      case "std": S.stdView = el.dataset.v; render(false); $(".app, .body button", host)?.focus(); break;
    }
  }
  function tickCall() { clearInterval(callTimer); callTimer = setInterval(() => { const c = S.phone.call; const e = $("[data-calltime]", host); if (!c || !e) return; const s = Math.floor((Date.now() - c.t0) / 1000); e.textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`; }, 500); }

  host.addEventListener("click", (e) => {
    const app = e.target.closest(".app"); if (app) return launch(app.dataset.app);
    const pl = e.target.closest("[data-place]"); if (pl) { closeStart(); return toast(`Opening ${pl.dataset.place}`); }
    const b = e.target.closest("[data-act]"); if (b) { e.stopPropagation(); act(b.dataset.act, b, e); }
  });
  host.addEventListener("contextmenu", (e) => { const app = e.target.closest(".app"); if (app) { e.preventDefault(); appMenu(app, e.clientX, e.clientY); } });
  host.addEventListener("submit", (e) => {
    e.preventDefault(); const f = e.target, v = f.querySelector("input").value.trim(); if (!v) return;
    S.phone.sent[+f.dataset.id] = v; S.phone.replying = null; render(); toast("Reply sent from your phone");
  });
  document.addEventListener("pointerdown", (e) => {
    if (!S.open || host.contains(e.target) || e.target.closest(".dock .start") || e.target.closest(".ctx") || e.target.closest(".proto")) return;
    closeStart();
  });

  /* ---------- keyboard model ---------- */
  function geoMove(dir) {
    const cur = document.activeElement;
    const els = $$(".app, [data-act], [data-place], .tab", host).filter((e) => e.offsetParent && !e.disabled);
    if (!host.contains(cur)) return els[0]?.focus();
    const c = cur.getBoundingClientRect(), cx = c.left + c.width / 2, cy = c.top + c.height / 2;
    let best = null, bs = Infinity;
    for (const e of els) {
      if (e === cur) continue;
      const r = e.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2, dx = x - cx, dy = y - cy;
      let ok, s;
      if (dir === "down") { ok = dy > 4; s = dy + Math.abs(dx) * 2.2; }
      if (dir === "up") { ok = dy < -4; s = -dy + Math.abs(dx) * 2.2; }
      if (dir === "right") { ok = dx > 4; s = dx + Math.abs(dy) * 3; }
      if (dir === "left") { ok = dx < -4; s = -dx + Math.abs(dy) * 3; }
      if (ok && s < bs) { bs = s; best = e; }
    }
    if (best) { best.focus({ preventScroll: true }); best.scrollIntoView({ block: "nearest", inline: "nearest" }); }
  }
  let metaAlone = false;
  document.addEventListener("keydown", (e) => {
    if (e.key === "Meta") { metaAlone = true; return; }
    if (e.metaKey) metaAlone = false;
    if (pal.open) return palKey(e);
    if (menu) {
      if (e.key === "Escape") { e.preventDefault(); closeMenu(); }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); const bs = $$("button", menu), i = bs.indexOf(document.activeElement); bs[(i + (e.key === "ArrowDown" ? 1 : -1) + bs.length) % bs.length].focus(); }
      return;
    }
    if (!S.open) return;
    const inInput = e.target.matches("input");
    if (e.key === "Escape") { e.preventDefault(); if (S.phone.replying) { S.phone.replying = null; render(); } else closeStart(); return; }
    if (inInput) return;
    const a = document.activeElement;
    if (a?.classList.contains("app") && e.key === "Enter" && e.ctrlKey && e.shiftKey) { e.preventDefault(); return launch(a.dataset.app, true); }
    if (a?.classList.contains("app") && (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey))) { e.preventDefault(); const r = a.getBoundingClientRect(); return appMenu(a, r.left + 20, r.bottom - 6); }
    const dirs = { ArrowDown: "down", ArrowUp: "up", ArrowLeft: "left", ArrowRight: "right" };
    if (dirs[e.key]) { e.preventDefault(); return geoMove(dirs[e.key]); }
    if (S.concept === "index" && S.indexView === "apps" && (e.key === "PageDown" || e.key === "PageUp")) { e.preventDefault(); S.indexPage = Math.min(pages.length - 1, Math.max(0, S.indexPage + (e.key === "PageDown" ? 1 : -1))); render(false); $(".right .app", host)?.focus(); return; }
    if (e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey && e.key !== " ") { e.preventDefault(); openPal(e.key); }
  });
  document.addEventListener("keyup", (e) => { if (e.key === "Meta" && metaAlone) { metaAlone = false; e.preventDefault(); if (pal.open) closePal(); toggleStart(false); } });

  /* ---------- Command Palette hand-off (mock of PowerToys Command Palette) ---------- */
  const pal = { open: false, sel: 0, items: [] };
  function openPal(ch) {
    closeStart(); pal.open = true;
    const el = $(".cmdpal"); el.hidden = false;
    const inp = $("input", el); inp.value = ch; inp.focus(); palFilter();
  }
  function closePal() { pal.open = false; $(".cmdpal").hidden = true; }
  function palFilter() {
    const q = $(".cmdpal input").value.trim().toLowerCase();
    const sc = (n) => { const l = n.toLowerCase(); return l.startsWith(q) ? 0 : l.split(/\s+/).some((w) => w.startsWith(q)) ? 1 : l.includes(q) ? 2 : 9; };
    pal.items = q ? APPS.map((a) => [sc(a.name), a]).filter(([s]) => s < 9).sort((x, y) => x[0] - y[0] || x[1].name.localeCompare(y[1].name)).slice(0, 8).map(([, a]) => a) : [];
    pal.sel = 0; palDraw();
  }
  function palDraw() {
    $(".cmdpal ul").innerHTML = pal.items.length ? pal.items.map((a, i) => `<li class="${i === pal.sel ? "sel" : ""}" data-n="${esc(a.name)}">${appImg(a, 24)}${esc(a.name)}<span>Application</span></li>`).join("") : `<li>No apps match. Command Palette would also search files, settings and the web.</li>`;
  }
  function palKey(e) {
    if (e.key === "Escape") { e.preventDefault(); closePal(); return; }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); pal.sel = (pal.sel + (e.key === "ArrowDown" ? 1 : -1) + pal.items.length) % Math.max(1, pal.items.length); palDraw(); return; }
    if (e.key === "Enter" && pal.items[pal.sel]) { e.preventDefault(); launch(pal.items[pal.sel].name, e.ctrlKey && e.shiftKey); }
  }
  $(".cmdpal input").addEventListener("input", palFilter);
  $(".cmdpal ul").addEventListener("click", (e) => { const li = e.target.closest("li[data-n]"); if (li) launch(li.dataset.n); });
  document.addEventListener("pointerdown", (e) => { if (pal.open && !e.target.closest(".cmdpal")) closePal(); });

  /* ---------- dock, clock, prototype controls ---------- */
  $(".dock .start").addEventListener("click", () => toggleStart(true));
  const clock = () => { const d = new Date(); $(".topbar .island").textContent = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false }); const c = $("[data-clock]", host); if (c) c.textContent = $(".topbar .island").textContent; };
  clock(); setInterval(clock, 10000);
  $$(".proto .seg button").forEach((b) => b.addEventListener("click", () => { S.concept = b.dataset.c; localStorage.setItem("concept", S.concept); if (!S.open) openStart(true); else render(false); }));
  $("#sim-call").addEventListener("click", () => { S.phone.call = { name: "Amma", state: "ringing" }; if (!S.open) openStart(true); else render(); if (S.concept === "index") { S.indexView = "phone"; render(); } if (S.concept === "std") { S.stdView = "phone"; render(); } });
  $("#sim-link").addEventListener("click", (e) => { const o = ["connected", "reconnecting", "offline"]; S.phone.link = o[(o.indexOf(S.phone.link) + 1) % 3]; e.target.textContent = `Phone link: ${S.phone.link}`; if (S.open) render(); });
  $("#sim-reset").addEventListener("click", () => location.reload());
  $("#help-btn").addEventListener("click", (e) => { const h = $(".proto .help"); h.hidden = !h.hidden; e.target.setAttribute("aria-expanded", !h.hidden); });
  openStart(true);
})();
