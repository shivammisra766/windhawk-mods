// Liquid phone drag test (headless Edge over CDP). Usage: node tools/dragtest2.mjs <outdir>
// Flows: drag out to mid screen, drag out into the island zone (hang), pull down from hung, drag floating back into
// the island, cancel back into Start, all five concepts drag out, review hooks, reduced motion.
import { spawn } from "node:child_process";
import { writeFileSync, mkdtempSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
const OUT = process.argv[2] || "D:/Computer_Science/projects/windhawk-mods/holo-start/design/.impeccable/review/v2/drag2";
mkdirSync(OUT, { recursive: true });
const port = 9346;
const prof = mkdtempSync(join(tmpdir(), "drag2-"));
const edge = spawn("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", ["--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${prof}`, "--window-size=1536,864", "about:blank"], { stdio: "ignore" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let tabs; for (let i = 0; i < 40; i++) { try { tabs = await (await fetch(`http://127.0.0.1:${port}/json`)).json(); if (tabs.length) break; } catch {} await sleep(250); }
const ws = new WebSocket(tabs.find((t) => t.type === "page").webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0; const pend = {}; const logs = [];
ws.onmessage = (m) => { const d = JSON.parse(m.data); if (d.id && pend[d.id]) { pend[d.id](d); delete pend[d.id]; } if (d.method === "Runtime.exceptionThrown") logs.push("EXC " + (d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text)); };
const T0 = Date.now();
const send = (method, params = {}) => new Promise((r) => { const i = ++id; const to = setTimeout(() => { logs.push("TIMEOUT " + method); delete pend[i]; r({}); }, 15000); pend[i] = (d) => { clearTimeout(to); r(d); }; ws.send(JSON.stringify({ id: i, method, params })); });
const ev = async (expr) => { const r = await send("Runtime.evaluate", { expression: expr, returnByValue: true }); if (r.result?.exceptionDetails) logs.push("EVAL " + expr.slice(0, 60) + " " + r.result.exceptionDetails.exception?.description); return r.result?.result?.value; };
const mouse = (type, x, y, buttons = 0) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons, clickCount: 1 });
const shot = async (name) => { const t = Date.now(); const r = await send("Page.captureScreenshot", { format: "png" }); console.log(((Date.now() - T0) / 1000).toFixed(1) + "s", name, (Date.now() - t) + "ms"); if (!r.result) return; writeFileSync(join(OUT, name + ".png"), Buffer.from(r.result.data, "base64")); };
const results = [];
const check = (name, ok, info = "") => { console.log(`${ok ? "PASS" : "FAIL"} ${name} ${info}`); results.push(`${ok ? "PASS" : "FAIL"} ${name}${info ? "  " + info : ""}`); };
await send("Runtime.enable"); await send("Page.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1536, height: 864, deviceScaleFactor: 1, mobile: false });
const SRC = ".c-bloom .phone, .o-phone, .o-sat, .phonepos .face, .hz-mini, .hz-full, .cst-moon, .cst-phone";
const nav = async (q) => { await send("Page.navigate", { url: `file:///D:/Computer_Science/projects/windhawk-mods/holo-start/design/futures.html?${q}` }); await sleep(1500); };
const grabPoint = () => ev(`(()=>{const s=[...document.querySelectorAll(${JSON.stringify(SRC)})].find(e=>e.offsetParent||e.getClientRects().length);if(!s)return null;const r=s.getBoundingClientRect();
    const ok=(x,y)=>{const t=document.elementFromPoint(x,y);if(!t||!s.contains(t))return false;const ctl=t.closest("button, input, form, .app, [data-act], .scroll, [class*='body'], [class*='list']");return !(ctl&&ctl!==s&&s.contains(ctl)&&!ctl.matches(${JSON.stringify(SRC)}))};
    for(let y=r.top+6;y<r.bottom-4;y+=8)for(let x=r.left+6;x<r.right-4;x+=8)if(ok(x,y))return [x,y,s.className];return ['none',s.className]})()`);
// move the pressed pointer from a to b in n steps, ~16ms apart; optional screenshots at given step indexes
async function path(a, b, n, shots = {}) {
  for (let i = 1; i <= n; i++) {
    await mouse("mouseMoved", a[0] + ((b[0] - a[0]) * i) / n, a[1] + ((b[1] - a[1]) * i) / n, 1); await sleep(16);
    if (shots[i]) { await sleep(40); await shot(shots[i]); }
  }
}
const state = () => ev(`JSON.stringify({start: !!document.querySelector('#start.open'), po: !!document.querySelector('section.po'), hung: !!document.querySelector('section.po.hung'), bodyHung: document.body.classList.contains('po-hung'),
  islOpacity: getComputedStyle(document.querySelector('.topbar .island')).opacity, goo: (()=>{const g=document.querySelector('.po-goo');return g?[...g.querySelectorAll('path')].map(p=>(p.getAttribute('d')||'').length).join(','):'none'})(),
  rect: (()=>{const p=document.querySelector('section.po');if(!p)return null;const r=p.getBoundingClientRect();return [Math.round(r.left),Math.round(r.top),Math.round(r.width),Math.round(r.height)]})()})`).then(JSON.parse);
const islandMatch = () => ev(`(()=>{const a=document.querySelector('.topbar .island').getBoundingClientRect(),b=document.querySelector('section.po .po-isl')?.getBoundingClientRect();if(!b)return null;return [Math.round(a.left+a.width/2-(b.left+b.width/2)),Math.round(a.top-b.top),Math.round(a.height-b.height)]})()`);

// fresh state
await nav("c=holo&poslow=4"); await ev("localStorage.clear()"); await nav("c=holo&poslow=4");
const isl = await ev(`(()=>{const r=document.querySelector('.topbar .island').getBoundingClientRect();return [r.left+r.width/2, r.top+r.height/2]})()`);

/* 1. Holo: drag out to mid screen, with mid-drag frames */
{
  const pt = await grabPoint(); const a = [pt[0], pt[1]];
  await shot("00-holo-start");
  await mouse("mouseMoved", ...a); await mouse("mousePressed", ...a, 1);
  const mid = [260, 430];
  await path(a, mid, 30, { 8: "01-out-stretch-early", 16: "02-out-stretch", 21: "03-out-stretch-long", 24: "03b-out-stretch-thin" });
  const s1 = await state();
  await sleep(60); await shot("04-out-snapped");
  await sleep(500); await shot("05-out-free-held");
  await mouse("mouseReleased", ...mid); await sleep(1500);
  const s = await state(); await shot("06-out-dropped-floating");
  check("drag out mid: floating, Start closed", s.po && !s.start && !s.hung, JSON.stringify(s.rect) + " mid-drag goo=" + s1.goo);
}
/* 2. drag the floating phone by its grip into the island zone */
{
  const g = await ev(`(()=>{const r=document.querySelector('section.po .po-top').getBoundingClientRect();return [r.left+20,r.top+r.height/2]})()`);
  await mouse("mouseMoved", ...g); await mouse("mousePressed", ...g, 1);
  await path(g, [isl[0] + 40, isl[1] + 30], 24, { 12: "07-float-to-island-mid" });
  await sleep(200); await shot("08-float-magnet-preview");
  const m = await ev("document.body.classList.contains('po-magnet')");
  await mouse("mouseReleased", isl[0] + 40, isl[1] + 30); await sleep(250); await shot("09-float-docking"); await sleep(1400);
  const s = await state(); await shot("10-hung-from-float");
  check("floating -> island: hung, bar island hidden", s.hung && s.bodyHung && s.islOpacity === "0" && m, "magnetPreview=" + m + " islandOffset=" + JSON.stringify(await islandMatch()));
}
/* 3. pull down from hung: below threshold springs back, past threshold tears free */
{
  const a = [isl[0], isl[1]];
  await mouse("mouseMoved", ...a); await mouse("mousePressed", ...a, 1);
  await path(a, [a[0] + 10, a[1] + 70], 10, { 10: "11-pull-short" });
  await mouse("mouseReleased", a[0] + 10, a[1] + 70); await sleep(200); await shot("12-pull-springback-mid"); await sleep(1300);
  let s = await state(); check("short pull springs back to hung", s.hung && s.bodyHung);
  await mouse("mouseMoved", ...a); await mouse("mousePressed", ...a, 1);
  await path(a, [a[0] + 20, a[1] + 110], 14, { 8: "13-pull-neck", 14: "14-pull-neck-thin" });
  await path([a[0] + 20, a[1] + 110], [a[0] + 40, a[1] + 170], 4, { 4: "15-pull-snapped" });
  await sleep(60); await shot("16-pull-snap-recoil");
  await path([a[0] + 40, a[1] + 170], [1150, 300], 16);
  await mouse("mouseReleased", 1150, 300); await sleep(1400);
  s = await state(); await shot("17-pulled-floating");
  check("pull past threshold: floating, bar island back", s.po && !s.hung && !s.bodyHung && s.islOpacity === "1", JSON.stringify(s.rect));
}
/* 4. Start open again: drag holo phone straight into the island zone */
{
  await ev(`document.querySelector('[data-po="back"]').click()`); await sleep(100);
  await ev(`document.querySelector('.dock .start').click()`); await sleep(600);
  const pt = await grabPoint(); const a = [pt[0], pt[1]];
  await mouse("mouseMoved", ...a); await mouse("mousePressed", ...a, 1);
  await path(a, [isl[0] - 30, 330], 18, { 9: "18-out-toward-island-stretch" });
  await path([isl[0] - 30, 330], [isl[0] + 20, isl[1] + 20], 12);
  await sleep(250); await shot("19-out-island-magnet-preview");
  const m = await ev("document.body.classList.contains('po-magnet')");
  await mouse("mouseReleased", isl[0] + 20, isl[1] + 20); await sleep(250); await shot("20-out-docking"); await sleep(1400);
  const s = await state(); await shot("21-out-hung");
  check("drag out into island zone: hung", s.hung && !s.start && m, "islandOffset(dx,dy,dh)=" + JSON.stringify(await islandMatch()));
}
/* 5. cancel: drag a little and drop back on Start */
{
  await ev(`document.querySelector('[data-po="back"]').click()`); await sleep(100);
  await ev(`document.querySelector('.dock .start').click()`); await sleep(600);
  const pt = await grabPoint(); const a = [pt[0], pt[1]];
  await mouse("mouseMoved", ...a); await mouse("mousePressed", ...a, 1);
  await path(a, [a[0] + 90, a[1] + 40], 10, { 10: "22-cancel-stretch" });
  await path([a[0] + 90, a[1] + 40], [a[0] + 10, a[1] + 5], 6);
  await mouse("mouseReleased", a[0] + 10, a[1] + 5); await sleep(300); await shot("23-cancel-pulling-home"); await sleep(1400);
  const s = await state(); await shot("24-cancel-done");
  check("drop back on Start cancels", s.start && !s.po, JSON.stringify(s));
}
/* 6. every concept: drag out to mid screen */
for (const c of ["bloom", "orbit", "holo", "horizon", "constellation", "mixa", "mixb", "mixc"]) {
  await nav(`c=${c}`); await ev("localStorage.clear()"); await nav(`c=${c}`);
  const pt = await grabPoint();
  if (!pt || pt[0] === "none") { check(`${c} grab point`, false, JSON.stringify(pt)); continue; }
  const a = [pt[0], pt[1]], tx = c === "bloom" ? 260 : 260, ty = c === "bloom" ? 760 : 430;
  await mouse("mouseMoved", ...a); await mouse("mousePressed", ...a, 1);
  await path(a, [tx, ty], 24, { 10: `30-${c}-stretch` });
  await mouse("mouseReleased", tx, ty); await sleep(450);
  const s = await state(); await shot(`31-${c}-dropped`);
  check(`${c}: drag out floats`, s.po && !s.start, pt[2].slice(0, 24));
}
/* 7. review hooks and the hung island's live state */
for (const q of ["hub", "mirror", "land", "hung"]) {
  await nav(`c=holo&po=${q}`); await sleep(300);
  const s = await state(); await shot(`40-hook-${q}`);
  check(`?po=${q}`, s.po && (q === "hung" ? s.hung : !s.hung));
}
{
  await ev(`document.querySelector('#sim-call').click()`); await sleep(300);
  await ev(`document.body.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))`); await sleep(300);
  await shot("41-hung-ringing");
  const txt = await ev(`document.querySelector('section.po .po-isl')?.className + ' | ' + document.querySelector('section.po .po-isl')?.textContent`);
  check("hung island shows the ringing call", /ring/.test(txt || ""), txt);
  await ev(`document.querySelector('section.po [data-act="answer"]')?.click()`); await sleep(1300);
  await ev(`document.querySelector('section.po [data-po="mode"][data-m="mirror"]').click()`); await sleep(200);
  await shot("42-hung-oncall-mirror");
  const t2 = await ev(`document.querySelector('section.po .po-isl')?.textContent`);
  check("hung island shows call timer", /\d:\d\d/.test(t2 || ""), t2);
  // Ctrl+Shift+P toggles
  await ev(`document.body.dispatchEvent(new KeyboardEvent("keydown",{key:"P",ctrlKey:true,shiftKey:true,bubbles:true}))`); await sleep(200);
  const off = await state(); check("Ctrl+Shift+P closes the phone", !off.po);
}
/* 8. reduced motion: no liquid */
{
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await nav("c=holo"); await ev("localStorage.clear()"); await nav("c=holo");
  const pt = await grabPoint(); const a = [pt[0], pt[1]];
  await mouse("mouseMoved", ...a); await mouse("mousePressed", ...a, 1);
  await path(a, [300, 430], 12);
  const s1 = await state(); await shot("50-reduced-drag");
  await mouse("mouseReleased", 300, 430); await sleep(300);
  const s = await state();
  check("reduced motion: no neck drawn, floats", s.po && !/[1-9]/.test(s1.goo.replace(/,/g, "")), "goo=" + s1.goo);
}
console.log(results.join("\n"));
console.log(logs.length ? logs.join("\n") : "no page exceptions");
edge.kill(); process.exit(0);
