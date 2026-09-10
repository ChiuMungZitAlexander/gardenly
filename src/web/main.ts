import './style.css';
import { FlowerCatalogError, type FlowerDef } from '../flowers/catalog.ts';
import { loadBundledCatalog } from '../flowers/load-vite.ts';
import { RULES } from '../game/config.ts';
import * as G from '../game/engine.ts';
import {
  describeBuff, effectiveGrowMs, harvestYield, MAX_STARS, nextStarCost, reroll, resolveReroll, starUp,
} from '../game/stars.ts';
import type { GardenHook } from './hook.ts';

// 网址带 ?bot 时进入自动游戏：每次从新档开始，也不存档，不碰玩家自己的存档
const query = new URLSearchParams(location.search);
const botMode = query.has('bot');
const SAVE_KEY = 'flower-garden-v1';
const app = document.getElementById('app')!;

// ---------- 加载花的配置；有问题直接把问题列出来 ----------

let game: G.Game;
try {
  game = { catalog: loadBundledCatalog(), rules: RULES };
} catch (err) {
  const problems = err instanceof FlowerCatalogError ? err.problems : [String(err)];
  app.innerHTML = `
    <section class="panel config-error">
      <h2>花的配置有问题，改好 content/flowers 里的文件后页面会自动刷新</h2>
      <ul>${problems.map((p) => `<li><code>${escapeHtml(p)}</code></li>`).join('')}</ul>
    </section>`;
  throw err;
}

// ---------- 游戏时钟（可加速 / 快进，用来看上新和长线节奏） ----------

interface SaveData { state: G.GameState; gameNow: number; realNow: number; selected: string }

function loadSave(): SaveData | null {
  if (botMode) return null;
  try {
    const data = JSON.parse(localStorage.getItem(SAVE_KEY) ?? 'null') as SaveData | null;
    // 旧版本存档补上新字段；认不出来的存档就重新开始
    const state = data && G.migrateState(game, data.state);
    if (!data || !state) return null;
    // 关掉页面期间花照样长
    return { ...data, state, gameNow: data.gameNow + Math.max(0, Date.now() - data.realNow) };
  } catch {
    return null;
  }
}

const saved = loadSave();
const clock = { baseReal: Date.now(), baseGame: saved?.gameNow ?? Date.now(), speed: 1 };
const now = () => clock.baseGame + (Date.now() - clock.baseReal) * clock.speed;
function setSpeed(v: number) {
  clock.baseGame = now();
  clock.baseReal = Date.now();
  clock.speed = v;
}
const advance = (ms: number) => {
  clock.baseGame += ms;
};

let state: G.GameState = saved?.state ?? G.createState(game, now());
let selected = saved?.selected ?? game.catalog.all()[0]!.id;
let toast = { text: '', until: 0 };
let resetArmedUntil = 0;

function save() {
  if (botMode) return;
  try {
    const data: SaveData = { state, gameNow: now(), realNow: Date.now(), selected };
    localStorage.setItem(SAVE_KEY, JSON.stringify(data));
  } catch {
    // 存不了档（隐私模式等）就算了，不影响玩
  }
}
setInterval(save, 2000);
addEventListener('pagehide', save);

// ---------- 格式化 ----------

function escapeHtml(s: string): string {
  return s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
}
const fmt = (n: number) => Math.floor(n).toLocaleString('zh-CN');
function fmtDur(sec: number): string {
  if (sec < 60) return `${sec}s`;
  if (sec < 3600) return `${Math.round(sec / 60)}min`;
  return `${+(sec / 3600).toFixed(1)}h`;
}
function fmtCountdown(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const pad = (x: number) => String(x).padStart(2, '0');
  const h = Math.floor(s / 3600);
  return h > 0 ? `${h}:${pad(Math.floor((s % 3600) / 60))}:${pad(s % 60)}` : `${Math.floor(s / 60)}:${pad(s % 60)}`;
}
const fmtDate = (t: number) =>
  new Date(t).toLocaleString('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' });
const fmtDay = (d: Date) => d.toLocaleDateString('zh-CN', { month: '2-digit', day: '2-digit' });

const RARITY_NAME: Record<string, string> = {
  common: '普通', uncommon: '优秀', rare: '稀有', epic: '史诗', legendary: '传说',
};
/** 还没有美术资源，先用名字的第一个字 + 稀有度颜色当图标（不按 id 写死，新花自动有图标） */
const icon = (f: FlowerDef, cls = '') => `<span class="ficon r-${f.rarity} ${cls}">${escapeHtml(f.name[0]!)}</span>`;
const WEEK = 7 * 24 * 3600_000;
/** 星级：★★☆ */
const starText = (n: number) => `<span class="stars-txt">${'★'.repeat(n)}${'☆'.repeat(MAX_STARS - n)}</span>`;
/** 现在种下去要长多少秒（算上时间 buff） */
const growSec = (f: FlowerDef) => Math.round(effectiveGrowMs(game, state, f.id) / 1000);
const isNew = (f: FlowerDef, t: number) => t >= f.available_from.getTime() && t - f.available_from.getTime() < WEEK
  && f.available_from.getTime() > state.startedAt;

