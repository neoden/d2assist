"use strict";
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
// Interface language: the one of the game data when there is a catalog for it, else English.
const LANG = i18nLanguage(DATA.lang);
const tx = i18nTranslator(LANG);
const fmtNum = (n) => n.toLocaleString(LANG);
// Item names start with a capital letter on the page, as titles do. Some languages spell them in lower case
// in the game's strings (Russian, a few German ones led by an adjective); the rest of the name is left as it is.
// Only for showing: lookups and matching keep the game's own spelling.
const cap = (s) => (s ? s.charAt(0).toLocaleUpperCase(DATA.lang.slice(0, 2)) + s.slice(1) : s);
const L = DATA.labels;
const DIFF = [L.normal, L.nightmare, L.hell];
const TIER = [tx("tier.normal"), tx("tier.exceptional"), tx("tier.elite")];
const PAGE = 120;

// The player's characters and shared stashes, when the page was generated with them.
const OWN = DATA.owned;
const HAS = !!(OWN && OWN.characters.length);

// ---------- indexes ----------
const baseByCode = new Map(DATA.bases.map((b) => [b.c, b]));
// The game tables name item types only in English: the catalogs word them, the table name is the fallback.
const typeName = (c) => (tx.has("itype." + c) ? tx("itype." + c) : DATA.types[c] ? DATA.types[c].n : c);
const classByCode = new Map(DATA.classes.map((c) => [c.c, c]));
const skillById = new Map(DATA.skills.map((s) => [s.id, s]));
const skillByName = new Map(DATA.skills.map((s) => [s.n, s]));
// Skill names in property lines come wrapped in two invisible characters; they become links to the skill's card.
const SKILL_MARKS = /[\u2061\u2062]/g;
const skillLinks = (html) => html.replace(/\u2061(.*?)\u2062/g, (m, n) => (skillByName.has(n) ? `<a data-go="skills" data-q="${n}">${n}</a>` : n));
const monById = new Map(DATA.monsters.map((m) => [m.id, m]));
const sockByCode = new Map(DATA.socketables.map((s) => [s.c, s]));
const setItems = DATA.sets.flatMap((s) => s.items.map((i) => ({ ...i, set: s.n })));
function typeClosure(code) {
  const seen = new Set(), todo = [code];
  while (todo.length) {
    const c = todo.pop();
    if (!c || seen.has(c)) continue;
    seen.add(c);
    if (DATA.types[c]) todo.push(...DATA.types[c].p);
  }
  return seen;
}
const fitsTypes = (ts, it, et) => it.some((t) => ts.includes(t)) && !et.some((t) => ts.includes(t));
const runewordFits = (rw, b) => b.sock && b.sock[2] >= rw.runes.length && fitsTypes(b.ts, rw.it, rw.et);
// Areas each monster spawns in, per difficulty (normal uses `mon`, nightmare and hell `nmon`).
const monAreas = new Map();
for (const a of DATA.areas) {
  [a.mon, a.nmon, a.nmon].forEach((list, d) => {
    for (const id of new Set([...list, ...a.umon])) {
      if (!monAreas.has(id)) monAreas.set(id, [[], [], []]);
      monAreas.get(id)[d].push(a);
    }
  });
}
for (const su of DATA.superuniques) {
  const base = monById.get(su.base);
  // A super unique that is its own monster (Griswold, Radament…) is already in the list.
  if (base && base.n === su.n) { base.sup = true; continue; }
  if (base) DATA.monsters.push({ ...base, n: su.n, en: su.en, su: true, baseName: base.n, id: su.base + ":" + su.n, grp: su.grp, area: su.area });
}

// ---------- helpers ----------
// Several monsters share a name (act variants, Pandemonium "uber" bosses); these tell them apart.
const monNameCount = new Map();
for (const m of DATA.monsters) monNameCount.set(m.n, (monNameCount.get(m.n) || 0) + 1);
function monVariant(x) {
  if (x.su) return "";
  const id = x.id, tag = /^uber|^diabloclone$|^colossal/.test(id) ? "uber" : /clone/.test(id) ? "clone" : "";
  return (tag ? `<span class="tag cube" title="${tx(`tag.${tag}.title`)}">${tx(`tag.${tag}`)}</span>` : "") +
    (x.sup ? `<span class="tag">${tx("tag.superUnique")}</span>` : "") + (monNameCount.get(x.n) > 1 ? `<span class="en" title="${tx("mon.id.title")}">${esc(id)}</span>` : "");
}
// `asIs`: affixes are pieces of a name ("of the Fox") and keep their case.
const nameHtml = (x, cls, asIs) => `<span class="${cls || ""}">${esc(asIs ? x.n : cap(x.n))}</span>${x.en ? `<span class="en">${esc(x.en)}</span>` : ""}`;
// ---------- item pictures ----------
// Icons come from the game files (CLI: inlined in the page; site: read from the player's install).
const ICONS = window.D2_ICONS || {};
// Pictures of unique and set items give away what they look like: they show only when the viewer chose so
// (the site's data dialog), else each one after a click on its placeholder.
const SHOW_SPOILERS = D2Store.spoilerIcons();
// Pictures opened one by one stay open on later visits, per item ("unique:<table name>", "set:<table name>"):
// several items can share a picture, and opening one says nothing about the others.
const revealed = new Set(D2Store.revealedIcons());
function reveal(id) {
  revealed.add(id);
  D2Store.setRevealedIcons([...revealed]);
}
// `size`: "s" in lists and tables, "m" floated in a card, "l" at its own size at the left of a detail row.
// `spoiler`: for a unique or set item, its id (spoilerId); nothing for the rest.
// An item whose picture is picked at random when it drops (`icr`: one of that many) gives nothing away.
const spoilerId = (kind, x) => (kind === "unique" || kind === "set") && x && x.k && !x.icr ? `${kind}:${x.k}` : "";
// `x`: the reference entry, for the note on a picture that varies from item to item.
function iconHtml(key, size, spoiler, x) {
  const src = key && ICONS[key];
  if (!src) return "";
  if (spoiler && !SHOW_SPOILERS && !revealed.has(spoiler)) return `<button class="ic ic-${size} ic-hidden" data-reveal="${esc(spoiler)}" title="${esc(tx("icon.reveal"))}">?</button>`;
  const note = x && x.icr ? ` title="${esc(tx("icon.random", { count: x.icr }))}"` : "";
  return `<img class="ic ic-${size}" src="${src}" alt=""${note} loading="lazy">`;
}
const link = (sec, q, text) => `<a data-go="${esc(sec)}" data-q="${esc(q)}">${esc(text === undefined ? cap(q) : text)}</a>`;
function propLine(l, key) {
  const pk = key ? paramKey(key) : "";
  const alt = l.startsWith("◇ ");
  const body = esc(alt ? l.slice(2) : l).replace(/\((-?[\d.]+)-([\d.]+)\)/g, '<span class="var">$1–$2</span>').replace(/([+-]?[\d.]+)\/lvl/g, `<span class="var">$1/${tx("perLevel")}</span>`)
    // "Adds (10-12)-(15-25)": a rolled minimum and a rolled maximum — keep the two ranges apart.
    .replace(/<\/span>-(?=[\d<])/g, `</span> ${tx("prop.rangeTo")} `).replace(/(\d)-(?=<span class="var">)/g, `$1 ${tx("prop.rangeTo")} `)
    // A per-level rate after a rolled range: "(1-2)/lvl".
    .replace(/\/lvl\b/g, "/" + tx("perLevel"));
  const attrs = alt ? ` class="alt" title="${tx("prop.alt.title")}"` : pk ? ` data-pk="${esc(pk)}" class="${paramChips().some((c) => c.k === pk) ? "on" : ""}" title="${tx("prop.filter.title")}"` : "";
  return `<li${attrs}>${alt ? "◇ " : ""}${skillLinks(body)}</li>`;
}
// `keys`: per line, what number it states (an item's `pk`); such lines add a parameter filter on click.
const props = (list, keys) => (list && list.length ? `<ul class="p">${list.map((l, i) => propLine(l, keys && keys[i])).join("")}</ul>` : "");
const baseLink = (code) => { const b = baseByCode.get(code); return b ? link(b.k === "misc" ? "bases" : "bases", b.n) : esc(code); };
const tierTag = (b) => (b && b.tier !== undefined ? `<span class="tag">${TIER[b.tier]}</span>` : "");
const typeList = (codes) => codes.map(typeName).join(", ");
const dmg = (d) => (d ? `${d[0]}–${d[1]}` : "");
const num = (v) => (v === 0 || v === undefined || v === null ? "" : v);
const hay = (x) => x._h || (x._h = (x._t ? x._t() : "").replace(SKILL_MARKS, "").toLowerCase());
const opt = (v, label, cur) => `<option value="${esc(v)}"${String(cur) === String(v) ? " selected" : ""}>${esc(label)}</option>`;
const select = (key, label, options, cur) => `<label>${label}<select data-f="${key}">${options.map(([v, l]) => opt(v, l, cur)).join("")}</select></label>`;
const number = (key, label, cur, ph) => `<label>${label}<input type="number" data-f="${key}" value="${cur ?? ""}" placeholder="${ph || ""}" min="0"></label>`;
const seg = (key, options, cur) => `<span class="seg">${options.map(([v, l]) => `<button data-f="${key}" data-v="${v}" class="${String(cur) === String(v) ? "on" : ""}">${esc(l)}</button>`).join("")}</span>`;
const check = (key, label) => `<label><input type="checkbox" data-f="${key}"${F(key, false) ? " checked" : ""}> ${label}</label>`;
const uniq = (a) => [...new Set(a)];
const typeOptions = (codes) => [["", tx("opt.all")], ...uniq(codes).map((c) => [c, typeName(c)]).sort((a, b) => a[1].localeCompare(b[1]))];

const noDropTag = `<span class="tag warn" title="${tx("tag.noDrop.title")}">${tx("tag.noDrop")}</span>`;
const ladderTag = `<span class="tag">${tx("tag.ladder")}</span>`;
const etherealTag = `<span class="tag">${tx("tag.ethereal")}</span>`;
function itemCard(x, cls, extra) {
  const b = baseByCode.get(x.c);
  const tags = `${x.sp === false ? noDropTag : ""}${x.lad ? ladderTag : ""}`;
  const kind = cls === "u" ? "unique" : "set";
  return `<div class="card">${iconHtml(x.ic, "m", spoilerId(kind, x), x)}<h3>${nameHtml(x, cls)}${tags}${star(kind, x.k)}</h3>
    <div class="sub">${b ? baseLink(x.c) + tierTag(b) : esc(x.c)} · ${tx("reqLvl", { n: x.lr })} · ${tx("qlvl", { n: x.ql })}${x.sp === false ? "" : " · " + link("drops", x.n, tx("link.drops"))}${extra || ""}</div>${haveHtml(ownedOf(kind, x))}${props(x.p, x.pk)}</div>`;
}

// ---------- parameters: filter and sort uniques, set items and runewords by the numbers on them ----------
// A parameter is the key of a property line (`pk`): a stat, a stat with what it is for ("item_singleskill:54"),
// or several stats at once ("all resistances": the least of them counts). Bonuses per character level are
// counted into the stat they raise, at the level of the selected character.
const PARAM_ITEMS = [...DATA.uniques, ...DATA.runewords, ...DATA.sets.flatMap((x) => x.items)];
const PARAM_NAMED = new Set(PARAM_ITEMS.flatMap((x) => x.pk || []).filter((k) => k.includes(":")).map((k) => k.split(":")[0]));
const PARAM_LEVEL = () => (HAS ? curChar().character.level : 80);
const perLevelOf = (name) => { const pl = DATA.perlevel[name]; return pl && pl[1] && (pl[2] === "2" || pl[2] === "4") ? pl : null; };
const paramKey = (key) => key.split(",").map((k) => (perLevelOf(k) ? perLevelOf(k)[1] : k)).join(",");
// stat key -> [lowest roll, highest roll]
function paramVals(x) {
  const lvl = PARAM_LEVEL();
  if (x._pv && x._pvl === lvl) return x._pv;
  const m = new Map();
  [x.st || [], x.sh || x.st || []].forEach((list, side) => {
    for (const [name, param, v] of list) {
      const pl = perLevelOf(name), key = pl ? pl[1] : PARAM_NAMED.has(name) ? name + ":" + param : name;
      if (!m.has(key)) m.set(key, [0, 0]);
      m.get(key)[side] += pl ? Math.floor((v * lvl) / (1 << pl[0])) : v;
    }
  });
  x._pv = m; x._pvl = lvl;
  return m;
}
// What an item has of a parameter at its best roll; null when it lacks it.
function paramValue(x, key) {
  const vals = paramVals(x), parts = key.split(",").map((k) => vals.get(k));
  return parts.some((v) => !v) ? null : Math.min(...parts.map((v) => v[1]));
}
// A readable name per parameter: a property line with its numbers taken out.
const PARAM_LABEL = (() => {
  const clean = (l) => l.replace(SKILL_MARKS, "").replace(/\((?=[^\d+-])[^)]*\)\s*$/, "").replace(/\(?[+-]?\d[\d.]*(?:-[\d.]+)?\)?(?:\/lvl)?/g, " ").replace(/\(\s*\)/g, " ")
    .replace(/(^|\s)[+%-]+(?=\s|$)/g, " ").replace(/\s+/g, " ").trim().replace(/^to /i, "").replace(/^./, (c) => c.toUpperCase());
  const labels = new Map();
  for (const x of PARAM_ITEMS) (x.pk || []).forEach((key, i) => {
    // A flat bonus names the parameter better than its per-level twin does.
    if (key && (!labels.has(paramKey(key)) || (paramKey(key) === key && labels.get(key).twin))) labels.set(paramKey(key), { l: clean(x.p[i]), twin: paramKey(key) !== key });
  });
  return new Map([...labels].map(([k, v]) => [k, v.l]));
})();
const paramChips = () => st.f.params || [];
const paramSort = () => (paramChips().some((c) => c.k === st.f.psort) ? st.f.psort : paramChips().length ? paramChips()[0].k : "");
function paramAdd(key) {
  if (!PARAM_LABEL.has(key) || paramChips().some((c) => c.k === key)) return;
  st.f.params = [...paramChips(), { k: key, min: "" }];
  st.f.psort = key;
}
// In a set, the best of its items stands for the set.
const paramItems = (x) => (st.sec === "sets" ? x.items : [x]);
const paramFits = (i) => paramChips().every((c) => { const v = paramValue(i, c.k); return v !== null && (c.min === "" || v >= +c.min); });
const paramMatch = (x) => !paramChips().length || paramItems(x).some(paramFits);
const paramBest = (x, key) => Math.max(...paramItems(x).filter(paramFits).map((i) => paramValue(i, key)));
function paramBar() {
  const sort = paramSort();
  const chips = paramChips().map((c) => `<span class="chip${c.k === sort ? " on" : ""}"><button data-psort="${esc(c.k)}" title="${tx("param.sort.title")}">${esc(PARAM_LABEL.get(c.k))}${c.k === sort ? " ▼" : ""}</button>
    <label title="${tx("param.min.title")}">≥<input type="number" data-pmin="${esc(c.k)}" value="${esc(c.min)}" placeholder="${tx("opt.any")}"></label><button data-pdel="${esc(c.k)}" title="${tx("param.remove")}">×</button></span>`).join("");
  const options = [...PARAM_LABEL].filter(([k]) => !paramChips().some((c) => c.k === k)).sort((a, b) => a[1].localeCompare(b[1]));
  return `<span class="params">${chips}<select id="param-add" title="${tx("param.add.title")}"><option value="">${tx("param.add")}</option>${options.map(([k, l]) => opt(k, l, "")).join("")}</select></span>`;
}

// ---------- sections ----------
const S = {};
const st = { sec: HAS ? "mine" : "runewords", q: "", f: {}, limit: PAGE, sort: null, open: new Set() };
const F = (k, d) => (st.f[st.sec + "." + k] === undefined ? d : st.f[st.sec + "." + k]);