// ---------- 渲染 ----------

const lastHtml = new Map<string, string>();
function setHtml(id: string, html: string) {
  if (lastHtml.get(id) === html) return;
  lastHtml.set(id, html);
  document.getElementById(id)!.innerHTML = html;
}

app.innerHTML = `
  <header class="hud" id="hud"></header>
  <section class="panel"><h2>种子</h2><div class="seeds" id="seeds"></div></section>
  <section class="panel"><h2>花田</h2><div class="farm" id="farm"></div></section>
  <section class="panel"><h2>图鉴</h2><div class="codex" id="codex"></div></section>
  <section class="panel debug" id="debug"></section>
  <div class="toast" id="toast"></div>
  ${import.meta.env.DEV && !botMode ? '<button class="bot-start" data-act="bot">🤖 自动游戏</button>' : ''}
`;

function renderHud(t: number): string {
  const need = game.rules.xpToNext(state.level);
  const collected = game.catalog.all().filter((f) => state.harvested[f.id]).length;
  return `
    <div class="title">🌷 花园原型 ${botMode ? '<span class="pill bot">🤖 自动游戏（单独存档）</span>' : ''}</div>
    <div class="res">
      <span class="pill">🪙 <b>${fmt(state.coins)}</b></span>
      <span class="pill lv">Lv.<b>${state.level}</b>
        <span class="xpbar"><i style="width:${Math.min(100, (state.xp / need) * 100)}%"></i></span>
        <small>${state.xp}/${need}</small></span>
      <span class="pill">🟫 <b>${state.plots.length}</b>/${game.rules.maxPlots}</span>
      <span class="pill">📖 <b>${collected}</b>/${game.catalog.all().length}</span>
      <span class="pill">📅 ${fmtDate(t)}</span>
      ${clock.speed !== 1 ? `<span class="pill warn">⏩ ${clock.speed}×</span>` : ''}
    </div>`;
}

function renderSeeds(t: number): string {
  return game.catalog.all().map((f) => {
    const st = G.flowerStatus(game, state, f.id, t);
    const sub =
      st === 'ok' ? `🪙${f.seed_cost} · ${fmtDur(growSec(f))}`
      : st === 'locked' ? `🔒 Lv.${f.unlock_level}`
      : st === 'purchasable' ? `🔓 解锁 🪙${fmt(f.unlock_cost)}`
      : st === 'upcoming' ? `⏳ ${fmtDay(f.available_from)} 上新`
      : '已下架';
    // 等级够了、要花钱解锁的花：点它就是解锁
    const action = st === 'purchasable' ? 'unlock' : 'select';
    const poor = st === 'purchasable' && state.coins < f.unlock_cost ? 'poor' : '';
    return `
      <button class="seed ${st} ${poor} ${f.id === selected ? 'on' : ''}" data-act="${action}" data-arg="${f.id}">
        ${icon(f)}
        <span class="seed-text"><b>${escapeHtml(f.name)}${stars(f) ? ` ${'★'.repeat(stars(f))}` : ''}</b><small>${sub}</small></span>
        ${isNew(f, t) ? '<span class="badge">NEW</span>' : ''}
      </button>`;
  }).join('');
}

function renderFarm(t: number): string {
  const sel = game.catalog.get(selected);
  const plots = state.plots.map((p, i) => {
    if (!p) {
      return `<button class="plot empty" data-act="plot" data-arg="${i}">
        <span class="plot-main">空地</span><small>种 ${escapeHtml(sel?.name ?? '?')}</small></button>`;
    }
    const f = game.catalog.get(p.flowerId);
    if (!f) {
      return `<button class="plot ready" data-act="plot" data-arg="${i}"><span class="plot-main">已删除的花</span><small>点击清掉</small></button>`;
    }
    const left = G.readyAt(game, p) - t;
    if (left <= 0) {
      const got = harvestYield(game, state, f.id);
      return `<button class="plot ready" data-act="plot" data-arg="${i}">
        ${icon(f, 'big bounce')}<span class="plot-main">收获 ${escapeHtml(f.name)}</span>
        <small>+${fmt(got.coins)} 🪙 · +${got.xp} 经验 · +${fmt(got.essence)} 精华</small></button>`;
    }
    const pct = p.growMs > 0 ? 100 - (left / p.growMs) * 100 : 100;
    return `<button class="plot growing" data-act="plot" data-arg="${i}">
      ${icon(f, 'big')}<span class="plot-main">${escapeHtml(f.name)}</span>
      <span class="bar"><i style="width:${pct}%"></i></span><small>${fmtCountdown(left)}</small></button>`;
  });
  const next = G.nextPlot(game, state);
  if (next) {
    const lowLevel = state.level < next.level;
    plots.push(`<button class="plot buy ${lowLevel || state.coins < next.cost ? 'poor' : ''}" data-act="buy-plot">
      <span class="plot-main">${lowLevel ? `🔒 ${next.level} 级开放` : '＋ 买地'}</span><small>🪙 ${fmt(next.cost)}</small></button>`);
  }
  return plots.join('');
}