S.runewords = {
  title: tx("sec.runewords"), items: DATA.runewords, params: true,
  text: (x) => [x.n, x.en, x.rn.join(" "), x.rn.join(""), typeList(x.it), ...x.p].join(" "),
  get note() { return HAS ? tx("rw.note") : ""; },
  filters: () => select("type", tx("f.base"), typeOptions(DATA.runewords.flatMap((x) => x.it)), F("type", "")) +
    select("sock", tx("f.sockets"), [["", tx("opt.any")], ...[2, 3, 4, 5, 6].map((n) => [n, n])], F("sock", "")) + number("lr", tx("f.reqLevelMax"), F("lr", "")) +
    (HAS ? seg("show", [["", tx("opt.all")], ["ready", tx("rw.show.ready")], ["close", tx("rw.show.close")]], F("show", "")) + check("base", tx("rw.withBase")) : ""),
  match(x) {
    if (!((!F("type", "") || fitsTypes([...typeClosure(F("type"))], x.it, x.et)) && (!F("sock", "") || x.runes.length == F("sock")) && (!F("lr", "") || x.lr <= +F("lr")))) return false;
    if (!HAS) return true;
    const pool = poolOf(curPool()), plan = runePlan(x, pool), show = F("show", "");
    if (show === "ready" ? plan.lack : show === "close" ? !(plan.lack >= 1 && plan.lack <= 2) : false) return false;
    return !F("base", false) || runewordBases(x, pool).length > 0;
  },
  fav: (x) => isFav("runeword", x.k), own: (x) => ownedOf("runeword", x).length > 0, ownLabel: tx("rw.made"),
  sort(a, b) {
    if (HAS && F("show", "")) {
      const pool = poolOf(curPool()), pa = runePlan(a, pool), pb = runePlan(b, pool), based = (x) => (runewordBases(x, pool).length ? 0 : 1);
      return pa.lack - pb.lack || based(a) - based(b) || pa.status - pb.status || b.lr - a.lr || a.n.localeCompare(b.n);
    }
    return a.lr - b.lr || a.n.localeCompare(b.n);
  },
  card(x) {
    const head = `<div class="card"><h3>${nameHtml(x, "w")}${x.lad ? ladderTag : ""}`;
    const sub = `<div class="sub">${tx("sockets", { count: x.runes.length })} · ${x.it.map((t) => link("bases", "type:" + t, typeName(t))).join(", ")}${x.et.length ? ` (${tx("except", { list: esc(typeList(x.et)) })})` : ""} · ${tx("reqLvl", { n: x.lr })}</div>`;
    if (!HAS) return `${head}${star("runeword", x.k)}</h3><div class="runes">${x.runes.map((c, i) => link("socketables", sockName(c), x.rn[i])).join(" · ")}</div>${sub}${props(x.p, x.pk)}</div>`;
    const pool = poolOf(curPool()), plan = runePlan(x, pool), bases = runewordBases(x, pool), lacking = new Map(plan.missing), seen = new Map();
    const tag = plan.status === 0 ? `<span class="tag ok">${tx("rw.runesReady")}</span>` : plan.status === 1 ? (plan.noGems.length ? `<span class="tag warn">${tx("rw.cubeNeedsGems")}</span>` : `<span class="tag cube">${tx("rw.runesViaCube")}</span>`) : `<span class="tag warn">${tx("rw.missingRunes", { count: plan.lack })}</span>`;
    const runes = x.runes.map((c, i) => {
      // The first `missing` copies of a rune are the ones not covered.
      const k = (seen.get(c) || 0) + 1; seen.set(c, k);
      const cls = k <= (lacking.get(c) || 0) ? "imm" : plan.cubed.has(c) ? "var" : "";
      return `<a data-go="socketables" data-q="${esc(sockName(c))}" class="${cls}" title="${cls === "imm" ? tx("rw.rune.missing") : cls === "var" ? tx("rw.rune.cubed") : tx("rw.rune.onHand", { count: pool.have.get(c) || 0 })}">${esc(x.rn[i])}</a>`;
    }).join(" · ");
    const steps = plan.steps.map((s) => `<div>${s.uses} × ${esc(sockName(s.from))}${s.gem ? ` + ${s.makes} × ${esc(sockName(s.gem))}` : ""}<span class="arrow">→</span>${s.makes} × ${esc(sockName(s.to))}</div>`).join("");
    const baseList = bases.map((o) => `<div>${esc(cap(o.i.name))}${o.i.ethereal ? " " + etherealTag : ""}${o.how ? ` <span class="tag cube" title="${esc(tx("rw.larzuk.title", { count: x.runes.length }))}">${tx("rw.larzuk")}</span>` : ""} <span class="en">${esc(placeOf(o))}</span></div>`).join("");
    return `${head}${tag}${star("runeword", x.k)}</h3><div class="runes own">${runes}</div>${sub}${haveHtml(ownedOf("runeword", x), "made")}
      ${plan.missing.length ? `<div class="sub">${tx("rw.missing", { list: plan.missing.map(([c, n]) => `<span class="imm">${n} ×</span> ${link("drops", sockName(c))}`).join(", ") })}</div>` : ""}
      ${steps ? `<h4>${tx("rw.cubeFirst")}</h4>${steps}${plan.noGems.length ? `<div class="imm">${tx("rw.noGems", { list: plan.noGems.map(([g, n]) => `${n} × ${esc(sockName(g))}`).join(", ") })}</div>` : ""}` : ""}
      <h4>${tx("rw.baseIOwn")}</h4>${baseList || `<div class="sub" style="margin:0">${tx("rw.noBase", { types: esc(typeList(x.it)), sockets: tx("sockets", { count: x.runes.length }) })}</div>`}
      ${props(x.p, x.pk)}</div>`;
  },
};

S.socketables = {
  title: tx("sec.socketables"), items: DATA.socketables,
  text: (x) => [x.n, x.en, ...x.w, ...x.a, ...x.s].join(" "),
  filters: () => seg("kind", [["", tx("opt.all")], ["rune", tx("sock.runes")], ["gem", tx("sock.gems")]], F("kind", "")),
  match: (x) => !F("kind", "") || (x.t === "rune") === (F("kind") === "rune"),
  fav: (x) => isFav("sock", x.c), own: (x) => ownedOf("sock", x).length > 0,
  card(x) {
    const used = x.t === "rune" ? DATA.runewords.filter((r) => r.runes.includes(x.c)) : [];
    const made = DATA.cube.filter((c) => c.out.some((o) => o.item === x.c));
    const feeds = DATA.cube.filter((c) => c.in.some((i) => i.item === x.c && i.qty > 1) && c.in.length <= 2);
    const recipe = (c) => `<div>${cubeLine(c)}</div>`;
    return `<div class="card">${iconHtml(x.ic, "m", false)}<h3>${nameHtml(x, x.t === "rune" ? "r" : "m")}${star("sock", x.c)}</h3><div class="sub">${tx("reqLvl", { n: x.lr })} · ${link("drops", x.n, tx("link.drops"))}</div>${haveHtml(ownedOf("sock", x))}
      <h4>${tx("sock.weapon")}</h4>${props(x.w)}<h4>${esc(tx("sock.armor"))}</h4>${props(x.a)}<h4>${tx("sock.shield")}</h4>${props(x.s)}
      ${made.length || feeds.length ? `<h4>${tx("sock.cube")}</h4>${made.map(recipe).join("")}${feeds.map(recipe).join("")}` : ""}
      ${used.length ? `<h4>${tx("sock.runewords", { count: used.length })}</h4><div>${used.map((r) => link("runewords", r.n)).join(", ")}</div>` : ""}</div>`;
  },
};

S.uniques = {
  title: tx("sec.uniques"), items: DATA.uniques, params: true,
  text: (x) => { const b = baseByCode.get(x.c); return [x.n, x.en, b && b.n, b && b.en, b && typeName(b.t), ...x.p].join(" "); },
  filters: () => select("type", tx("f.type"), typeOptions(DATA.uniques.map((x) => (baseByCode.get(x.c) || {}).t).filter(Boolean)), F("type", "")) +
    select("tier", tx("f.baseTier"), [["", tx("opt.any")], ...TIER.map((t, i) => [i, t])], F("tier", "")) + number("lr", tx("f.reqLevelMax"), F("lr", "")),
  match(x) {
    const b = baseByCode.get(x.c) || {};
    return (!F("type", "") || b.t === F("type")) && (F("tier", "") === "" || b.tier == F("tier")) && (!F("lr", "") || x.lr <= +F("lr"));
  },
  fav: (x) => isFav("unique", x.k), own: (x) => ownedOf("unique", x).length > 0,
  sort: (a, b) => a.lr - b.lr || a.n.localeCompare(b.n),
  card: (x) => itemCard(x, "u"),
};

S.sets = {
  title: tx("sec.sets"), items: DATA.sets, params: true,
  text: (x) => [x.n, x.en, ...x.full, ...x.partial.flatMap((p) => p.p), ...x.items.flatMap((i) => [i.n, i.en, (baseByCode.get(i.c) || {}).n, ...i.p, ...i.b.flatMap((b) => b.p)])].join(" "),
  filters: () => number("lr", tx("f.reqLevelMax"), F("lr", "")),
  match: (x) => !F("lr", "") || Math.max(...x.items.map((i) => i.lr)) <= +F("lr"),
  sort: (a, b) => Math.max(...a.items.map((i) => i.lr)) - Math.max(...b.items.map((i) => i.lr)),
  fav: (x) => x.items.some((i) => isFav("set", i.k)), own: (x) => x.items.some((i) => ownedOf("set", i).length > 0),
  card: (x) => `<div class="card"><h3>${nameHtml(x, "s")}<span class="tag">${tx("itemsCount", { count: x.items.length })}</span>${HAS && S.sets.own(x) ? `<span class="tag ok">${tx("set.have", { have: x.items.filter((i) => ownedOf("set", i).length).length, count: x.items.length })}</span>` : ""}</h3>
    ${x.partial.map((p) => `<h4>${tx("itemsCount", { count: p.n })}</h4>${props(p.p)}`).join("")}
    ${x.full.length ? `<h4>${tx("set.full")}</h4>${props(x.full)}` : ""}
    ${x.items.map((i) => `<div class="setitem">${iconHtml(i.ic, "m", spoilerId("set", i), i)}<b>${nameHtml(i, "s")}</b>${i.sp ? "" : noDropTag}${star("set", i.k)}
      <div class="sub">${baseLink(i.c)}${tierTag(baseByCode.get(i.c))} · ${tx("reqLvl", { n: i.lr })} · ${tx("qlvl", { n: i.ql })}${i.sp ? " · " + link("drops", i.n, tx("link.drops")) : ""}</div>${haveHtml(ownedOf("set", i))}${props(i.p, i.pk)}
      ${i.b.map((b) => `<h4>${b.n ? tx("set.with", { count: b.n }) : tx("set.withOther")}</h4>${props(b.p)}`).join("")}</div>`).join("")}</div>`,
};

const famKey = (x) => (x.fam && x.fam[0]) || x.c;
const famLevel = (x) => (baseByCode.get(famKey(x)) || x).ql;
S.bases = {
  title: tx("sec.bases"), items: DATA.bases.filter((b) => b.k !== "misc"),
  text: (x) => [x.n, x.en, typeName(x.t), "type:" + x.ts.join(" type:"), TIER[x.tier]].join(" "),
  filters: () => seg("kind", [["", tx("opt.all")], ["armor", tx("bases.armor")], ["weapon", tx("bases.weapons")]], F("kind", "")) +
    select("type", tx("f.type"), typeOptions(DATA.bases.filter((b) => b.k !== "misc" && (!F("kind", "") || b.k === F("kind"))).map((b) => b.t)), F("type", "")) +
    select("tier", tx("f.tier"), [["", tx("opt.any")], ...TIER.map((t, i) => [i, t])], F("tier", "")) +
    select("sock", tx("f.socketsMin"), [["", "—"], ...[1, 2, 3, 4, 5, 6].map((n) => [n, n])], F("sock", "")) + number("rs", tx("f.strMax"), F("rs", "")),
  match: (x) => (!F("kind", "") || x.k === F("kind")) && (!F("type", "") || x.t === F("type")) && (F("tier", "") === "" || x.tier == F("tier")) &&
    (!F("sock", "") || x.sock[2] >= +F("sock")) && (!F("rs", "") || x.rs <= +F("rs")),
  fav: (x) => isFav("base", x.c), own: (x) => ownedOf("base", x).length > 0,
  // The three tiers of one design stay together: families in order of their normal version, then normal → elite.
  sort: (a, b) => a.k.localeCompare(b.k) || typeName(a.t).localeCompare(typeName(b.t)) || famLevel(a) - famLevel(b) || famKey(a).localeCompare(famKey(b)) || a.tier - b.tier,
  columns: [
    [tx("col.name"), (x) => nameHtml(x) + star("base", x.c), (x) => x.n],
    ...(HAS ? [[tx("bases.col.have"), (x) => { const l = ownedOf("base", x); return l.length ? `<b class="weak" title="${esc(l.map((o) => `${baseItemText(o.i)} — ${placeOf(o)}`).join("\n"))}">${l.length}</b>` : ""; }, (x) => ownedOf("base", x).length, 1, tx("bases.col.have.title")]] : []),
    // A family goes by its normal-tier item; the detail row lists all three.
    [tx("bases.col.family"), (x) => { const b = baseByCode.get(famKey(x)) || x; return b.c === x.c ? esc(cap(b.n)) : link("bases", b.n); }, (x) => (baseByCode.get(famKey(x)) || x).n],
    [tx("col.type"), (x) => esc(typeName(x.t)) + (x.cls ? ` <span class="tag">${esc((classByCode.get(x.cls) || {}).n || x.cls)}</span>` : ""), (x) => typeName(x.t)],
    [tx("col.tier"), (x) => TIER[x.tier], (x) => x.tier],
    [tx("bases.col.baseLvl"), (x) => x.ql, (x) => x.ql, 1, tx("bases.col.baseLvl.title")],
    [tx("col.reqLvl"), (x) => num(x.lr), (x) => x.lr, 1, tx("bases.col.reqLvl.title")],
    [tx("bases.col.str"), (x) => num(x.rs), (x) => x.rs, 1], [tx("bases.col.dex"), (x) => num(x.rd), (x) => x.rd, 1],
    [tx("bases.col.defense"), (x) => (x.ac ? `${x.ac[0]}–${x.ac[1]}` : ""), (x) => (x.ac ? x.ac[1] : 0), 1], [tx("bases.col.block"), (x) => (x.blk ? x.blk + "%" : ""), (x) => x.blk || 0, 1],
    [tx("bases.col.1h"), (x) => dmg(x.d1), (x) => (x.d1 ? (x.d1[0] + x.d1[1]) / 2 : 0), 1], [tx("bases.col.2h"), (x) => dmg(x.d2), (x) => (x.d2 ? (x.d2[0] + x.d2[1]) / 2 : 0), 1],
    [tx("bases.col.speed"), (x) => (x.k === "weapon" || x.spd ? x.spd : ""), (x) => x.spd, 1], [tx("bases.col.range"), (x) => num(x.rng), (x) => x.rng || 0, 1],
    [tx("bases.col.sockets"), (x) => (x.sock[2] ? `<span title="${tx("bases.col.sockets.cell")}">${x.sock.join(" / ")}</span>` : ""), (x) => x.sock[2], 1, tx("bases.col.sockets.title")],
  ],
  detail(x) {
    const fam = x.fam.map((c) => baseByCode.get(c)).filter(Boolean);
    const un = DATA.uniques.filter((u) => u.c === x.c), se = setItems.filter((i) => i.c === x.c);
    const rws = DATA.runewords.filter((r) => runewordFits(r, x)), mine = ownedOf("base", x);
    return `<div class="exp-row">${iconHtml(x.ic, "l", false)}<div class="exp-body">${mine.length ? `<h4 style="margin-top:0">${tx("bases.youHave")}</h4>${mine.map((o) => `<div><span class="weak">${esc(baseItemText(o.i))}</span> <span class="en">${esc(placeOf(o))}</span></div>`).join("")}` : ""}<div class="cols">
      <div><h4>${tx("bases.family")}</h4>${fam.map((b) => `<div>${b.c === x.c ? "<b>" + esc(cap(b.n)) + "</b>" : link("bases", b.n)} <span class="en">${tx("bases.tierQlvl", { tier: TIER[b.tier], n: b.ql })}</span></div>`).join("")}
        <h4>${tx("bases.other")}</h4><div>${[x.dur ? tx("bases.durability", { n: x.dur }) : tx("bases.noDurability"), tx("bases.size", { w: x.sz[0], h: x.sz[1] }), x.h2 ? tx("bases.twoHanded") : "", x.sb ? tx("bases.strBonus", { n: x.sb }) : "", x.db ? tx("bases.dexBonus", { n: x.db }) : "", x.ml ? tx("bases.magicLvl", { n: x.ml }) : "", x.sp ? link("drops", x.n, tx("link.whereDrops")) : tx("bases.noDrop")].filter(Boolean).join(" · ")}</div></div>
      <div><h4>${tx("bases.uniquesSets")}</h4>${un.map((u) => `<div>${link("uniques", u.n)} <span class="en">${tx("lvl", { n: u.lr })}</span></div>`).join("")}${se.map((i) => `<div>${link("sets", i.n)} <span class="en">${esc(cap(i.set))}</span></div>`).join("") || (un.length ? "" : "—")}</div>
      <div><h4>${tx("bases.runewords", { count: rws.length })}</h4>${rws.map((r) => link("runewords", r.n)).join(", ") || "—"}</div></div></div></div>`;
  },
};