function renderCodex(t: number): string {
  const open = state.level >= game.rules.starLevel;
  return game.catalog.all().map((f) => {
    const n = state.harvested[f.id] ?? 0;
    const st = G.flowerStatus(game, state, f.id, t);
    const line = n > 0 ? `收获 ×${fmt(n)}` : st === 'upcoming' ? `${fmtDay(f.available_from)} 上新` : '未收集';
    const grow = effectiveGrowMs(game, state, f.id);
    const perHour = ((harvestYield(game, state, f.id).coins - f.seed_cost) * 3600_000) / grow;
    const showStars = n > 0 || (state.essence[f.id] ?? 0) > 0 || stars(f) > 0;
    return `<div class="card ${n > 0 ? 'got' : ''}" title="${escapeHtml(f.description)}">
      ${icon(f, 'big')}
      <b>${escapeHtml(f.name)} ${open && showStars ? starText(stars(f)) : ''}</b>
      <small class="r-text-${f.rarity}">${RARITY_NAME[f.rarity]} · Lv.${f.unlock_level}${f.unlock_cost ? ` · 解锁 🪙${fmt(f.unlock_cost)}` : ''}</small>
      <small>${fmtDur(Math.round(grow / 1000))} · 每小时赚 ${fmt(perHour)}</small>
      <small class="muted">${line}</small>
      ${showStars ? renderStarBox(f) : ''}
    </div>`;
  }).join('');
}

const stars = (f: FlowerDef) => state.stars[f.id]?.length ?? 0;
const tierBadge = (tier: number) => `<span class="tier t${tier}">${tier} 级</span>`;

/** 图鉴卡片下半部分：精华、每个星位的 buff 和刷新、升星按钮 */
function renderStarBox(f: FlowerDef): string {
  const essence = state.essence[f.id] ?? 0;
  const head = `<small>${escapeHtml(f.name)}精华 <b>${fmt(essence)}</b></small>`;
  if (state.level < game.rules.starLevel) {
    return `<div class="star-box">${head}<small class="muted">🔒 ${game.rules.starLevel} 级开放升星</small></div>`;
  }
  const pending = state.pendingReroll;
  const rows = (state.stars[f.id] ?? []).map((b, i) => {
    const poor = state.coins < f.reroll_cost || pending ? 'poor' : '';
    const row = `<div class="buff-row">
      <span>${'①②③'[i]} ${describeBuff(f, b, false)} ${tierBadge(b.tier)}</span>
      <button class="mini ${poor}" data-act="reroll" data-arg="${f.id}:${i}">刷新 🪙${fmt(f.reroll_cost)}</button></div>`;
    if (!pending || pending.flowerId !== f.id || pending.slot !== i) return row;
    return `${row}<div class="cand">
      <span>→ ${describeBuff(f, pending.buff, false)} ${tierBadge(pending.buff.tier)}</span>
      <span class="cand-btns">
        <button class="mini on" data-act="reroll-replace">换上</button>
        <button class="mini" data-act="reroll-keep">保留原来的</button>
      </span></div>`;
  });
  const cost = nextStarCost(game, state, f.id);
  let action = '<small class="muted">已满星</small>';
  if (cost) {
    const short = [
      cost.essence > essence ? `精华 ${fmt(cost.essence - essence)}` : '',
      cost.coins > state.coins ? `🪙${fmt(cost.coins - state.coins)}` : '',
    ].filter(Boolean).join(' · ');
    action = `<button class="star-btn ${short ? 'poor' : ''}" data-act="star" data-arg="${f.id}">
      升到 ${stars(f) + 1} 星 · 精华 ${fmt(cost.essence)} · 🪙${fmt(cost.coins)}</button>
      ${short ? `<small class="muted">还差 ${short}</small>` : ''}`;
  }
  return `<div class="star-box">${head}${rows.join('')}${action}</div>`;
}