// What an affix line is about: the line with its numbers taken out, so that every tier of one bonus shares a key.
const affixStat = (l) => l.replace(SKILL_MARKS, "").replace(/\(-?[\d.]+-[\d.]+\)|(?<![\d)])-?\d+(\.\d+)?|\d+(\.\d+)?/g, "#").replace(/#(-#)+/g, "#").replace(/^(\+|Adds )#/, "#");
// Size of the bonus on that line: the middle of its first range, rolled "(5-10)" or fixed "5-10".
const affixValue = (l) => { const m = /\(?(-?[\d.]+)-([\d.]+)\)?/.exec(l); const n = /-?\d+(\.\d+)?/.exec(l); return m && m.index <= n.index + 1 ? (+m[1] + +m[2]) / 2 : n ? +n[0] : 0; };
const affixLine = (x) => x.p.find((l) => affixStat(l) === F("stat", "")) || "";
const AFFIX_STATS = (() => {
  const count = new Map();
  for (const x of DATA.affixes) if (!x.old) for (const k of new Set(x.p.map(affixStat))) count.set(k, (count.get(k) || 0) + 1);
  // Listed by the stat's own name ("Minimum Damage", not "to Minimum Damage"); the long tails of skill charges and chance-to-cast go last.
  const bare = (k) => k.replace(/^[^\p{L}]+/u, "").replace(/^to /, "").replace(/^lvl%? (to )?(.*)$/, "$2").replace(/^Level # (.*) \(#\/# Charges\)$/, "Charges: $1").replace(/^Chance to cast level # /, "Cast: ");
  const rank = (k) => (/Charges\)$/.test(k) ? 1 : /^#?%? ?Chance to cast/.test(k) ? 2 : 0);
  const label = (k) => { const b = bare(k) || k; return b.charAt(0).toUpperCase() + b.slice(1); };
  return [["", tx("opt.any")], ...[...count].sort((a, b) => rank(a[0]) - rank(b[0]) || label(a[0]).localeCompare(label(b[0])) || a[0].localeCompare(b[0])).map(([k, n]) => [k, `${label(k)} (${n})`])];
})();
const AFFIX_KIND = { prefix: tx("affix.kind.prefix"), suffix: tx("affix.kind.suffix"), auto: tx("affix.kind.auto") };
S.affixes = {
  title: tx("sec.affixes"), items: DATA.affixes,
  get note() { return F("stat", "") ? tx("affix.note") : ""; },
  text: (x) => [x.n, x.en, ...x.p, typeList(x.it)].join(" "),
  filters: () => seg("kind", [["", tx("opt.all")], ["prefix", tx("affix.prefixes")], ["suffix", tx("affix.suffixes")], ["auto", tx("affix.automods")]], F("kind", "")) +
    select("stat", tx("f.affects"), AFFIX_STATS, F("stat", "")) + select("type", tx("f.onItem"), typeOptions(DATA.bases.map((b) => b.t).filter((t) => DATA.types[t])), F("type", "")) +
    number("lvl", tx("f.alvlMax"), F("lvl", "")) + check("rare", tx("affix.alsoRares")) +
    `<label title="${tx("affix.classic.title")}"><input type="checkbox" data-f="old"${F("old", false) ? " checked" : ""}> ${tx("affix.classic")}</label>`,
  match(x) {
    if (F("kind", "") && x.k !== F("kind")) return false;
    if (F("lvl", "") && x.lvl > +F("lvl")) return false;
    if (F("rare", false) && !x.rare) return false;
    if (x.old && !F("old", false)) return false;
    if (F("stat", "") && !affixLine(x)) return false;
    return !F("type", "") || fitsTypes([...typeClosure(F("type"))], x.it, x.et);
  },
  sort: (a, b) => (F("stat", "") ? affixValue(affixLine(a)) - affixValue(affixLine(b)) : a.k.localeCompare(b.k) || a.grp - b.grp) || a.lvl - b.lvl,
  columns: [
    [tx("col.name"), (x) => nameHtml(x, "m", true) + (x.old ? `<span class="tag">${tx("tag.classic")}</span>` : ""), (x) => x.n], [tx("col.kind"), (x) => AFFIX_KIND[x.k], (x) => x.k],
    [tx("affix.col.alvl"), (x) => x.lvl + (x.max ? "–" + x.max : ""), (x) => x.lvl, 1, tx("affix.col.alvl.title")],
    [tx("col.reqLvl"), (x) => num(x.lr), (x) => x.lr, 1, tx("affix.col.reqLvl.title")],
    [tx("affix.col.properties"), (x) => props(x.p), (x) => x.p[0] || ""], [tx("affix.col.items"), (x) => esc(typeList(x.it)) + (x.et.length ? ` <span class="en">${tx("except", { list: esc(typeList(x.et)) })}</span>` : "") + (x.cls ? ` <span class="tag">${esc((classByCode.get(x.cls) || {}).n || x.cls)}</span>` : ""), (x) => typeList(x.it)],
    [tx("affix.col.rare"), (x) => (x.rare ? tx("yes") : ""), (x) => +x.rare], [tx("affix.col.frequency"), (x) => x.freq, (x) => x.freq, 1, tx("affix.col.frequency.title")], [tx("affix.col.group"), (x) => x.grp, (x) => x.grp, 1],
  ],
};

const SK_LV = [1, 5, 10, 15, 20, 30, 40];

// ---------- skill tooltip formulas ----------
// The game writes a tooltip line as a text and a formula or two ("%d%% damage returned", "ln34"). The formulas are
// worked out here with the game's whole-number maths, for the skill alone: every other skill counts as not learned,
// so synergies add nothing. A formula that needs something not modelled (another skill's numbers, a rate per second,
// a monster) has no value, and its line is left out rather than guessed.
const SKC = DATA.skillcalc;
const NO_VALUE = { noValue: true };
const levelSteps = ([base, ...per], l) => { const span = (from, len) => Math.min(len, Math.max(0, l - from)); return base + per[0] * span(1, 7) + per[1] * span(8, 8) + (per.length > 3 ? per[2] * span(16, 6) + per[3] * span(22, 6) + per[4] * Math.max(0, l - 28) : per[2] * Math.max(0, l - 16)); };
const hitShifted = (cols, hs, l) => Math.trunc((levelSteps(cols, l) * 2 ** hs) / 256);
// A bare name in a formula: a number of the skill itself at level `l`.
function tipName(name, t, l, depth) {
  const par = (n) => t.par[n - 1] || 0;
  let m;
  if ((m = /^ln(\d)(\d)$/.exec(name))) return par(+m[1]) + (l - 1) * par(+m[2]);
  if ((m = /^dm(\d)(\d)$/.exec(name))) return diminishing(l, par(+m[1]), par(+m[2]));
  if ((m = /^par(\d+)$/.exec(name))) return par(+m[1]);
  if (/^(clc|ast|pst)\d+$/.test(name)) { if (!t.calc[name]) throw NO_VALUE; return tipEval(t.calc[name], t, l, depth + 1); }
  // m1en / m1ex: elemental damage of the first description missile at this skill level.
  if ((m = /^m(\d)e([nx])$/.exec(name))) { const mis = SKC.missiles[(t.mis[m[1] - 1] || "").toLowerCase()]; if (!mis) throw NO_VALUE; return hitShifted(m[2] === "n" ? mis.emin : mis.emax, mis.hs, l); }
  // Masteries keep their bonuses in the passive stats; the tooltip reads them back by kind.
  if ((m = { math: "_th", madm: "_dmg", macr: "_crit" }[name])) { const i = t.pstat.findIndex((s) => s.includes("mastery") && s.endsWith(m)); if (i < 0) throw NO_VALUE; return tipName("pst" + (i + 1), t, l, depth); }
  switch (name) {
    case "lvl": case "blvl": return l;
    // A few skills (Bash, Stun) give their attack rating as a formula instead of the two plain columns.
    case "toht": return t.tohtc ? tipEval(t.tohtc, t, l, depth + 1) : t.toht[0] + t.toht[1] * (l - 1);
    // Mana cost in 1/256 of a point.
    case "usmc": return Math.max((t.mana[0] + t.mana[1] * (l - 1)) * 2 ** t.mana[2], t.mana[3] * 256);
    // "…ma" is the same number with the character's mastery applied; there is none here.
    case "edmn": case "enma": return hitShifted(t.emin, t.hs, l);
    case "edmx": case "exma": return hitShifted(t.emax, t.hs, l);
    case "pnma": return hitShifted(t.pmin, t.hs, l);
    case "pxma": return hitShifted(t.pmax, t.hs, l);
    case "edln": return levelSteps(t.elen, l);
  }
  throw NO_VALUE;
}
function tipEval(text, t, l, depth) {
  if (depth > 4) throw NO_VALUE;
  const tok = text.toLowerCase().match(/\d+|[a-z][a-z0-9]*|'[^']*'|<=|>=|==|!=|[-+*\/()?:<>,.]|\S/g) || [];
  let pos = 0;
  const eat = (s) => (tok[pos] === s ? (pos++, true) : false);
  const need = (s) => { if (!eat(s)) throw NO_VALUE; };
  const ternary = () => { const c = compare(); if (!eat("?")) return c; const yes = ternary(); need(":"); const no = ternary(); return c ? yes : no; };
  const compare = () => {
    const a = sum(), op = tok[pos];
    if (!["<=", ">=", "==", "!=", "<", ">"].includes(op)) return a;
    pos++;
    const b = sum();
    return +(op === "<=" ? a <= b : op === ">=" ? a >= b : op === "==" ? a === b : op === "!=" ? a !== b : op === "<" ? a < b : a > b);
  };
  const sum = () => { let v = product(); for (;;) { if (eat("+")) v += product(); else if (eat("-")) v -= product(); else return v; } };
  // The game divides whole numbers and drops the remainder.
  const product = () => { let v = unary(); for (;;) { if (eat("*")) v *= unary(); else if (eat("/")) { const d = unary(); if (!d) throw NO_VALUE; v = Math.trunc(v / d); } else return v; } };
  const unary = () => {
    if (eat("-")) return -unary();
    if (eat("(")) { const v = ternary(); need(")"); return v; }
    const w = tok[pos++];
    if (w === undefined) throw NO_VALUE;
    if (/^\d+$/.test(w)) return +w;
    if (!/^[a-z]/.test(w)) throw NO_VALUE;
    if (!eat("(")) return tipName(w, t, l, depth);
    let v;
    if (w === "min" || w === "max") { const a = ternary(); need(","); const b = ternary(); v = Math[w](a, b); }
    else if (w === "skill" || w === "miss") {
      const name = (tok[pos++] || "").replace(/'/g, ""), what = (need("."), tok[pos++] || "");
      const m = /^par(\d+)$/.exec(what);
      if (w === "miss") { const mis = SKC.missiles[name]; if (!mis) throw NO_VALUE; if (what === "rang") v = mis.rang; else if (m) v = mis.par[m[1] - 1] || 0; else throw NO_VALUE; }
      // The skill naming itself answers in full; another skill is not learned: its level is 0, its fixed parameters are known.
      else if (name === t.key) v = tipName(what, t, l, depth);
      else if (what === "lvl" || what === "blvl") v = 0;
      else if (m && SKC.params[name]) v = SKC.params[name][m[1] - 1] || 0;
      else throw NO_VALUE;
    } else throw NO_VALUE;
    need(")");
    return v;
  };
  const v = ternary();
  if (pos !== tok.length) throw NO_VALUE;
  return v;
}
const TIP_SPEC = /%(\+?)[diu]/g;
// The game shows one decimal and drops the rest: 10.66 yards reads 10.6.
const tipNumber = (v) => String(Math.trunc(v * 10 + (v < 0 ? -1e-6 : 1e-6)) / 10);
// The tooltip lines of a skill: `texts` are the ones that do not change with the level, `rows` the ones that do
// (a label with # for the number, and the number at every level); `used` says which of the skill's own numbers they show.
function tipLines(x) {
  const out = { texts: [], rows: [], used: new Set() }, t = x.tip;
  if (!t) return out;
  for (const [func, a, b, ca, cb] of t.lines) {
    // The mana line is the table's own first row.
    if (ca === "usmc" || ![13, 18, 31, 36, 41, 74, 75, 76].includes(func)) continue;
    const perSecondOrYard = func === 36 || func === 31;
    // Text b is the plural of text a there ("%d second" / "%d seconds"); with %s it is a name to put in.
    let plural = perSecondOrYard && b ? b : a, single = a;
    if (func === 76) plural = single = a.replace("%s", b);
    const specs = (plural.match(TIP_SPEC) || []).length;
    if (!specs) { if (func === 18 && a) out.texts.push(a); continue; }
    const at = (l) => {
      try {
        if (perSecondOrYard) return [tipEval(ca, t, l, 0) / (cb ? tipEval(cb, t, l, 0) || 1 : 1)];
        return [ca, cb].slice(0, specs).map((f) => { if (!f) throw NO_VALUE; return tipEval(f, t, l, 0); });
      } catch (e) { if (e === NO_VALUE) return null; throw e; }
    };
    const vals = Array.from({ length: 40 }, (_, i) => at(i + 1));
    if (vals.some((v) => !v || v.length < specs || v.some((n) => !Number.isFinite(n)))) continue;
    const fill = (tpl, v) => { let k = 0; return tpl.replace(TIP_SPEC, (m, plus) => { const n = v[k++]; return (plus && n >= 0 ? "+" : "") + tipNumber(n); }).replace(/%%/g, "%"); };
    for (const f of [ca, cb]) for (const w of f.match(/[a-z]+/g) || []) out.used.add(w);
    // The same at every level: a plain line. All zeros is a bonus that only another skill gives; nothing to show.
    if (vals.every((v) => String(v) === String(vals[0]))) { if (vals[0].every((n) => n === 0)) continue; out.texts.push(fill(vals[0][0] === 1 ? single : plural, vals[0])); continue; }
    let k = 0;
    const signs = [], label = plural.replace(TIP_SPEC, (m, plus) => { signs[k++] = plus; return "#"; }).replace(/%%/g, "%").replace(/[+]?#\s*-\s*#/, "#");
    out.rows.push({ label, cells: vals.map((v) => v.map((n, i) => (signs[i] && n >= 0 && !i ? "+" : "") + tipNumber(n)).join("–")) });
  }
  return out;
}

const SK_GRID = "repeat(auto-fill, minmax(520px, 1fr))";
const EL = { fire: ["fire", tx("el.fire")], cold: ["cold", tx("el.cold")], ltng: ["ltng", tx("el.ltng")], pois: ["pois", tx("el.pois")], mag: ["mag", tx("el.mag")] };
S.skills = {
  title: tx("sec.skills"), items: DATA.skills, grid: SK_GRID,
  note: tx("skills.note"),
  text: (x) => [x.n, x.en, x.desc, (classByCode.get(x.cls) || {}).n, ...x.syn].join(" "),
  filters() {
    const cls = F("cls", ""), c = classByCode.get(cls);
    return select("cls", tx("f.class"), [["", tx("opt.all")], ...DATA.classes.map((c) => [c.c, c.n])], cls) +
      (c ? seg("tab", [["", tx("skills.allTrees")], ...c.tabs.map((t, i) => [i + 1, t])], F("tab", "")) : "");
  },
  match: (x) => (!F("cls", "") || x.cls === F("cls")) && (!F("cls", "") || !F("tab", "") || x.tab == F("tab")),
  sort: (a, b) => DATA.classes.findIndex((c) => c.c === a.cls) - DATA.classes.findIndex((c) => c.c === b.cls) || a.tab - b.tab || a.row - b.row || a.col - b.col,
  card(x) {
    const c = classByCode.get(x.cls) || { n: x.cls, tabs: [] };
    const rows = [];
    const row = (label, f) => rows.push(`<tr><td>${label}</td>${SK_LV.map((l) => `<td>${f(l - 1)}</td>`).join("")}</tr>`);
    const tip = tipLines(x), shows = (...names) => names.some((n) => tip.used.has(n));
    if (x.mana && !shows("usmc")) row(tx("skills.mana"), (i) => x.mana[i]);
    for (const r of tip.rows) row(esc(r.label), (i) => r.cells[i]);
    // The skill's own numbers stay as rows of their own unless a tooltip line already shows them.
    if (x.emin && !shows("enma", "exma", "edmn", "edmx")) row(`<span class="el-${(EL[x.el] || [x.el])[0]}">${(EL[x.el] || [0, x.el])[1]}</span>`, (i) => `${x.emin[i]}–${x.emax[i]}`);
    if (x.elen && !shows("edln")) row(tx("skills.duration"), (i) => x.elen[i]);
    if (x.pmin && !shows("pnma", "pxma")) row(tx("skills.phys"), (i) => `${x.pmin[i]}–${x.pmax[i]}`);
    if (x.ar && !shows("toht")) row(tx("skills.ar"), (i) => "+" + x.ar[i]);
    return `<div class="card"><h3>${nameHtml(x)}${x.passive ? `<span class="tag">${tx("tag.passive")}</span>` : ""}${x.aura ? `<span class="tag">${tx("tag.aura")}</span>` : ""}</h3>
      <div class="sub">${esc(c.n)} · ${esc(c.tabs[x.tab - 1] || "")} · ${tx("reqLvl", { n: x.lr })}${x.delay ? " · " + tx("skills.delay", { n: x.delay }) : ""}${x.req.length ? " · " + tx("skills.requires", { list: x.req.map((id) => (skillById.get(id) ? link("skills", skillById.get(id).n) : id)).join(", ") }) : ""}</div>
      <div>${esc(x.desc)}</div>${tip.texts.length ? `<ul class="p">${tip.texts.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>` : ""}
      ${rows.length ? `<div class="wrap" style="margin-top:8px;border:0"><table class="mini"><tr><th>${tx("skills.level")}</th>${SK_LV.map((l) => `<th>${l}</th>`).join("")}</tr>${rows.join("")}</table></div>` : ""}
      ${x.syn.length ? `<ul class="p" style="margin-top:8px">${x.syn.map((l, i) => `<li${i ? "" : ' style="color:var(--dim)"'}>${skillLinks(esc(l))}</li>`).join("")}</ul>` : ""}</div>`;
  },
};

const CUBE_FLAG = { mag: tx("cube.flag.mag"), rar: tx("cube.flag.rar"), set: tx("cube.flag.set"), uni: tx("cube.flag.uni"), crf: tx("cube.flag.crf"), tmp: tx("cube.flag.tmp"),
  nor: tx("cube.flag.nor"), hiq: tx("cube.flag.hiq"), low: tx("cube.flag.low"), nos: tx("cube.flag.nos"), sock: tx("cube.flag.sock"), noe: tx("cube.flag.noe"), eth: tx("cube.flag.eth"),
  upg: tx("cube.flag.upg"), bas: tx("cube.flag.bas"), exc: tx("cube.flag.exc"), eli: tx("cube.flag.eli"), mod: tx("cube.flag.mod"), rep: tx("cube.flag.rep"), rch: tx("cube.flag.rch"),
  uns: tx("cube.flag.uns"), rem: tx("cube.flag.rem"), reg: tx("cube.flag.reg") };
const CUBE_SPECIAL = { any: tx("cube.special.any"), useitem: tx("cube.special.useitem"), usetype: tx("cube.special.usetype") };
// Quality flags read better in front of the item ("magic Helm") than in the brackets after it.
const CUBE_QUALITY = new Set(["mag", "rar", "set", "uni", "crf", "tmp", "nor", "hiq", "low"]);
// With the "upg" flag a recipe takes the named base or any higher tier of it: the bases it accepts, lowest first.
function cubeFamily(p) {
  const b = p.item && p.f.includes("upg") && baseByCode.get(p.item);
  if (!b || !b.fam) return [];
  const fam = uniq(b.fam).map((c) => baseByCode.get(c)).filter(Boolean);
  return fam.slice(Math.max(0, fam.indexOf(b)));
}
function cubePart(p) {
  const fam = cubeFamily(p), listed = fam.length > 1;
  const quality = listed ? p.f.filter((f) => CUBE_QUALITY.has(f)).map((f) => CUBE_FLAG[f] + " ").join("") : "";
  const name = listed ? quality + fam.map((b) => link("bases", b.n)).join(" / ") : p.item ? (sockByCode.has(p.item) ? link("socketables", p.n) : esc(cap(p.n))) : p.type ? `<i>${esc(p.n)}</i>` : esc(CUBE_SPECIAL[p.special] || p.n);
  const flags = p.f.filter((f) => !listed || (f !== "upg" && !CUBE_QUALITY.has(f))).map((f) => { const [k, v] = f.split("="); return v === undefined ? CUBE_FLAG[k] || k : k === "pre" ? tx("cube.prefix", { v }) : k === "suf" ? tx("cube.suffix", { v }) : k === "sock" ? tx("cube.sockets", { v }) : f; });
  // Item level of the result: a fixed value, or a share of the character level plus a share of the input item's level.
  const parts = [p.plvl ? tx("cube.plvl", { n: p.plvl }) : "", p.ilvl ? tx("cube.ilvl", { n: p.ilvl }) : ""].filter(Boolean);
  const lvl = [p.lvl ? tx("cube.ilvlFixed", { n: p.lvl }) : "", parts.length ? tx("cube.ilvlFormula", { parts: parts.join(" + ") }) : ""].filter(Boolean);
  return `${p.qty > 1 ? p.qty + " × " : ""}${name}${flags.length || lvl.length ? ` <span class="en" style="margin:0">(${esc([...flags, ...lvl].join(", "))})</span>` : ""}`;
}
const cubeLine = (c) => `${c.in.map(cubePart).join(" + ")}<span class="arrow">→</span>${c.out.map(cubePart).join(" / ")}`;
S.cube = {
  title: tx("sec.cube"), items: DATA.cube,
  text: (x) => [x.n, ...x.in.flatMap((p) => [p.n, ...cubeFamily(p).map((b) => b.n)]), ...x.out.flatMap((p) => [p.n, ...p.p])].join(" "),
  fav: (x) => isFav("cube", x.n),
  card: (x) => `<div class="card"><div>${cubeLine(x)}${star("cube", x.n)}</div>${x.out.map((o) => props(o.p)).join("")}
    <div class="sub" style="margin:6px 0 0">${esc(x.n)}${x.cls ? ` <span class="tag">${esc(x.cls)}</span>` : ""}${x.lad ? ladderTag : ""}</div></div>`,
};

const RES = [["dm", tx("res.dm")], ["ma", tx("res.ma")], ["fi", tx("res.fi")], ["li", tx("res.li")], ["co", tx("res.co")], ["po", tx("res.po")]];
const diff = () => +F("diff", 2);
const resCell = (v) => `<td class="n${v >= 100 ? " imm" : v < 0 ? " weak" : ""}" title="${v >= 100 ? tx("res.immune") : ""}">${v || ""}</td>`;
const MON_FLAG = { undead: tx("mon.flag.undead"), demon: tx("mon.flag.demon"), boss: tx("mon.flag.boss"), primeevil: tx("mon.flag.primeevil") };
S.monsters = {
  title: tx("sec.monsters"), items: DATA.monsters,
  text: (x) => [x.n, x.en, x.baseName, x.f.join(" ")].join(" "),
  filters: () => seg("diff", DIFF.map((d, i) => [i, d]), diff()) +
    select("imm", tx("f.immunity"), [["", "—"], ...RES.map(([k, l]) => [k, tx("mon.immune", { res: l })]), ...RES.map(([k, l]) => ["!" + k, tx("mon.notImmune", { res: l })])], F("imm", "")) +
    select("kind", tx("f.kind"), [["", tx("opt.all")], ["boss", tx("mon.kind.boss")], ["su", tx("mon.kind.su")], ["undead", tx("mon.kind.undead")], ["demon", tx("mon.kind.demon")]], F("kind", "")),
  match(x) {
    const imm = F("imm", ""), kind = F("kind", "");
    if (imm && (imm[0] === "!" ? x.res[imm.slice(1)][diff()] >= 100 : x.res[imm][diff()] < 100)) return false;
    return !kind || (kind === "su" ? !!(x.su || x.sup) : x.f.includes(kind));
  },
  sort: (a, b) => a.lvl[diff()] - b.lvl[diff()] || a.n.localeCompare(b.n),
  note: tx("mon.note"),
  columns: [
    [tx("col.name"), (x) => nameHtml(x, x.su ? "u" : "") + (x.su ? ` <span class="en">${esc(x.baseName)}</span>` : "") + monVariant(x) + x.f.map((f) => `<span class="tag">${MON_FLAG[f] || esc(f)}</span>`).join(""), (x) => x.n],
    [tx("mon.col.lvl"), (x) => x.lvl[diff()], (x) => x.lvl[diff()], 1],
    [tx("mon.col.life"), (x) => { const h = x.hp[diff()]; return h[0] === h[1] ? h[0] : `${h[0]}–${h[1]}`; }, (x) => x.hp[diff()][1], 1],
    ...RES.map(([k, l]) => [l, (x) => x.res[k][diff()], (x) => x.res[k][diff()], 2]),
    [tx("mon.col.areas"), (x) => { const a = (monAreas.get(x.su ? x.id.split(":")[0] : x.id) || [[], [], []])[diff()]; const lair = DATA.areas.find((z) => z.id === (x.su ? x.area : DATA.drops.lairs[x.id])); if (lair) return link("areas", lair.n); return x.su ? "" : a.slice(0, 6).map((z) => link("areas", z.n)).join(", ") + (a.length > 6 ? ` <span class="en">+${a.length - 6}</span>` : ""); }, (x) => 0],
  ],
};

S.areas = {
  title: tx("sec.areas"), items: DATA.areas,
  text: (x) => [x.n, x.en, "act" + x.act, ...[...x.mon, ...x.nmon].map((id) => (monById.get(id) || {}).n)].join(" "),
  filters: () => seg("diff", DIFF.map((d, i) => [i, d]), diff()) + select("act", tx("f.act"), [["", tx("opt.all")], ...[1, 2, 3, 4, 5].map((a) => [a, a])], F("act", "")) + number("lvl", tx("f.areaLevelMin"), F("lvl", "")),
  match: (x) => (!F("act", "") || x.act == F("act")) && (!F("lvl", "") || x.lvl[diff()] >= +F("lvl")),
  sort: (a, b) => a.id - b.id,
  note: tx("areas.note"),
  columns: [
    [tx("areas.col.area"), (x) => nameHtml(x) + (x.wp ? `<span class="tag">${tx("tag.waypoint")}</span>` : ""), (x) => x.n], [tx("areas.col.act"), (x) => x.act, (x) => x.act, 1],
    ...DIFF.map((d, i) => [d, (x) => (x.lvl[i] >= 85 ? `<b class="var">${x.lvl[i]}</b>` : num(x.lvl[i])), (x) => x.lvl[i], 1]),
    [tx("areas.col.monsters"), (x) => uniq(diff() ? x.nmon : x.mon).map((id) => monById.get(id)).filter(Boolean).map((m) => {
      const imm = RES.filter(([k]) => m.res[k][diff()] >= 100).map(([, l]) => l);
      return link("monsters", m.id, m.n) + (imm.length ? ` <span class="en imm" style="margin:0;font-weight:400">${imm.join(", ")}</span>` : "");
    }).join(" · "), (x) => 0],
  ],
};

S.tables = {
  title: tx("sec.tables"), items: [],
  render() {
    const xp = DATA.tables.xp.filter((r) => r[0] > 0);
    const th = (key) => `<th class="n">${tx(key)}</th>`;
    return `<h2>${tx("tables.classes")}</h2><div class="wrap"><table><tr><th>${tx("tables.class")}</th>${["tables.str", "tables.dex", "tables.ene", "tables.vit", "tables.lifeLvl", "tables.lifeVit", "tables.manaLvl", "tables.manaEne", "tables.pointsLvl"].map(th).join("")}<th>${tx("tables.skillTrees")}</th></tr>
      ${DATA.classes.map((c) => `<tr><td>${nameHtml(c)}</td><td class="n">${c.base.str}</td><td class="n">${c.base.dex}</td><td class="n">${c.base.int}</td><td class="n">${c.base.vit}</td><td class="n">${c.gain.life_lvl}</td><td class="n">${c.gain.life_vit}</td><td class="n">${c.gain.mana_lvl}</td><td class="n">${c.gain.mana_enr}</td><td class="n">${c.gain.stat_lvl}</td><td>${c.tabs.map((t, i) => `<a data-go="skills" data-q="" data-cls="${c.c}" data-tab="${i + 1}">${esc(t)}</a>`).join(", ")}</td></tr>`).join("")}</table></div>
      <h2>${tx("tables.difficulties")}</h2><div class="wrap"><table><tr><th>${tx("tables.difficulty")}</th>${["tables.resPenalty", "tables.xpLoss", "tables.leech", "tables.static"].map(th).join("")}</tr>
      ${DATA.tables.difficulty.map((d, i) => `<tr><td>${esc(DIFF[i] || d.n)}</td><td class="n">${d.res}</td><td class="n">${d.xp_loss}</td><td class="n">${d.leech_life}</td><td class="n">${d.static}</td></tr>`).join("")}</table></div>
      <h2>${tx("tables.experience")}</h2><div class="wrap" style="max-width:520px"><table><tr>${["tables.level", "tables.totalXp", "tables.toNext"].map(th).join("")}<th class="n" title="${tx("tables.multiplier.title")}">${tx("tables.multiplier")}</th></tr>
      ${xp.map((r, i) => `<tr><td class="n">${r[0]}</td><td class="n">${fmtNum(r[1])}</td><td class="n">${xp[i + 1] ? fmtNum(xp[i + 1][1] - r[1]) : ""}</td><td class="n">${r[2] ? (r[2] / 1024 * 100).toFixed(2) + "%" : ""}</td></tr>`).join("")}</table></div>`;
  },
};

// ---------- my character: what is owned, what is tracked, what can be made ----------
const isRune = (code) => /^r\d\d$/.test(code);
const RUNE_CODES = DATA.socketables.filter((x) => x.t === "rune").map((x) => x.c).sort();
// Cube upgrades: rune -> { to, qty, gem } ("3 × Tal → Ral", from Thul up with a gem).
const runeUp = new Map();
for (const c of DATA.cube) {
  const from = c.in.find((p) => p.item && isRune(p.item) && p.qty > 1), out = c.out[0];
  const gem = c.in.find((p) => p !== from);
  if (!from || c.in.length > 2 || c.out.length !== 1 || !out.item || !isRune(out.item) || (gem && !gem.item)) continue;
  runeUp.set(from.item, { to: out.item, qty: from.qty, gem: gem ? gem.item : null });
}
const POOLS = OWN ? uniq(OWN.characters.map((c) => c.pool)) : [];
const poolName = (pool) => tx(`pool.${/hardcore/i.test(pool) ? "hardcore" : "softcore"}${/^modern/i.test(pool) ? "" : "Classic"}`);
const poolLabel = (pool) => `${poolName(pool)}: ${OWN.characters.filter((c) => c.pool === pool).map((c) => c.character.name).join(", ")}`;
// The character picked in the header (most recently played first): the whole page shows its items and its tracked list.
// Its shared stash names the item pool. (Browser storage may be unavailable: the page then just does not remember.)
let charName = D2Store.character();
const curChar = () => OWN.characters.find((c) => c.character.name === charName) || OWN.characters[0];
const curPool = () => curChar().pool;
const poolCache = new Map();
// Everything the characters of a pool and their shared stash hold, with rune/gem counts.
function poolOf(pool) {
  if (poolCache.has(pool)) return poolCache.get(pool);
  const items = [];
  for (const c of OWN.characters.filter((c) => c.pool === pool)) {
    for (const k of ["equipped", "belt", "inventory", "cube", "stash", "other"]) for (const i of c[k] || []) items.push({ i, owner: c.character.name, where: k });
    for (const i of (c.mercenary || {}).items || []) items.push({ i, owner: c.character.name, where: "mercenary" });
  }
  for (const st of OWN.stashes.filter((x) => x.file === pool)) for (const t of st.tabs) for (const i of t.items) items.push({ i, owner: tx("place.sharedStash"), where: t.kind === "materials" ? tx("place.materials") : tx("place.tab", { n: t.tab }) });
  const have = new Map();
  for (const { i } of items) have.set(i.code, (have.get(i.code) || 0) + (i.quantity || 1));
  const level = Math.max(0, ...OWN.characters.filter((c) => c.pool === pool).map((c) => c.character.level));
  const p = { items, have, level, plans: new Map(), own: new Map() };
  poolCache.set(pool, p);
  return p;
}
// Which runes of a runeword are on hand, which can be cubed up from lower ones, and which are missing.
function runePlan(rw, pool) {
  if (pool.plans.has(rw)) return pool.plans.get(rw);
  const need = new Map();
  for (const r of rw.runes) need.set(r, (need.get(r) || 0) + 1);
  // Upwards: the most of each rune obtainable once every lower need is served and the surplus is cubed up.
  const got = new Map(), missing = [];
  let carry = 0;
  for (const c of RUNE_CODES) {
    const avail = (pool.have.get(c) || 0) + carry, n = need.get(c) || 0, up = runeUp.get(c);
    if (avail < n) missing.push([c, n - avail]);
    got.set(c, Math.min(avail, n));
    carry = up ? Math.floor(Math.max(0, avail - n) / up.qty) : 0;
  }
  // Downwards: only the upgrades that are actually needed.
  const steps = [], gems = new Map();
  let consumed = 0;
  for (const c of [...RUNE_CODES].reverse()) {
    const make = Math.max(0, got.get(c) + consumed - (pool.have.get(c) || 0));
    const from = RUNE_CODES[RUNE_CODES.indexOf(c) - 1], up = runeUp.get(from);
    consumed = 0;
    if (make > 0 && up) {
      steps.unshift({ from, to: c, uses: make * up.qty, makes: make, gem: up.gem });
      if (up.gem) gems.set(up.gem, (gems.get(up.gem) || 0) + make);
      consumed = make * up.qty;
    }
  }
  const noGems = [...gems].filter(([g, n]) => (pool.have.get(g) || 0) < n).map(([g, n]) => [g, n - (pool.have.get(g) || 0)]);
  const lack = missing.reduce((a, [, n]) => a + n, 0);
  // A rune is "cubed" when part of what the runeword needs comes out of an upgrade.
  const cubed = new Set(steps.filter((x) => need.has(x.to)).map((x) => x.to));
  const plan = { missing, lack, steps, noGems, cubed, status: lack ? 2 : steps.length ? 1 : 0 };
  pool.plans.set(rw, plan);
  return plan;
}
// Owned items a runeword could go into: right type, plain quality, and the exact socket count
// (already socketed and empty, or unsocketed and due to get that many from Larzuk).
function runewordBases(rw, pool) {
  const n = rw.runes.length, out = [];
  for (const o of pool.items) {
    const i = o.i, b = baseByCode.get(i.code);
    if (!b || b.k === "misc" || i.runeword || !/^(normal|superior)$/.test(i.quality) || !fitsTypes(b.ts, rw.it, rw.et)) continue;
    if (i.sockets === n && !(i.socketed || []).length) out.push({ ...o, how: "" });
    else if (!i.sockets && i.item_level && b.sock[i.item_level <= 25 ? 0 : i.item_level <= 40 ? 1 : 2] === n) out.push({ ...o, how: "Larzuk" });
  }
  return out;
}
const sockName = (c) => (sockByCode.get(c) ? sockByCode.get(c).n : c);
const WHERE = { equipped: tx("place.equipped"), inventory: tx("place.inventory"), stash: tx("place.stash"), cube: tx("place.cube"), belt: tx("place.belt"), other: tx("place.other"), mercenary: tx("place.mercenary") };
const placeOf = (o) => (o.owner === curChar().character.name ? WHERE[o.where] || o.where : `${o.owner}, ${WHERE[o.where] || o.where}`);
// What the pool of the selected character holds of one reference entry. A base counts only as a plain item, the kind a runeword goes into.
function ownedOf(kind, x) {
  if (!HAS) return [];
  const pool = poolOf(curPool()), key = kind + ":" + (kind === "base" || kind === "sock" ? x.c : x.n);
  if (!pool.own.has(key)) pool.own.set(key, pool.items.filter(({ i }) =>
    kind === "runeword" ? i.runeword === x.n : kind === "unique" || kind === "set" ? i.quality === kind && i.name === x.n :
    kind === "base" ? i.code === x.c && !i.runeword && /^(normal|superior)$/.test(i.quality) : i.code === x.c));
  return pool.own.get(key);
}
const countOf = (list) => list.reduce((a, o) => a + (o.i.quantity || 1), 0);
// "✓ have 3 — stash · shared stash, tab 2 ×2"
function haveHtml(list, verb) {
  if (!list.length) return "";
  const by = new Map();
  for (const o of list) by.set(placeOf(o), (by.get(placeOf(o)) || 0) + (o.i.quantity || 1));
  return `<div class="have">${tx(verb === "made" ? "have.made" : "have.have", { count: countOf(list) })}<span class="en">${esc([...by].map(([p, k]) => (k > 1 && by.size > 1 ? `${p} ×${k}` : p)).join(" · "))}</span></div>`;
}
const baseItemText = (i) => `${cap(i.name)}${i.ethereal ? ", " + tx("tag.ethereal") : ""} · ${i.sockets ? `${tx("sockets", { count: i.sockets })}${(i.socketed || []).length ? ` (${tx("item.filled")})` : ""}` : tx("item.noSockets")}${i.item_level ? " · " + tx("ilvl", { n: i.item_level }) : ""}`;

// ---------- tracked: what the selected character keeps an eye on, kept in the browser ----------
// Kept per character by ids that do not change with the language (see storage.js): the table name of a runeword,
// unique or set item (`k`), the code of a base, rune or gem, the description of a cube recipe.
const FAV_KINDS = ["runeword", "unique", "set", "base", "sock", "cube"].map((k) => [k, tx("kind." + k)]);
let FAVS = D2Store.tracked();
const favsOf = (kind) => (HAS && (FAVS[curChar().character.name] || {})[kind]) || [];
const isFav = (kind, id) => favsOf(kind).includes(id);
function toggleFav(kind, id) {
  const mine = (FAVS[curChar().character.name] = FAVS[curChar().character.name] || {}), list = (mine[kind] = mine[kind] || []), at = list.indexOf(id);
  if (at < 0) list.push(id); else list.splice(at, 1);
  D2Store.setTracked(FAVS);
}
// The tracking toggle: a bookmark after an entry's name (and its badges), filled while tracked.
const bookmarkSvg = (filled) => `<svg class="bm" viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 3.5h11v17l-5.5-3.8-5.5 3.8z" fill="${filled ? "currentColor" : "none"}" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/></svg>`;
function star(kind, id) {
  if (!HAS) return "";
  const on = isFav(kind, id), who = esc(curChar().character.name), title = tx(on ? "fav.on.title" : "fav.off.title", { name: who });
  return `<button class="fav${on ? " on" : ""}" data-fav="${kind}" data-id="${esc(id)}" title="${title}" aria-label="${title}">${bookmarkSvg(on)}</button>`;
}

// ---------- character sheet ----------
const SLOTS = [["head", tx("slot.head"), ["head"]], ["amulet", tx("slot.amulet"), ["neck"]], ["body", tx("slot.body"), ["tors"]], ["right_hand", tx("slot.rightHand"), ["rarm", "larm"]], ["left_hand", tx("slot.leftHand"), ["rarm", "larm"]],
  ["gloves", tx("slot.gloves"), ["glov"]], ["belt", tx("slot.belt"), ["belt"]], ["boots", tx("slot.boots"), ["feet"]], ["right_ring", tx("slot.ring1"), ["rrin", "lrin"]], ["left_ring", tx("slot.ring2"), ["rrin", "lrin"]]];
const QUALITY_CLASS = { unique: "u", set: "s", magic: "m", rare: "var", craft: "r" };
const isCharm = (i) => { const b = baseByCode.get(i.code); return !!b && b.ts.includes("char") && i.identified; };
// Stats whose parameter says what they apply to (a class, a skill tab, a skill).
const KEYED = new Set(["item_addclassskills", "item_addskill_tab", "item_singleskill", "item_nonclassskill"]);
// The game's diminishing-returns curve, with its integer rounding.
const diminishing = (lvl, a, b) => Math.floor(Math.floor((110 * lvl) / (lvl + 6)) * (b - a) / 100) + a;
// Everything the sheet shows for a character.
function sheetOf(c) {
  const ch = c.character, cls = classByCode.get(ch.class_code) || DATA.classes[0], classIndex = DATA.classes.indexOf(cls);
  const worn = SLOTS.map(([slot]) => c.equipped.find((i) => i.location.slot === slot) || null);
  const charms = c.inventory.filter(isCharm);
  const T = new Map();
  const add = (k, v) => T.set(k, (T.get(k) || 0) + v);
  const get = (k) => T.get(k) || 0;
  function addStats(stats, local) {
    for (const st of stats || []) {
      const [name, param, value] = Array.isArray(st) ? st : [st.name, st.param || 0, st.value];
      const per = DATA.perlevel[name];
      if (per) { if (per[2] === "2") add(per[1], (value * ch.level) >> per[0]); continue; }
      // An armor piece's own defense bonuses are already in its defense value.
      if (local && (name === "armorclass" || name === "item_armor_percent")) continue;
      add(KEYED.has(name) ? name + ":" + param : name, value);
    }
  }
  let defense = 0;
  const sets = new Map();
  for (const i of worn.filter(Boolean)) {
    addStats(i.stats, i.defense != null);
    defense += i.defense || 0;
    if (i.set) sets.set(i.set, (sets.get(i.set) || 0) + 1);
  }
  for (const i of charms) addStats(i.stats, false);
  const setNotes = [];
  for (const [name, count] of sets) {
    for (const i of worn.filter((i) => i && i.set === name)) for (const b of i.set_bonuses || []) if (b.items_required <= count) addStats(b.stats, false);
    const def = DATA.sets.find((x) => x.n === name);
    if (!def) continue;
    for (const part of def.partial) if (part.n <= count) addStats(part.st, false);
    if (count >= def.items.length) addStats(def.fst, false);
    setNotes.push(tx("sheet.setNote", { name, count, total: def.items.length }));
  }
  // Skills: points spent plus what the gear adds.
  const points = new Map(c.character.skills.map((x) => [x.id, x.level]));
  const skills = DATA.skills.filter((x) => x.cls === ch.class_code).map((x) => {
    const base = points.get(x.id) || 0;
    const plus = get("item_allskills") + get("item_addclassskills:" + classIndex) + get(`item_addskill_tab:${classIndex * 8 + x.tab - 1}`) + get("item_singleskill:" + x.id) + Math.min(3, get("item_nonclassskill:" + x.id));
    return { x, base, plus, level: base ? base + plus : get("item_nonclassskill:" + x.id) ? plus : 0 };
  });
  const passives = [];
  for (const sk of skills) {
    if (!sk.level || !sk.x.pas) continue;
    for (const [stat, kind, a, b] of sk.x.pas) {
      const v = kind === "ln" ? a + (sk.level - 1) * b : diminishing(sk.level, a, b);
      passives.push({ sk, stat, v });
      if (!sk.x.pit) add(stat, v);
    }
  }
  const attr = (k, base) => ({ base, gear: get(k), total: base + get(k) });
  const A = { str: attr("strength", ch.strength), dex: attr("dexterity", ch.dexterity), vit: attr("vitality", ch.vitality), ene: attr("energy", ch.energy) };
  const life = Math.floor((ch.base_life + A.vit.gear * cls.gain.life_vit + get("maxhp")) * (100 + get("item_maxhp_percent")) / 100);
  const mana = Math.floor((ch.base_mana + A.ene.gear * cls.gain.mana_enr + get("maxmana")) * (100 + get("item_maxmana_percent")) / 100);
  const questRes = ((c.quests || {}).rewards || {}).resist_all || 0;
  const res = {};
  for (const [k, stat] of [["fi", "fire"], ["co", "cold"], ["li", "light"], ["po", "poison"]]) {
    // Scrolls of Resistance already read (Prison of Ice, once per difficulty).
    const cap = Math.min(95, 75 + get(`max${stat}resist`)), raw = get(stat + "resist") + questRes;
    res[k] = { raw, cap, by: DATA.tables.difficulty.map((d) => Math.min(cap, raw + d.res)) };
  }
  defense = Math.floor((defense + get("armorclass") + Math.floor(A.dex.total / 4)) * (100 + get("skill_armor_percent")) / 100);
  return { c, ch, cls, worn, charms, get, A, life, mana, res, defense, skills, passives, setNotes };
}
const RES_ROWS = [["fi", tx("sheet.res.fire"), "fire"], ["co", tx("sheet.res.cold"), "cold"], ["li", tx("sheet.res.lightning"), "ltng"], ["po", tx("sheet.res.poison"), "pois"]];
const SHEET_STATS = [
  ["stat.fcr", "item_fastercastrate", "%", 1], ["stat.fhr", "item_fastergethitrate", "%", 1], ["stat.ias", "item_fasterattackrate", "%", 1],
  ["stat.frw", "item_fastermovevelocity", "%", 1], ["stat.frwSkills", "velocitypercent", "%"], ["stat.fbr", "item_fasterblockrate", "%"],
  ["stat.mf", "item_magicbonus", "%", 1], ["stat.gf", "item_goldbonus", "%"], ["stat.ll", "lifedrainmindam", "%"], ["stat.ml", "manadrainmindam", "%"],
  ["stat.pdr", "damageresist", "%"], ["stat.dr", "normal_damage_reduction", ""], ["stat.mdr", "magic_damage_reduction", ""], ["stat.mres", "magicresist", "%"],
  ["stat.cb", "item_crushingblow", "%"], ["stat.ds", "item_deadlystrike", "%"], ["stat.ow", "item_openwounds", "%"],
  ["stat.ar", "tohit", ""], ["stat.arBonus", "item_tohit_percent", "%"], ["stat.regen", "hpregen", ""], ["stat.lifeKill", "item_healafterkill", ""], ["stat.manaKill", "item_manaafterkill", ""],
].map(([key, ...rest]) => [tx(key), ...rest]);
const PASSIVE_LABEL = { passive_mastery_melee_th: tx("passive.ar"), passive_mastery_melee_dmg: tx("passive.dmg"), passive_mastery_melee_crit: tx("passive.crit"),
  passive_mastery_throw_th: tx("passive.ar"), passive_mastery_throw_dmg: tx("passive.dmg"), passive_mastery_throw_crit: tx("passive.crit"), skill_pierce: tx("passive.pierce"),
  skill_passive_staminapercent: tx("passive.stamina"), skill_armor_percent: tx("passive.defense"), velocitypercent: tx("passive.runWalk"), manarecoverybonus: tx("passive.manaRegen"),
  passive_fire_mastery: tx("passive.fire"), passive_ltng_mastery: tx("passive.ltng"), passive_cold_pierce: tx("passive.coldPierce") };
const DIFF_KEY = ["normal", "nightmare", "hell"];
// Quest rewards: what is already banked, what is waiting to be claimed, what is still to earn.
function questsHtml(c) {
  const q = c.quests;
  if (!q) return "";
  const r = q.rewards, diffName = (d) => DIFF[DIFF_KEY.indexOf(d)] || d;
  const ready = r.open.filter((o) => o.status === "reward_pending");
  const todo = r.open.filter((o) => o.status !== "reward_pending");
  const respec = q.difficulties.filter((d) => d.respec === "available").map((d) => diffName(d.difficulty));
  const progress = q.difficulties.map((d) => `${diffName(d.difficulty)} ${d.quests.filter((x) => x.status === "done").length}/${d.quests.length}`).join(" · ");
  const byDiff = DIFF_KEY.map((d) => [d, todo.filter((o) => o.difficulty === d)]).filter(([, list]) => list.length);
  // Older dumps carry only the English texts.
  const reward = (o) => (o.reward_id ? tx("reward." + o.reward_id) : o.reward), quest = (o) => o.name || o.quest;
  return `<h2>${tx("quests.title")}</h2><div class="card">
    <div>${tx("quests.banked", { res: r.resist_all, skill: r.skill_points_earned, skillTotal: r.skill_points_earned + r.skill_points_left, stat: r.stat_points_earned, statTotal: r.stat_points_earned + r.stat_points_left })} <span class="en">${tx("quests.done", { list: esc(progress) })}</span></div>
    ${r.unread_resist_scrolls ? `<div class="var">${tx("quests.scrolls", { count: r.unread_resist_scrolls })}</div>` : ""}
    ${ready.length || respec.length ? `<h4>${tx("quests.ready")}</h4>${ready.map((o) => `<div><span class="weak">${esc(reward(o))}</span> <span class="en">${esc(quest(o))}, ${esc(diffName(o.difficulty))}</span></div>`).join("")}${respec.length ? `<div><span class="weak">${tx("quests.respec")}</span> <span class="en">${esc(respec.join(", "))}</span></div>` : ""}` : ""}
    ${byDiff.length ? `<details style="margin-top:8px"><summary><span class="en" style="margin:0">${tx("quests.todo", { count: todo.length })}</span></summary>${byDiff.map(([d, list]) => `<div><span class="en" style="margin:0">${esc(diffName(d))}:</span> ${list.map((o) => `${esc(reward(o))} <span class="en" style="margin:0">(${esc(quest(o))})</span>`).join(" · ")}</div>`).join("")}</details>` : ""}</div>`;
}
// Where a tracked entry stands: owned, buildable, or still to find.
function trackStatus(kind, def) {
  const owned = ownedOf(kind, def), pool = poolOf(curPool());
  if (kind === "cube") return cubeLine(def);
  if (kind === "sock") return (owned.length ? haveHtml(owned) : `<span class="imm">${tx("none")}</span>`) + ` <span class="en" style="margin:0">${link("drops", def.n, tx("link.whereDrops"))}</span>`;
  if (kind === "base") return owned.length ? owned.map((o) => `<div><span class="weak">${esc(baseItemText(o.i))}</span> <span class="en">${esc(placeOf(o))}</span></div>`).join("") : `<span class="imm">${tx("none")}</span>${dropHint("base", def.n)}`;
  if (owned.length) return haveHtml(owned, kind === "runeword" ? "made" : "have");
  if (kind === "runeword") {
    const plan = runePlan(def, pool), bases = runewordBases(def, pool);
    const runes = plan.lack ? `<span class="imm">${tx("track.missing")}</span> ${plan.missing.map(([r, n]) => `${n} × ${link("drops", sockName(r))}`).join(", ")}` : plan.steps.length ? `<span class="var">${tx("rw.runesViaCube")}</span>` : `<span class="weak">${tx("rw.runesReady")}</span>`;
    const base = bases.length ? `<span class="weak">${tx("track.base", { name: esc(cap(bases[0].i.name)) })}${bases[0].how ? ` (${tx("rw.larzuk")})` : ""}</span>` : `<span class="imm">${tx("track.noBase")}</span> <span class="en" style="margin:0">${esc(typeList(def.it))}, ${tx("sockets", { count: def.runes.length })}</span>`;
    return `${runes} · ${base}`;
  }
  const b = baseByCode.get(def.c);
  if (def.sp === false) return `<span class="imm">${tx("track.doesNotDrop")}</span>`;
  return `<span class="imm">${tx("track.toFind")}</span> <span class="en">${b ? esc(cap(b.n)) + ", " : ""}${tx("qlvl", { n: def.ql })}${kind === "set" ? ", " + esc(cap(def.set)) : ""}</span>${dropHint(kind, def.n)}`;
}
const FAV_DEF = {
  runeword: (id) => DATA.runewords.find((x) => x.k === id), unique: (id) => DATA.uniques.find((x) => x.k === id), set: (id) => setItems.find((x) => x.k === id),
  base: (id) => baseByCode.get(id), sock: (id) => sockByCode.get(id), cube: (id) => DATA.cube.find((x) => x.n === id),
};
const FAV_SEC = { runeword: "runewords", unique: "uniques", set: "sets", base: "bases", sock: "socketables", cube: "cube" };
const FAV_CLASS = { runeword: "w", unique: "u", set: "s", sock: "r" };
function trackedHtml() {
  const rows = FAV_KINDS.flatMap(([kind, label]) => favsOf(kind).map((id) => {
    const def = FAV_DEF[kind](id);
    // An entry the game data no longer has (another language, a patch) stays listed so it can be removed.
    if (!def) return `<tr><td><span class="en" style="margin:0">${esc(id)}</span>${star(kind, id)}</td><td>${label}</td><td><span class="en" style="margin:0">${tx("track.notInData")}</span></td></tr>`;
    const name = kind === "cube" ? `<span class="en" style="margin:0">${esc(def.n)}</span>` : `<a data-go="${FAV_SEC[kind]}" data-q="${esc(def.n)}" class="${FAV_CLASS[kind] || ""}">${esc(cap(def.n))}</a>`;
    return `<tr><td>${iconHtml(def.ic, "s", spoilerId(kind, def), def)}${name}${star(kind, id)}</td><td>${label}</td><td>${trackStatus(kind, def)}</td></tr>`;
  }));
  const tools = `<button class="planbtn" id="fav-export">${tx("track.export")}</button> <label class="planbtn" style="cursor:pointer">${tx("track.import")}<input type="file" id="fav-import" accept="application/json,.json" hidden></label>`;
  return `<h2>${tx("track.title")} ${tools}</h2>
    <p class="note">${rows.length ? "" : tx("track.empty") + " "}${tx("track.note", { icon: bookmarkSvg(false) })}</p>
    ${rows.length ? `<div class="wrap"><table class="gear tracked-list"><thead><tr><th>${tx("track.col.tracked")}</th><th>${tx("col.kind")}</th><th>${tx("track.col.status")}</th></tr></thead><tbody>${rows.join("")}</tbody></table></div>` : ""}`;
}
// Runes and gems of the pool, and Larzuk's unused socket rewards.
function onHandHtml() {
  const pool = poolOf(curPool());
  const chips = (codes) => codes.filter((c) => pool.have.get(c)).map((c) => `${link("socketables", sockName(c))} <b>×${pool.have.get(c)}</b>`).join(" · ");
  const gems = DATA.socketables.filter((x) => x.t !== "rune").map((x) => x.c);
  const larzuk = OWN.characters.filter((c) => c.pool === curPool()).flatMap((c) => ((c.quests || {}).rewards || { open: [] }).open.filter((o) => o.quest === "Siege on Harrogath" && o.status === "reward_pending").map((o) => `${c.character.name} (${DIFF[DIFF_KEY.indexOf(o.difficulty)] || o.difficulty})`));
  return `<h2>${tx("onHand.title")}</h2><div class="card">${larzuk.length ? `<div style="margin-bottom:8px"><span class="weak">${tx("onHand.larzuk")}</span> ${esc(larzuk.join(", "))}</div>` : ""}<h4 style="margin-top:0">${tx("onHand.runes")}</h4><div>${chips(RUNE_CODES) || tx("none")}</div>
    <h4>${tx("onHand.gems")}</h4><div>${chips(gems) || tx("none")}</div><div class="sub" style="margin:8px 0 0">${tx("onHand.shared", { pool: esc(poolLabel(curPool())) })}</div></div>`;
}
function renderSheet() {
  const c = curChar(), sh = sheetOf(c), ch = sh.ch;
  const unmet = (i) => [i.required_level > ch.level ? tx("sheet.needLevel", { n: i.required_level }) : "", i.required_strength > sh.A.str.total ? tx("sheet.needStr", { n: i.required_strength }) : "", i.required_dexterity > sh.A.dex.total ? tx("sheet.needDex", { n: i.required_dexterity }) : ""].filter(Boolean);
  const itemHtml = (i) => `<details><summary><span class="${i.runeword ? "w" : QUALITY_CLASS[i.quality] || ""}">${esc(cap(i.name))}</span>${i.name !== i.base_name ? ` <span class="en">${esc(cap(i.base_name))}</span>` : ""}${i.ethereal ? etherealTag : ""}${i.defense != null ? `<span class="en">${tx("sheet.def", { n: i.defense })}</span>` : ""}${i.one_hand_damage ? `<span class="en">${tx("sheet.dmg", { d: i.one_hand_damage.join("–") })}</span>` : i.two_hand_damage ? `<span class="en">${tx("sheet.dmg2h", { d: i.two_hand_damage.join("–") })}</span>` : ""}</summary><div class="exp-row">${iconHtml(i.icon, "l", false)}<div class="exp-body">${props(i.properties)}</div></div></details>`;
  const gear = SLOTS.map(([, label], n) => {
    const i = sh.worn[n], lacks = i ? unmet(i) : [];
    return `<tr><td>${label}</td><td>${i ? itemHtml(i) : `<span class="en" style="margin:0">${tx("sheet.empty")}</span>`}</td>
      <td>${lacks.length ? `<span class="imm" title="${tx("sheet.unmet.title")}">${tx("sheet.needs", { list: lacks.join(", ") })}</span>` : i && (i.required_level || i.required_strength || i.required_dexterity) ? `<span class="en" style="margin:0">${[i.required_level ? tx("lvl", { n: i.required_level }) : "", i.required_strength ? tx("sheet.reqStr", { n: i.required_strength }) : "", i.required_dexterity ? tx("sheet.reqDex", { n: i.required_dexterity }) : ""].filter(Boolean).join(" · ")}</span>` : ""}</td></tr>`;
  }).join("");
  const attrs = ["str", "dex", "vit", "ene"].map((k) => `<tr><td>${tx("attr." + k)}</td><td class="n">${sh.A[k].base}</td><td class="n">${sh.A[k].gear ? "+" + sh.A[k].gear : ""}</td><td class="n"><b>${sh.A[k].total}</b></td></tr>`).join("");
  const resRows = RES_ROWS.map(([k, l, el]) => `<tr><td class="el-${el}">${l}</td>${sh.res[k].by.map((v) => `<td class="n ${v < 0 ? "imm" : v >= sh.res[k].cap ? "weak" : ""}">${v}%</td>`).join("")}<td class="n">${sh.res[k].cap}%</td><td class="n">${sh.res[k].raw}</td></tr>`).join("");
  const stats = SHEET_STATS.filter(([, k, , always]) => always || sh.get(k)).map(([l, k, suffix]) => `<tr><td>${l}</td><td class="n">${sh.get(k)}${suffix}</td></tr>`).join("");
  const skillRows = sh.skills.filter((x) => x.level || x.base).sort((a, b) => a.x.tab - b.x.tab || a.x.row - b.x.row || a.x.col - b.x.col).map((x) => {
    const fx = sh.passives.filter((p) => p.sk === x);
    const fxText = fx.length ? `${uniq(fx.map((p) => p.v)).length === 1 && fx.length > 1 ? `+${fx[0].v}% ${fx.length === 4 ? tx("sheet.allRes") : ""}` : fx.map((p) => `${p.v > 0 ? "+" : ""}${p.v}${PASSIVE_LABEL[p.stat] || " " + p.stat.replace(/^passive_mastery_|^passive_|^skill_|^item_/, "").replace(/_/g, " ")}`).join(", ")}${x.x.pit ? " — " + tx("sheet.withType", { type: typeName(x.x.pit) }) : ""}` : "";
    return `<tr><td>${link("skills", x.x.n)} <span class="en">${esc(sh.cls.tabs[x.x.tab - 1] || "")}</span></td><td class="n">${x.base}</td><td class="n">${x.plus ? "+" + x.plus : ""}</td><td class="n"><b>${x.level}</b></td><td><span class="en" style="margin:0">${esc(fxText)}</span></td></tr>`;
  }).join("");
  const pts = [ch.unspent_stat_points ? tx("sheet.statPoints", { count: ch.unspent_stat_points }) : "", ch.unspent_skill_points ? tx("sheet.skillPoints", { count: ch.unspent_skill_points }) : ""].filter(Boolean);
  return `<p class="note"><b style="color:var(--text)">${esc(ch.name)}</b> — ${tx("sheet.note", { class: esc(ch.class), level: ch.level })}</p>
  ${pts.length ? `<p class="note"><span class="var">${tx("sheet.unspent", { list: pts.join(", ") })}</span></p>` : ""}${questsHtml(c)}
  <h2>${tx("sheet.gear")}</h2>
  <div class="wrap"><table class="gear worn"><thead><tr><th>${tx("sheet.col.slot")}</th><th>${tx("sheet.col.item")}</th><th>${tx("sheet.col.requires")}</th></tr></thead><tbody>${gear}</tbody></table></div>
  ${sh.charms.length ? `<p class="count" style="margin-top:8px">${tx("sheet.charms", { list: sh.charms.map((i) => `<span title="${esc((i.properties || []).join("\n").replace(SKILL_MARKS, ""))}">${esc(cap(i.name))}</span>`).join(" · ") })}</p>` : ""}
  ${sh.setNotes.length ? `<p class="count">${tx("sheet.sets", { list: esc(sh.setNotes.join("; ")) })}</p>` : ""}
  <div class="sheet">
    <div><h2>${tx("sheet.attributes")}</h2><div class="wrap"><table><tr><th></th><th class="n">${tx("sheet.col.base")}</th><th class="n">${tx("sheet.col.gear")}</th><th class="n">${tx("sheet.col.total")}</th></tr>${attrs}
      <tr><td>${tx("sheet.life")}</td><td class="n">${ch.base_life}</td><td></td><td class="n"><b>${sh.life}</b></td></tr>
      <tr><td>${tx("sheet.mana")}</td><td class="n">${ch.base_mana}</td><td></td><td class="n"><b>${sh.mana}</b></td></tr>
      <tr><td>${tx("sheet.defense")}</td><td></td><td></td><td class="n"><b>${sh.defense}</b></td></tr></table></div></div>
    <div><h2>${tx("sheet.resistances")}</h2><div class="wrap"><table><tr><th></th>${DIFF.map((d) => `<th class="n">${esc(d)}</th>`).join("")}<th class="n">${tx("sheet.col.cap")}</th><th class="n" title="${tx("sheet.col.sum.title")}">${tx("sheet.col.sum")}</th></tr>${resRows}</table></div>
      <p class="count" style="margin-top:6px">${sh.get("item_cannotbefrozen") ? `<span class="weak">${tx("sheet.cannotFreeze")}</span>` : `<span class="imm">${tx("sheet.canFreeze")}</span>`}${sh.get("item_halffreezeduration") ? " · " + tx("sheet.halfFreeze") : ""}</p></div>
    <div><h2>${tx("sheet.other")}</h2><div class="wrap"><table>${stats}</table></div></div>
  </div>
  <h2>${tx("sheet.skills")}</h2><div class="wrap"><table><thead><tr><th>${tx("sheet.col.skill")}</th><th class="n">${tx("sheet.col.points")}</th><th class="n">${tx("sheet.col.gear")}</th><th class="n">${tx("sheet.col.level")}</th><th>${tx("sheet.col.passive")}</th></tr></thead><tbody>${skillRows}</tbody></table></div>
  ${trackedHtml()}${onHandHtml()}`;
}

S.mine = { title: tx("sec.mine"), items: [], render: () => (HAS ? renderSheet() : "") };

// ---------- my items: everything in the saves, one row per item ----------
// In the order of the game's panels: each character's worn items, mercenary, belt, inventory, cube and stash,
// then the shared stashes tab by tab; inside a grid, row by row.
const QUALITY_ORDER = ["inferior", "normal", "superior", "magic", "rare", "craft", "tempered", "set", "unique", "runeword"];
const qualityOf = (i) => (i.runeword ? "runeword" : i.quality);
// Worded as in the cube recipes, so a quality has one name across the page.
const QUALITY_FLAG = { inferior: "low", normal: "nor", superior: "hiq", magic: "mag", rare: "rar", craft: "crf", tempered: "tmp", set: "set", unique: "uni" };
const qualityLabel = (q) => (q === "runeword" ? tx("kind.runeword") : CUBE_FLAG[QUALITY_FLAG[q]] || q);
const itemClass = (i) => (i.runeword ? "w" : QUALITY_CLASS[i.quality] || "");
const itemTypeCode = (i) => (baseByCode.get(i.code) || {}).t || "";
const itemTypeName = (i) => (itemTypeCode(i) ? typeName(itemTypeCode(i)) : i.type || "");
const MY_ITEMS = [];
if (HAS) {
  const sharedLabel = (file) => tx("place.sharedStash") + (OWN.stashes.length > 1 ? ` (${poolName(file)})` : "");
  const byGrid = (a, b) => (a.location.y || 0) - (b.location.y || 0) || (a.location.x || 0) - (b.location.x || 0);
  // `from`: whose it is (the filter's value); `place`: the same for reading, with the container.
  const add = (i, from, place) => MY_ITEMS.push({ id: MY_ITEMS.length + 1, n: i.name, i, from, place });
  for (const c of OWN.characters) {
    const name = c.character.name;
    for (const k of ["equipped", "mercenary", "belt", "inventory", "cube", "stash", "other"]) {
      const list = k === "mercenary" ? (c.mercenary || {}).items || [] : c[k] || [];
      for (const i of k === "equipped" || k === "mercenary" ? list : [...list].sort(byGrid)) add(i, "c:" + name, `${name} · ${WHERE[k]}`);
    }
  }
  for (const s of OWN.stashes) for (const t of s.tabs) for (const i of [...t.items].sort(byGrid)) add(i, "s:" + s.file, `${sharedLabel(s.file)} · ${t.kind === "materials" ? tx("place.materials") : tx("place.tab", { n: t.tab })}`);
  // Sockets a plain item without any would get from Larzuk: its level picks one of the base's three limits.
  const larzukSockets = (i, b) => (b && b.sock && !i.sockets && i.item_level && /^(normal|superior)$/.test(i.quality) ? b.sock[i.item_level <= 25 ? 0 : i.item_level <= 40 ? 1 : 2] : 0);
  S.items = {
    title: tx("sec.items"), items: MY_ITEMS, tableClass: "gear",
    text: ({ i, place }) => [i.name, i.base_name, (baseByCode.get(i.code) || {}).en, itemTypeName(i), qualityLabel(qualityOf(i)), i.set, place, ...(i.properties || []), ...(i.socketed || []).map((s) => s.name)].join(" "),
    filters: () => select("from", tx("col.where"), [["", tx("opt.all")], ...OWN.characters.map((c) => ["c:" + c.character.name, c.character.name]), ...OWN.stashes.map((s) => ["s:" + s.file, sharedLabel(s.file)])], F("from", "")) +
      select("quality", tx("col.quality"), [["", tx("opt.any")], ...QUALITY_ORDER.filter((q) => MY_ITEMS.some((x) => qualityOf(x.i) === q)).map((q) => [q, qualityLabel(q)])], F("quality", "")) +
      select("type", tx("f.type"), typeOptions(MY_ITEMS.map((x) => itemTypeCode(x.i)).filter(Boolean)), F("type", "")) +
      number("ilvl", tx("f.ilvlMin"), F("ilvl", "")) + check("lvl", tx("items.withLevel")),
    match: ({ i, from }) => (!F("from", "") || from === F("from")) && (!F("quality", "") || qualityOf(i) === F("quality")) && (!F("type", "") || itemTypeCode(i) === F("type")) &&
      (!F("ilvl", "") || (i.item_level || 0) >= +F("ilvl")) && (!F("lvl", false) || !!i.item_level),
    columns: [
      [tx("sheet.col.item"), ({ i }) => `${iconHtml(i.icon, "s", false)}<span class="${itemClass(i)}">${esc(cap(i.name))}</span>${i.name !== i.base_name ? `<span class="en">${esc(cap(i.base_name))}</span>` : ""}${i.quantity > 1 ? ` <b>×${i.quantity}</b>` : ""}${i.ethereal ? etherealTag : ""}${i.identified === false ? `<span class="tag warn">${tx("tag.unidentified")}</span>` : ""}`, (x) => x.n],
      [tx("col.type"), ({ i }) => esc(itemTypeName(i)), ({ i }) => itemTypeName(i)],
      [tx("col.quality"), ({ i }) => esc(qualityLabel(qualityOf(i))), ({ i }) => QUALITY_ORDER.indexOf(qualityOf(i))],
      [tx("col.ilvl"), ({ i }) => num(i.item_level), ({ i }) => i.item_level || 0, 1, tx("col.ilvl.title")],
      [tx("col.reqLvl"), ({ i }) => num(i.required_level), ({ i }) => i.required_level || 0, 1],
      [tx("bases.col.sockets"), ({ i }) => (i.sockets ? ((i.socketed || []).length ? `${i.socketed.length}/${i.sockets}` : i.sockets) : ""), ({ i }) => i.sockets || 0, 1],
      [tx("col.where"), (x) => esc(x.place), (x) => x.id],
    ],
    detail({ i }) {
      const b = baseByCode.get(i.code), sock = sockByCode.get(i.code), larzuk = larzukSockets(i, b);
      // The reference entry the item is one of, then its base.
      const entry = i.runeword ? link("runewords", i.runeword) : i.quality === "unique" && DATA.uniques.some((u) => u.n === i.name) ? link("uniques", i.name) : i.quality === "set" && setItems.some((x) => x.n === i.name) ? link("sets", i.name) : sock ? link("socketables", sock.n) : "";
      const facts = [entry, b && b.k !== "misc" ? baseLink(i.code) + tierTag(b) : "", i.item_level ? tx("ilvl", { n: i.item_level }) : "",
        i.required_level ? tx("reqLvl", { n: i.required_level }) : "", i.required_strength ? tx("sheet.reqStr", { n: i.required_strength }) : "", i.required_dexterity ? tx("sheet.reqDex", { n: i.required_dexterity }) : "",
        i.defense != null ? tx("sheet.def", { n: i.defense }) : "", i.one_hand_damage ? tx("sheet.dmg", { d: i.one_hand_damage.join("–") }) : "", i.two_hand_damage ? tx("sheet.dmg2h", { d: i.two_hand_damage.join("–") }) : "",
        ].filter(Boolean).join(" · ");
      const socketed = (i.socketed || []).length ? `<div class="sub">${tx("items.socketed", { list: i.socketed.map((s) => (sockByCode.has(s.code) ? link("socketables", sockName(s.code)) : esc(cap(s.name)))).join(" · ") })}</div>`
        : larzuk ? `<div class="sub"><span class="var">${tx("rw.larzuk.title", { count: larzuk })}</span></div>` : "";
      const bonuses = (i.set_bonuses || []).map((sb) => `<div class="sub" style="margin:6px 0 0">${tx("set.with", { count: sb.items_required })}</div>${props(sb.properties)}`).join("");
      return `<div class="exp-row">${iconHtml(i.icon, "l", false)}<div class="exp-body"><div class="sub">${facts}</div>${socketed}${props(i.properties)}${bonuses}</div></div>`;
    },
  };
}

// ---------- drop calculator: who drops an item, and how often ----------
const DR = DATA.drops;
const areaById = new Map(DATA.areas.map((a) => [a.id, a]));
const tcByName = new Map(DR.tc.map((t) => [t.n, t]));
const tcGroups = new Map();
for (const t of DR.tc) if (t.g !== undefined) { if (!tcGroups.has(t.g)) tcGroups.set(t.g, []); tcGroups.get(t.g).push(t); }
// The automatic treasure classes (weap12, armo60, …): every droppable base of the type, in three-level steps.
const autoTc = new Map();
for (const b of DATA.bases) {
  if (!b.sp || !b.ql || !b.rar) continue;
  for (const t of DR.auto) {
    if (!b.ts.includes(t)) continue;
    const name = t + Math.ceil(b.ql / 3) * 3;
    if (!autoTc.has(name)) autoTc.set(name, { total: 0, items: new Map() });
    const a = autoTc.get(name);
    a.total += b.rar; a.items.set(b.c, b.rar);
  }
}
const tcItem = (s) => s.replace(/^"|"$/g, "").split(",")[0];
// In Nightmare and Hell a monster above its treasure class's level moves up within the class's group.
function tcUpgrade(name, mlvl) {
  const t = tcByName.get(name);
  if (!t || t.g === undefined) return name;
  const grp = tcGroups.get(t.g);
  let k = grp.indexOf(t);
  while (k + 1 < grp.length && grp[k + 1].l <= mlvl && grp[k + 1].l >= grp[k].l) k++;
  return grp[k].n;
}
// Terror zones and heralds are not modelled: their classes never drop here.
function tcAllowed(t, d) {
  const c = t.c;
  if (!c) return true;
  if (/herald/i.test(c) || /cond\('Desecrated'\)(?!\s*==\s*0)/.test(c)) return false;
  return !(/cond\('Difficulty',\s*hell\)/.test(c) && d !== 2);
}
// One quality roll (unique, set, …) of an item of level `ilvl` on a base of level `qlvl`, with the game's integer maths.
function qualityRoll([base, div, min], factor, curve, ilvl, qlvl, mf) {
  let c = (base - Math.trunc((ilvl - qlvl) / div)) * 128;
  const emf = mf > 10 ? Math.trunc((mf * curve) / (mf + curve)) : mf;
  c = Math.trunc((c * 100) / (100 + emf));
  if (c < min) c = min;
  c -= Math.trunc((c * factor) / 1024);
  return c <= 128 ? 1 : 128 / c;
}
const uniquesByBase = new Map(), setsByBase = new Map();
for (const u of DATA.uniques) if (u.sp && u.rar) { if (!uniquesByBase.has(u.c)) uniquesByBase.set(u.c, []); uniquesByBase.get(u.c).push(u); }
for (const i of setItems) if (i.sp && i.rar) { if (!setsByBase.has(i.c)) setsByBase.set(i.c, []); setsByBase.get(i.c).push(i); }
// Chance that a dropped base turns into the wanted item, given the treasure class's quality factors.
function targetQuality(target, q, ilvl, d, mf) {
  if (target.kind !== "unique" && target.kind !== "set") return 1;
  const b = baseByCode.get(target.code), def = target.def;
  const row = DR.ratio.find((r) => r.uber === (b.tier > 0) && r.cls === !!b.cls) || DR.ratio[0];
  const share = (pool) => { const ok = pool.filter((x) => x.ql <= ilvl && (!x.hell || d === 2)); return ok.includes(def) ? def.rar / ok.reduce((a, x) => a + x.rar, 0) : 0; };
  const pu = qualityRoll(row.u, q[0], 250, ilvl, b.ql, mf);
  if (target.kind === "unique") return pu * share(uniquesByBase.get(b.c) || []);
  return (1 - pu) * qualityRoll(row.s, q[1], 500, ilvl, b.ql, mf) * share(setsByBase.get(b.c) || []);
}
// A kill drops six items at most. How many a treasure class would drop unchecked: the distribution
// up to the cap (the last cell is "six or more") and the plain average.
const DROP_CAP = 6, dropCountMemo = new Map();
function dropCount(name, d, n) {
  const t = tcByName.get(name), one = { pmf: [0, 1, 0, 0, 0, 0, 0], mean: 1 }, none = { pmf: [1, 0, 0, 0, 0, 0, 0], mean: 0 };
  if (!t) return one;
  if (!tcAllowed(t, d)) return none;
  const key = `${name}|${d}|${n}`;
  if (dropCountMemo.has(key)) return dropCountMemo.get(key);
  dropCountMemo.set(key, none);
  const conv = (a, b) => { const r = new Array(DROP_CAP + 1).fill(0); for (let i = 0; i <= DROP_CAP; i++) for (let j = 0; j <= DROP_CAP; j++) r[Math.min(DROP_CAP, i + j)] += a[i] * b[j]; return r; };
  let pmf = none.pmf, mean = 0;
  if (t.p > 0) {
    const sum = t.e.reduce((a, [, w]) => a + w, 0);
    const nd = t.nd && n > 1 ? Math.floor(sum / (1 / Math.pow(t.nd / (t.nd + sum), n) - 1)) : t.nd;
    const pick = new Array(DROP_CAP + 1).fill(0);
    pick[0] = nd / (nd + sum);
    let pickMean = 0;
    for (const [item, w] of t.e) { const c = dropCount(tcItem(item), d, n), share = w / (nd + sum); c.pmf.forEach((v, i) => (pick[i] += share * v)); pickMean += share * c.mean; }
    for (let k = 0; k < t.p; k++) pmf = conv(pmf, pick);
    mean = pickMean * t.p;
  } else {
    let left = -t.p;
    for (const [item, w] of t.e) { const k = Math.min(w, left), c = dropCount(tcItem(item), d, n); left -= k; for (let i = 0; i < k; i++) pmf = conv(pmf, c.pmf); mean += k * c.mean; }
  }
  const r = { pmf, mean };
  dropCountMemo.set(key, r);
  return r;
}
// The six-item limit, in the order the game drops things. A treasure class is a 7×7 table: m[k][j] is the chance of
// going from k items on the ground to j without the wanted item having dropped; whatever is missing from a row is the
// chance that it did. Classes that run one after another multiply, so a class that comes late (the Countess's runes
// after her regular items) only gets the room the earlier ones left.
const CAP_N = DROP_CAP + 1;
const capIdentity = () => Array.from({ length: CAP_N }, (_, k) => { const r = new Array(CAP_N).fill(0); r[k] = 1; return r; });
function capMul(a, b) {
  const m = Array.from({ length: CAP_N }, () => new Array(CAP_N).fill(0));
  for (let k = 0; k < CAP_N; k++) for (let i = k; i < CAP_N; i++) { const v = a[k][i]; if (v) for (let j = i; j < CAP_N; j++) m[k][j] += v * b[i][j]; }
  return m;
}
function capPow(m, p) { let r = capIdentity(); for (let i = 0; i < p; i++) r = capMul(r, m); return r; }
// A class (or item) that cannot hold the wanted item still takes up room: `pmf[i]` is the chance it drops i things.
const capShift = (pmf, hit) => Array.from({ length: CAP_N }, (_, k) => { const r = new Array(CAP_N).fill(0); if (k < DROP_CAP) pmf.forEach((v, i) => (r[Math.min(DROP_CAP, k + i)] += v * (i ? 1 - hit : 1))); else r[k] = 1; return r; });
// Returns f(treasure class, ilvl, difficulty) -> chance that one roll of the class yields the target at least once.
function dropEvaluator(target, mf, players) {
  const n = Math.floor(1 + (players - 1) / 2), reach = new Map(), memo = new Map(), plain = new Map();
  const reaches = (name) => {
    if (reach.has(name)) return reach.get(name);
    reach.set(name, false);
    const t = tcByName.get(name), a = autoTc.get(name);
    const r = t ? t.e.some(([item]) => reaches(tcItem(item))) : a ? a.items.has(target.code) : name === target.code;
    reach.set(name, r);
    return r;
  };
  function ev(name, q, ilvl, d) {
    if (!reaches(name)) {
      if (!plain.has(name + d)) plain.set(name + d, capShift(dropCount(name, d, n).pmf, 0));
      return plain.get(name + d);
    }
    const t = tcByName.get(name);
    if (!t) { const a = autoTc.get(name); return capShift([0, 1], (a ? a.items.get(target.code) / a.total : 1) * targetQuality(target, q, ilvl, d, mf)); }
    if (!tcAllowed(t, d)) return capIdentity();
    q = q.map((v, i) => Math.max(v, t.q[i]));
    const key = `${name}|${q}|${ilvl}|${d}`;
    if (memo.has(key)) return memo.get(key);
    let m = capIdentity();
    if (t.p > 0) {
      const sum = t.e.reduce((a, [, w]) => a + w, 0);
      // More players shrink the "nothing drops" share.
      const nd = t.nd && n > 1 ? Math.floor(sum / (1 / Math.pow(t.nd / (t.nd + sum), n) - 1)) : t.nd;
      const pick = capIdentity().map((r) => r.map((v) => (v * nd) / (nd + sum)));
      for (const [item, w] of t.e) { const sub = ev(tcItem(item), q, ilvl, d), share = w / (nd + sum); for (let k = 0; k < CAP_N; k++) for (let j = k; j < CAP_N; j++) pick[k][j] += share * sub[k][j]; }
      m = capPow(pick, t.p);
    } else {
      // Negative picks: the entries drop in order, each as many times as its weight says.
      let left = -t.p;
      for (const [item, w] of t.e) { const k = Math.min(w, left); left -= k; if (k > 0) m = capMul(m, capPow(ev(tcItem(item), q, ilvl, d), k)); }
    }
    memo.set(key, m);
    return m;
  }
  return (name, ilvl, d) => (name && reaches(name) ? Math.max(0, 1 - ev(name, [0, 0, 0, 0], ilvl, d)[0].reduce((a, v) => a + v, 0)) : 0);
}
// Everything that can be killed for loot: bosses, super uniques, and the monsters of each area.
let dropSourceList = null;
function dropSources() {
  if (dropSourceList) return dropSourceList;
  const out = [], inArea = new Set(DATA.areas.flatMap((a) => [...a.mon, ...a.nmon, ...a.umon]));
  const isBoss = (m) => m.f.includes("boss");
  for (const d of [0, 1, 2]) {
    for (const m of DATA.monsters) {
      if (m.su || !isBoss(m) || inArea.has(m.id) || !m.tc || !m.tc[d][0]) continue;
      // Pandemonium bosses and the Diablo clone only appear in events.
      const lair = areaById.get(DR.lairs[m.id]), base = { src: "boss", d, m, area: lair, lvl: m.lvl[d], event: /^uber|^diabloclone$|^colossal/.test(m.id) };
      out.push({ ...base, kind: "boss", parts: [[m.tc[d][0], m.lvl[d], 1]] });
      if (m.tc[d][3] && m.tc[d][3] !== m.tc[d][0]) out.push({ ...base, kind: "bossFirst", once: true, parts: [[m.tc[d][3], m.lvl[d], 1]] });
    }
    for (const su of DATA.superuniques) {
      const base = monById.get(su.base), area = areaById.get(su.area);
      if (!base || isBoss(base) || !area || !su.tc[d]) continue;
      const lvl = (d ? area.lvl[d] : base.lvl[0]) + 3;
      out.push({ src: "boss", kind: "superUnique", d, su, area, lvl, parts: [[d ? tcUpgrade(su.tc[d], lvl) : su.tc[d], lvl, 1]] });
    }
    for (const a of DATA.areas) {
      const pick = (ids) => uniq(ids).map((id) => monById.get(id)).filter((m) => m && m.tc);
      const mons = pick(d ? a.nmon : a.mon), packs = d ? mons : pick(a.umon).length ? pick(a.umon) : mons;
      for (const [kind, col, bonus, list] of [["regular", 0, 0, mons], ["champion", 1, 2, packs], ["unique", 2, 3, packs]]) {
        if (!list.length) continue;
        const parts = list.map((m) => {
          const fixed = isBoss(m) || !d, lvl = (fixed ? m.lvl[d] : a.lvl[d]) + bonus;
          return [fixed ? m.tc[d][col] : tcUpgrade(m.tc[d][col], lvl), lvl, 1 / list.length];
        });
        const lvls = parts.map((p) => p[1]);
        out.push({ src: "area", kind, d, area: a, lvl: Math.max(...lvls), lvlMin: Math.min(...lvls), parts });
      }
    }
  }
  return (dropSourceList = out);
}
const dropCache = new Map();
// Sources of a target, best first.
function dropRows(target, mf, players) {
  const key = `${target.kind}:${target.n}|${mf}|${players}`;
  if (!dropCache.has(key)) {
    const ev = dropEvaluator(target, mf, players);
    const rows = dropSources().map((s) => ({ s, p: s.parts.reduce((a, [tc, ilvl, w]) => a + w * ev(tc, ilvl, s.d), 0) })).filter((r) => r.p > 0);
    dropCache.set(key, rows.sort((a, b) => b.p - a.p));
  }
  return dropCache.get(key);
}
const dropLeaves = new Set([...DR.tc.flatMap((t) => t.e.map(([item]) => tcItem(item))), ...[...autoTc.values()].flatMap((a) => [...a.items.keys()])]);
const DROP_KIND = { unique: tx("drop.kind.unique"), set: tx("drop.kind.set"), rune: tx("drop.kind.rune"), gem: tx("drop.kind.gem"), base: tx("drop.kind.base") };
// What kind of kill a drop source is.
const DROP_SRC = { boss: tx("drop.src.boss"), bossFirst: tx("drop.src.bossFirst"), superUnique: tx("drop.src.superUnique"), regular: tx("drop.src.regular"), champion: tx("drop.src.champion"), unique: tx("drop.src.unique") };
const DROP_CLASS = { unique: "u", set: "s", rune: "r", gem: "m" };
const DROP_TARGETS = [
  ...DATA.uniques.filter((u) => u.sp && u.rar && dropLeaves.has(u.c)).map((u) => ({ n: u.n, en: u.en, kind: "unique", code: u.c, def: u })),
  ...setItems.filter((i) => i.sp && i.rar && dropLeaves.has(i.c)).map((i) => ({ n: i.n, en: i.en, kind: "set", code: i.c, def: i })),
  ...DATA.bases.filter((b) => b.sp && dropLeaves.has(b.c)).map((b) => ({ n: b.n, en: b.en, kind: sockByCode.has(b.c) ? (isRune(b.c) ? "rune" : "gem") : "base", code: b.c, def: b })),
];
const dropTarget = (kind, name) => DROP_TARGETS.find((x) => x.n === name && (!kind || x.kind === kind));
const odds = (p) => (p >= 0.9995 ? tx("drop.always") : p >= 0.1 ? (p * 100).toFixed(1) + "%" : "1 : " + fmtNum(Math.round(1 / p)));
const defaultMf = () => (HAS ? sheetOf(curChar()).get("item_magicbonus") : 0);
function dropSourceName(s, short) {
  const where = s.area ? (short ? esc(s.area.n) : link("areas", s.area.n)) : "";
  if (s.src === "area") return where;
  const name = s.su ? esc(s.su.n) : short ? esc(s.m.n) : link("monsters", s.m.id, s.m.n) + monVariant(s.m).replace(`<span class="tag">${tx("tag.superUnique")}</span>`, "");
  return `${name}${where ? ` <span class="en">${where}</span>` : ""}`;
}
// "Where it drops" for a tracked item: a link to the calculator with the best source that can be farmed.
function dropHint(kind, name) {
  const target = dropTarget(kind, name);
  if (!target) return "";
  const best = dropRows(target, defaultMf(), 1).find((r) => !r.s.event && !r.s.once);
  return ` · ${link("drops", name, tx("link.whereDrops"))}${best ? ` <span class="en">${tx("drop.best", { source: dropSourceName(best.s, true), difficulty: esc(DIFF[best.s.d]), odds: odds(best.p) })}</span>` : ` <span class="en">${tx("drop.noMonster")}</span>`}`;
}
S.drops = {
  title: tx("sec.drops"), items: DROP_TARGETS,
  text: (x) => [x.n, x.en, DROP_KIND[x.kind], x.kind !== "base" && baseByCode.get(x.code) ? baseByCode.get(x.code).n : ""].join(" "),
  target() {
    const q = st.q.toLowerCase(), tokens = tokensOf(st.q);
    const list = tokens.length ? DROP_TARGETS.filter((x) => matches("drops", x, tokens)) : DROP_TARGETS;
    const exact = q ? list.filter((x) => x.n.toLowerCase() === q || (x.en || "").toLowerCase() === q) : [];
    return { list, exact, target: exact[0] || (list.length === 1 ? list[0] : null) };
  },
  filters() {
    if (!S.drops.target().target) return "";
    return seg("dd", [["", tx("opt.all")], ...DIFF.map((d, i) => [i, d])], F("dd", "")) +
      select("src", tx("f.source"), [["", tx("opt.all")], ["boss", tx("drop.f.bosses")], ["area", tx("drop.f.areas")]], F("src", "")) +
      number("mf", tx("f.mf"), F("mf", defaultMf())) + `<span>${tx("f.players")}</span>` + seg("pl", [1, 3, 5, 7].map((n) => [n, n]), F("pl", 1));
  },
  render() {
    const { list, exact, target } = S.drops.target();
    if (!target) return S.drops.pickList(list);
    const b = baseByCode.get(target.code), def = target.def, mf = Math.max(0, +F("mf", defaultMf()) || 0), players = +F("pl", 1);
    const all = dropRows(target, mf, players);
    const rows = all.filter((r) => (F("dd", "") === "" || r.s.d == F("dd")) && (!F("src", "") || r.s.src === F("src")));
    const special = target.kind === "unique" || target.kind === "set";
    const rivals = special ? (target.kind === "unique" ? uniquesByBase : setsByBase).get(target.code).filter((x) => x !== def) : [];
    const sec = { unique: "uniques", set: "sets", rune: "socketables", gem: "socketables", base: "bases" }[target.kind];
    const others = exact.filter((x) => x !== target);
    const body = rows.slice(0, st.limit).map(({ s, p }) => `<tr><td>${dropSourceName(s)}</td><td>${DROP_SRC[s.kind]}</td><td>${esc(DIFF[s.d])}</td>
      <td class="n">${s.lvlMin !== undefined && s.lvlMin !== s.lvl ? s.lvlMin + "–" : ""}${s.lvl}</td><td class="n"><b>${odds(p)}</b></td><td class="n"><span class="en" style="margin:0">${p < 0.1 ? (p * 100).toPrecision(2) + "%" : ""}</span></td></tr>`).join("");
    return `<div class="card" style="margin-bottom:12px"><h3>${link(sec, target.n)}${target.en ? `<span class="en">${esc(target.en)}</span>` : ""}<span class="tag">${DROP_KIND[target.kind]}</span></h3>${iconHtml(def.ic, "m", spoilerId(target.kind, def), def)}${haveHtml(ownedOf(target.kind === "rune" || target.kind === "gem" ? "sock" : target.kind, target.kind === "unique" || target.kind === "set" ? def : { c: target.code }))}
      <div class="sub">${special ? `${baseLink(target.code)}${tierTag(b)} · ${tx("qlvl", { n: def.ql })} <span class="en" style="margin:0">${tx("drop.qlvlNote", { n: def.ql })}</span>${rivals.length ? " · " + tx("drop.sharesBase", { list: rivals.map((x) => link("drops", x.n)).join(", ") }) : ""}` : target.kind === "base" ? `${esc(typeName(b.t))} · ${tx("qlvl", { n: b.ql })} · ${tx("drop.anyQuality")}` : tx("reqLvl", { n: b.lr })}</div>
      ${others.length ? `<div class="sub">${tx("drop.sameName", { list: others.map((x) => `${esc(cap(x.n))} (${DROP_KIND[x.kind]})`).join(", "), kind: DROP_KIND[target.kind] })}</div>` : ""}</div>
      <p class="note">${tx("drop.note", { mf: special ? tx("drop.note.mf", { n: mf }) : "", players: players > 1 ? tx("drop.note.players", { count: players }) : "" })}</p>
      <p class="count">${rows.length ? tx("drop.sources", { count: rows.length }) : all.length ? tx("drop.noneFiltered") : tx("drop.noMonster")}</p>
      ${rows.length ? `<div class="wrap"><table><thead><tr><th>${tx("drop.col.source")}</th><th>${tx("drop.col.kill")}</th><th>${tx("drop.col.difficulty")}</th><th class="n">${tx("drop.col.mlvl")}</th><th class="n">${tx("drop.col.chance")}</th><th class="n"></th></tr></thead><tbody>${body}</tbody></table></div>` : ""}
      ${rows.length > st.limit ? `<button class="more" id="more">${tx("showMore", { count: rows.length - st.limit })}</button>` : ""}`;
  },
  // No single item named yet: what the character tracks and does not have, then whatever matches the search.
  pickList(list) {
    let wanted = "";
    if (HAS && !st.q) {
      const pool = poolOf(curPool()), names = [];
      for (const [kind] of FAV_KINDS) for (const id of favsOf(kind)) {
        const def = kind !== "cube" && FAV_DEF[kind](id);
        if (!def || ownedOf(kind, def).length) continue;
        if (kind === "runeword") names.push(...runePlan(def, pool).missing.map(([r]) => sockName(r)));
        else names.push(def.n);
      }
      if (names.length) wanted = `<p class="note"><span class="var">${tx("drop.wanted", { name: esc(curChar().character.name) })}</span> ${uniq(names).map((n) => link("drops", n)).join(" · ")}</p>`;
    }
    const rows = list.slice(0, st.limit).map((x) => { const b = baseByCode.get(x.code); return `<tr><td>${iconHtml(x.def.ic, "s", spoilerId(x.kind, x.def), x.def)}${link("drops", x.n)}${x.en ? `<span class="en">${esc(x.en)}</span>` : ""}</td><td>${DROP_KIND[x.kind]}</td><td>${x.kind === "base" || !b ? esc(b ? typeName(b.t) : "") : esc(cap(b.n))}</td><td class="n">${x.def.ql || ""}</td></tr>`; }).join("");
    return `<p class="note">${tx("drop.pick")}</p>${wanted}
      <p class="count">${list.length ? tx("found", { count: list.length }) : tx("drop.nothing")}</p>
      ${list.length ? `<div class="wrap"><table><thead><tr><th>${tx("drop.col.item")}</th><th>${tx("col.kind")}</th><th>${tx("drop.col.baseType")}</th><th class="n">${tx("col.qlvl")}</th></tr></thead><tbody>${rows}</tbody></table></div>` : ""}
      ${list.length > st.limit ? `<button class="more" id="more">${tx("showMore", { count: list.length - st.limit })}</button>` : ""}`;
  },
};

const ORDER = [...(HAS ? ["mine", "items"] : []), "runewords", "socketables", "uniques", "sets", "bases", "affixes", "skills", "cube", "monsters", "areas", "drops", "tables"];
for (const key of ORDER) for (const x of S[key].items) x._t = () => S[key].text(x);

// ---------- rendering ----------
function matches(sec, x, tokens) {
  const h = hay(x);
  // An internal id is found only whole, with or without its number ("quillrat2", "quillrat"): matching pieces of it
  // would turn "quill rat" into the whole family of differently named monsters.
  const id = typeof x.id === "string" ? x.id.toLowerCase().split(":")[0] : "";
  return tokens.every((t) => h.includes(t) || (id && (id === t || id.replace(/\d+$/, "") === t)));
}
const tokensOf = (q) => q.toLowerCase().split(/\s+/).filter(Boolean);

function renderNav() {
  const tokens = tokensOf(st.q);
  $("#nav").innerHTML = ORDER.map((key) => {
    const s = S[key];
    const n = s.items.length && key !== "mine" ? (tokens.length ? s.items.filter((x) => matches(key, x, tokens)).length : s.items.length) : "";
    return `<button data-sec="${key}" class="${key === st.sec ? "on" : ""}${tokens.length && n === 0 ? " zero" : ""}">${s.title}<span class="cnt">${n}</span></button>`;
  }).join("");
}

// The character picker in the header.
function renderWho() {
  if (!HAS) return;
  const label = (c) => `${c.character.name} — ${c.character.class} ${c.character.level}`;
  const groups = POOLS.map((pool) => { const o = OWN.characters.filter((c) => c.pool === pool).map((c) => opt(c.character.name, label(c), curChar().character.name)).join(""); return POOLS.length > 1 ? `<optgroup label="${esc(poolName(pool))}">${o}</optgroup>` : o; }).join("");
  $("#who").innerHTML = OWN.characters.length > 1 ? `<select id="char" title="${tx("who.title")}">${groups}</select>` : `<b>${esc(curChar().character.name)}</b> ${esc(curChar().character.class)} ${curChar().character.level}`;
}
// Links that lead to something the selected character tracks get a star in front; their own colour stays. The tracked list itself is left alone: every row there is one.
function markTracked() {
  if (!HAS) return;
  const nameOf = (kind) => favsOf(kind).map((id) => (FAV_DEF[kind](id) || {}).n);
  const names = { runewords: new Set(nameOf("runeword")), uniques: new Set(nameOf("unique")), sets: new Set(nameOf("set")),
    bases: new Set(favsOf("base").map((c) => (baseByCode.get(c) || {}).n)), socketables: new Set(favsOf("sock").map(sockName)) };
  for (const a of document.querySelectorAll("#main a[data-go]")) {
    if (!names[a.dataset.go] || !names[a.dataset.go].has(a.dataset.q) || a.closest(".tracked-list")) continue;
    a.classList.add("tracked");
    if (!a.title) a.title = tx("fav.link.title", { name: curChar().character.name });
  }
}
function render() {
  renderPage();
  markTracked();
}
function renderPage() {
  const s = S[st.sec];
  renderNav();
  renderWho();
  $("#filters").innerHTML = (s.filters ? s.filters() : "") + (HAS && s.fav ? check("fav", `${bookmarkSvg(true)} ${tx("f.tracked")}`) : "") + (HAS && s.own ? check("own", s.ownLabel || tx("f.haveIt")) : "") + (s.params ? paramBar() : "");
  const custom = s.render && s.render();
  if (custom != null) { $("#main").innerHTML = custom; return; }
  const tokens = tokensOf(st.q);
  const onlyFav = HAS && s.fav && F("fav", false), onlyOwn = HAS && s.own && F("own", false);
  let list = s.items.filter((x) => matches(st.sec, x, tokens) && (!s.match || s.match(x)) && (!onlyFav || s.fav(x)) && (!onlyOwn || s.own(x)) && (!s.params || paramMatch(x)));
  // An exact name match goes first so a followed link lands on its target.
  const exact = st.q.toLowerCase();
  if (st.sort && s.columns) {
    const [col, dir] = st.sort, key = s.columns[col][2];
    list.sort((a, b) => { const x = key(a), y = key(b); return (typeof x === "string" ? x.localeCompare(y) : x - y) * dir; });
  } else if (s.sort) list.sort(s.sort);
  if (s.params && paramChips().length) { const key = paramSort(); list.sort((a, b) => paramBest(b, key) - paramBest(a, key)); }
  if (exact) list.sort((a, b) => (b.n.toLowerCase() === exact || b.id === st.q) - (a.n.toLowerCase() === exact || a.id === st.q));
  const shown = list.slice(0, st.limit);
  let html = `${s.note ? `<p class="note">${s.note}</p>` : ""}${s.header ? s.header() : ""}<p class="count">${list.length ? tx("found", { count: list.length }) : tx("nothingFound")}</p>`;
  if (s.columns) {
    const head = s.columns.map((c, i) => `<th data-sort="${i}" class="${c[3] ? "n" : ""}"${c[4] ? ` title="${esc(c[4])}"` : ""}>${c[0]}${st.sort && st.sort[0] === i ? (st.sort[1] > 0 ? " ▲" : " ▼") : ""}</th>`).join("");
    const body = shown.map((x) => {
      const id = st.sec + ":" + (x.c || x.id || x.n);
      const cells = s.columns.map((c) => (c[3] === 2 ? resCell(c[1](x)) : `<td class="${c[3] ? "n" : ""}">${c[1](x)}</td>`)).join("");
      const open = s.detail && st.open.has(id);
      return `<tr class="${s.detail ? "click" : ""}" data-id="${esc(id)}">${cells}</tr>${open ? `<tr class="exp"><td colspan="${s.columns.length}">${s.detail(x)}</td></tr>` : ""}`;
    }).join("");
    html += list.length ? `<div class="wrap"><table${s.tableClass ? ` class="${s.tableClass}"` : ""}><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>` : "";
  } else {
    html += `<div class="grid"${s.grid ? ` style="grid-template-columns:${s.grid}"` : ""}>${shown.map(s.card).join("")}</div>`;
  }
  if (list.length > shown.length) html += `<button class="more" id="more">${tx("showMore", { count: list.length - shown.length })}</button>`;
  $("#main").innerHTML = html;
}

// Each history entry carries the filters and scroll position, so Back restores the view as it was left.
const snapshot = () => ({ f: { ...st.f }, y: window.scrollY });
const saveState = () => history.replaceState(snapshot(), "");
// `push` adds a history entry (following a link, switching tabs; the caller saves the current one first);
// typing only updates the current entry.
function go(sec, q, keepFilters, push) {
  if (sec !== st.sec || !keepFilters) { st.limit = PAGE; st.sort = null; }
  st.sec = sec; st.q = q;
  // While typing, the box may hold a trailing space that the query does not; leave it alone.
  if ($("#q").value.trim() !== q) $("#q").value = q;
  const url = "#" + sec + (q ? "/" + encodeURIComponent(q) : "");
  if (push) history.pushState({ f: { ...st.f }, y: 0 }, "", url);
  else history.replaceState(snapshot(), "", url);
  render();
}

document.addEventListener("click", (e) => {
  const t = e.target;
  const a = t.closest("[data-go]");
  if (a) {
    e.preventDefault();
    saveState();
    if (a.dataset.cls) { st.f["skills.cls"] = a.dataset.cls; st.f["skills.tab"] = a.dataset.tab; }
    else for (const k of Object.keys(st.f)) if (k.startsWith(a.dataset.go + ".") && !k.endsWith(".diff")) delete st.f[k];
    go(a.dataset.go, a.dataset.q, false, true);
    window.scrollTo(0, 0);
    return;
  }
  const chip = t.closest("[data-psort], [data-pdel]"), line = t.closest("li[data-pk]");
  if (chip || line) {
    if (line) paramAdd(line.dataset.pk);
    else if (chip.dataset.pdel) st.f.params = paramChips().filter((c) => c.k !== chip.dataset.pdel);
    else st.f.psort = chip.dataset.psort;
    st.limit = PAGE;
    render();
    if (line) window.scrollTo(0, 0);
    return saveState();
  }
  const nav = t.closest("nav button");
  if (nav) { if (nav.dataset.sec !== st.sec) { saveState(); go(nav.dataset.sec, st.q, false, true); } return; }
  const segBtn = t.closest(".seg button");
  if (segBtn) { st.f[st.sec + "." + segBtn.dataset.f] = segBtn.dataset.v; if (segBtn.dataset.f === "diff") { st.f["monsters.diff"] = st.f["areas.diff"] = segBtn.dataset.v; } st.limit = PAGE; render(); return saveState(); }
  const rv = t.closest("[data-reveal]");
  if (rv) { reveal(rv.dataset.reveal); const y = window.scrollY; render(); window.scrollTo(0, y); return; }
  const fb = t.closest("[data-fav]");
  if (fb) { toggleFav(fb.dataset.fav, fb.dataset.id); const y = window.scrollY; render(); window.scrollTo(0, y); return; }
  if (t.id === "fav-export") { D2Store.downloadBackup(); return; }
  if (t.id === "more") { st.limit += PAGE * 2; return render(); }
  const th = t.closest("th[data-sort]");
  if (th) { const i = +th.dataset.sort; st.sort = st.sort && st.sort[0] === i ? (st.sort[1] > 0 ? [i, -1] : null) : [i, 1]; return render(); }
  const tr = t.closest("tr.click");
  if (tr) { const id = tr.dataset.id; st.open.has(id) ? st.open.delete(id) : st.open.add(id); render(); }
});
// Importing a backup saved with "export" (the same file as the site's data dialog makes).
$("#main").addEventListener("change", (e) => {
  const el = e.target;
  if (el.id !== "fav-import" || !el.files[0]) return;
  el.files[0].text().then(async (text) => {
    try { await D2Store.importData(D2Store.parseBackup(text)); location.reload(); } catch (err) { console.error(err); alertLine(tx("backup.error." + (err.message || "BACKUP_UNKNOWN"))); }
  });
});
// A one-line message under the tracked heading (no browser dialogs).
function alertLine(text) {
  const p = document.createElement("p");
  p.className = "note imm";
  p.textContent = text;
  const tools = $("#fav-export");
  (tools ? tools.closest("h2") : $("#main")).after(p);
}
// The character picker: everything on the page follows it.
$("#who").addEventListener("change", (e) => {
  if (e.target.id !== "char") return;
  charName = e.target.value;
  D2Store.setCharacter(charName);
  st.limit = PAGE;
  render();
});
$("#filters").addEventListener("change", (e) => {
  const el = e.target;
  if (el.id === "param-add" || el.dataset.pmin) {
    if (el.id === "param-add") paramAdd(el.value);
    else st.f.params = paramChips().map((c) => (c.k === el.dataset.pmin ? { ...c, min: el.value } : c));
    st.limit = PAGE;
    render();
    return saveState();
  }
  if (!el.dataset.f) return;
  st.f[st.sec + "." + el.dataset.f] = el.type === "checkbox" ? el.checked : el.value;
  if (el.dataset.f === "cls") delete st.f["skills.tab"];
  st.limit = PAGE;
  render();
  saveState();
});
let timer;
$("#q").addEventListener("input", (e) => { clearTimeout(timer); timer = setTimeout(() => go(st.sec, e.target.value.trim(), true), 120); });
document.addEventListener("keydown", (e) => {
  if (e.key === "/" && document.activeElement !== $("#q")) { e.preventDefault(); $("#q").focus(); $("#q").select(); }
  if (e.key === "Escape" && document.activeElement === $("#q")) { go(st.sec, ""); }
});
function fromHash(state) {
  const m = decodeURIComponent(location.hash.slice(1)).match(/^([a-z]+)(?:\/(.*))?$/);
  if (m && S[m[1]]) { st.sec = m[1]; st.q = m[2] || ""; } else { st.sec = ORDER[0]; st.q = ""; }
  if (state && state.f) st.f = { ...state.f };
  st.limit = PAGE; st.sort = null;
  $("#q").value = st.q;
  render();
  if (state && state.y) {
    // The list is paged; show enough of it to reach the remembered position.
    while (document.documentElement.scrollHeight < state.y + window.innerHeight && $("#more")) { st.limit += PAGE * 2; render(); }
    window.scrollTo(0, state.y);
  } else window.scrollTo(0, 0);
}
history.scrollRestoration = "manual";
// Back/Forward, and hand-edited hashes.
window.addEventListener("popstate", (e) => fromHash(e.state));
$("#meta").textContent = tx("meta.build", { lang: DATA.lang, build: DATA.build.slice(0, 8) });
// Most of the text is game data: its language picks the right glyphs (Japanese and Chinese share code points).
document.documentElement.lang = DATA.lang.replace(/^(..)(..)$/, "$1-$2");
document.title = tx("page.title");
$(".top h1").textContent = tx("page.title");
$("#q").placeholder = tx("search.placeholder");
fromHash(history.state);