function renderDebug(): string {
  const speeds = [1, 10, 60, 600].map((v) =>
    `<button class="chip ${clock.speed === v ? 'on' : ''}" data-act="speed" data-arg="${v}">${v}×</button>`).join('');
  const ffs = [[10, '10 分钟'], [60, '1 小时'], [1440, '1 天']].map(([m, label]) =>
    `<button class="chip" data-act="ff" data-arg="${m}">+${label}</button>`).join('');
  const armed = Date.now() < resetArmedUntil;
  return `
    <h2>调试</h2>
    <div class="row"><span class="label">时间流速</span>${speeds}</div>
    <div class="row"><span class="label">快进</span>${ffs}</div>
    <div class="row"><span class="label">其他</span>
      <button class="chip" data-act="coins">+1000 🪙</button>
      <button class="chip" data-act="essence">+100 精华（${escapeHtml(game.catalog.get(selected)?.name ?? '?')}）</button>
      <button class="chip danger" data-act="reset">${armed ? '再点一次确认重置' : '重置存档'}</button>
    </div>`;
}

function render() {
  const t = now();
  setHtml('hud', renderHud(t));
  setHtml('seeds', renderSeeds(t));
  setHtml('farm', renderFarm(t));
  setHtml('codex', renderCodex(t));
  setHtml('debug', renderDebug());
  const el = document.getElementById('toast')!;
  el.textContent = toast.text;
  el.classList.toggle('show', Date.now() < toast.until);
}
setInterval(render, 200);

// ---------- 操作 ----------

function say(text: string) {
  toast = { text, until: Date.now() + 2000 };
}

const STATUS_TEXT: Record<string, string> = {
  locked: '等级不够', purchasable: '还没解锁', upcoming: '还没上线', ended: '已经下架',
};

function act(a: string, arg: string | undefined) {
  const t = now();
  let r: G.Result = { ok: true };
  switch (a) {
    case 'select': {
      const st = G.flowerStatus(game, state, arg!, t);
      if (st === 'ok') selected = arg!;
      else r = { ok: false, reason: STATUS_TEXT[st] ?? st };
      break;
    }
    case 'plot': {
      const i = Number(arg);
      r = state.plots[i] ? G.harvest(game, state, i, t) : G.plant(game, state, i, selected, t);
      break;
    }
    case 'unlock':
      r = G.unlockFlower(game, state, arg!, t);
      if (r.ok) selected = arg!;
      break;
    case 'buy-plot':
      r = G.buyPlot(game, state);
      break;
    case 'star': {
      const f = game.catalog.get(arg!);
      const got = starUp(game, state, arg!, Math.random);
      if (got.ok && f) say(`${f.name}升到 ${stars(f)} 星：获得 ${describeBuff(f, got.buff)}`);
      else r = got;
      break;
    }
    case 'reroll': {
      const [id, slot] = arg!.split(':');
      const f = game.catalog.get(id!);
      const got = reroll(game, state, id!, Number(slot), Math.random);
      if (got.ok && f) say(`刷出 ${describeBuff(f, got.buff)}，选择换不换`);
      else r = got;
      break;
    }
    case 'reroll-replace':
      r = resolveReroll(state, true);
      break;
    case 'reroll-keep':
      r = resolveReroll(state, false);
      break;
    case 'essence':
      state.essence[selected] = (state.essence[selected] ?? 0) + 100;
      break;
    case 'speed':
      setSpeed(Number(arg));
      break;
    case 'ff':
      advance(Number(arg) * 60_000);
      break;
    case 'coins':
      state.coins += 1000;
      break;
    case 'reset':
      if (Date.now() < resetArmedUntil) {
        clock.baseGame = Date.now();
        clock.baseReal = Date.now();
        clock.speed = 1;
        state = G.createState(game, now());
        selected = game.catalog.all()[0]!.id;
        resetArmedUntil = 0;
        save();
      } else {
        resetArmedUntil = Date.now() + 3000;
      }
      break;
    case 'bot':
      location.search = '?bot&pace=250';
      return;
  }
  if (!r.ok) say(r.reason);
  render();
}

// 页面每 200ms 重画一次。真人点击用 pointerdown，避免按下和松开之间按钮被换掉导致点不中；
// 键盘和脚本触发的 click（detail 为 0）照常处理。
function onPress(e: Event) {
  const el = (e.target as HTMLElement).closest<HTMLElement>('[data-act]');
  if (!el) return;
  if (e.type === 'pointerdown' && (e as PointerEvent).button !== 0) return;
  if (e.type === 'click' && (e as MouseEvent).detail !== 0) return;
  act(el.dataset.act!, el.dataset.arg);
}
document.addEventListener('pointerdown', onPress);
document.addEventListener('click', onPress);

render();

// ---------- 自动游戏 ----------

const hook: GardenHook = {
  game,
  state: () => state,
  now,
  advance,
  selected: () => selected,
  toast: () => (Date.now() < toast.until ? toast.text : ''),
  render,
};
(window as unknown as { __garden: GardenHook }).__garden = hook;

if (botMode) {
  const pace = Number(query.get('pace') ?? 250);
  void import('./bot.ts').then((m) => m.startBot(hook, pace));
}
