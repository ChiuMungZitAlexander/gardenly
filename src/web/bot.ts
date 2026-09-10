// 自动游戏：像玩家一样点页面上的按钮，一直玩到收集齐所有花（包括之后才上新的），并把能种的花都升满 3 星。
//
// - 下一步做什么由 game/strategy.ts 决定（和 bun run sim 用的是同一份）。
// - 游戏操作全部靠点按钮，点完检查状态有没有按预期变化；对不上就记进「问题」。
// - 没事可做时直接快进到下一块地成熟，所以「游戏时间」就是一个一直在线的玩家需要的时间。
// - 观看模式（pace > 0）每次点击前停 pace 毫秒，并用橙色框标出要点的按钮。
//
// 跑完在控制台执行 __bot.report() 拿完整记录。
import { describeBuff, MAX_STARS } from '../game/stars.ts';
import { nextMove } from '../game/strategy.ts';
import type { GardenHook } from './hook.ts';

const SPEEDS: [string, number][] = [['🐢 慢', 700], ['正常', 250], ['快', 60], ['⚡ 极速', 0]];
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const fmt = (n: number) => Math.floor(n).toLocaleString('zh-CN');
/** 游戏时间 → 「12:05」（小时:分钟） */
const hm = (ms: number) => {
  const m = Math.floor(ms / 60_000);
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}`;
};
const dur = (ms: number) =>
  ms >= 3600_000 ? `${(ms / 3600_000).toFixed(1)} 小时` : ms >= 60_000 ? `${Math.round(ms / 60_000)} 分钟` : `${Math.round(ms / 1000)} 秒`;

export function startBot(h: GardenHook, initialPace: number) {
  const { catalog } = h.game;
  let pace = initialPace;
  let paused = false;
  let collapsed = false;
  let outcome: '' | 'done' | 'stuck' | 'error' = '';
  let stopReason = '';
  let current = '准备开始';
  let clicks = 0;
  let rerolls = 0;
  const realStart = Date.now();
  const gameStart = h.now();
  const log: { at: number; text: string }[] = [];
  const milestones: { at: number; text: string }[] = [];
  const issues = new Map<string, number>();

  const since = () => h.now() - gameStart;
  const addLog = (text: string) => {
    log.push({ at: since(), text });
    if (log.length > 8) log.shift();
  };
  const issue = (msg: string) => issues.set(msg, (issues.get(msg) ?? 0) + 1);

  // ---------- 面板和光标 ----------

  const cursor = document.createElement('div');
  cursor.id = 'bot-cursor';
  const panel = document.createElement('div');
  panel.id = 'bot-panel';
  panel.innerHTML = '<div id="bp-head"></div><div id="bp-main"></div><div id="bp-ctrl"></div>';
  document.body.append(cursor, panel);
  const parts = new Map<string, string>();
  function put(id: string, html: string) {
    if (parts.get(id) === html) return;
    parts.set(id, html);
    panel.querySelector(`#${id}`)!.innerHTML = html;
  }

  function renderPanel() {
    const s = h.state();
    const all = catalog.all();
    const collected = all.filter((f) => s.harvested[f.id]).length;
    const stars = Object.values(s.stars).reduce((a, b) => a + b.length, 0);
    const status =
      outcome === 'done' ? `✅ 收集齐了，全部升满 ${MAX_STARS} 星`
      : outcome === 'stuck' ? '⚠️ 卡住了'
      : outcome === 'error' ? `⚠️ 停下了：${stopReason}`
      : paused ? '⏸ 已暂停' : '▶️ 自动游戏中';
    const speedBtns = SPEEDS.map(([label, v]) =>
      `<button class="chip ${pace === v ? 'on' : ''}" data-bot="pace" data-v="${v}">${label}</button>`).join('');
    const issueList = [...issues].map(([m, n]) => `<li>${m}${n > 1 ? ` ×${n}` : ''}</li>`).join('');
    const ms = outcome
      ? `<details open><summary>里程碑（游戏时间）</summary><ol class="ms">${milestones
          .map((m) => `<li><code>${hm(m.at)}</code> ${m.text}</li>`).join('')}</ol></details>`
      : '';

    panel.className = collapsed ? 'collapsed' : '';
    // 分块更新、没变的块不动：面板每 300ms 刷新，整块重画会把按钮换掉，真人点不中
    put('bp-head', collapsed
      ? `<button class="chip" data-bot="collapse">🤖 ${status} · 📖 ${collected}/${all.length}</button>`
      : '<div class="bot-head"><b>🤖 自动游戏</b><button class="chip" data-bot="collapse">收起</button></div>');
    put('bp-main', collapsed ? '' : `
      <div class="bot-status">${status}</div>
      <div class="bot-stats">
        已玩 <b>${hm(since())}</b>（游戏时间）· 真实 ${hm(Date.now() - realStart)} · 点击 ${fmt(clicks)} 次<br>
        Lv.${s.level} · 🪙 ${fmt(s.coins)} · 地 ${s.plots.length}/${h.game.rules.maxPlots} · 📖 ${collected}/${all.length}<br>
        ★ ${stars}/${all.length * MAX_STARS} · 刷新 ${fmt(rerolls)} 次
      </div>
      ${outcome ? '' : `<div class="bot-now">正在：${current}</div>`}
      <ol class="bot-log">${log.map((l) => `<li><code>${hm(l.at)}</code> ${l.text}</li>`).join('')}</ol>
      ${issueList ? `<div class="bot-issues">问题：<ul>${issueList}</ul></div>` : ''}
      ${ms}`);
    put('bp-ctrl', collapsed ? '' : `
      <div class="bot-ctrl">${outcome ? '' : speedBtns}</div>
      <div class="bot-ctrl">
        ${outcome ? '' : `<button class="chip" data-bot="pause">${paused ? '继续' : '暂停'}</button>`}
        <button class="chip danger" data-bot="exit">退出（回到自己的存档）</button>
      </div>`);
  }

  panel.addEventListener('click', (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-bot]');
    if (!el) return;
    const a = el.dataset.bot;
    if (a === 'pace') pace = Number(el.dataset.v);
    if (a === 'pause') paused = !paused;
    if (a === 'collapse') collapsed = !collapsed;
    if (a === 'exit') location.href = location.pathname;
    if (pace === 0) cursor.style.display = 'none';
    renderPanel();
  });
  setInterval(renderPanel, 300);

  function pointAt(el: HTMLElement) {
    let r = el.getBoundingClientRect();
    if (r.top < 0 || r.bottom > innerHeight) {
      el.scrollIntoView({ block: 'center' });
      r = el.getBoundingClientRect();
    }
    Object.assign(cursor.style, {
      display: 'block',
      left: `${r.left - 4}px`,
      top: `${r.top - 4}px`,
      width: `${r.width + 8}px`,
      height: `${r.height + 8}px`,
    });
  }

  async function whilePaused() {
    while (paused) await sleep(150);
  }

  /** 找到按钮、（观看模式下）圈出来停一下，然后点它 */
  async function press(selector: string, label: string): Promise<boolean> {
    current = label;
    let el = document.querySelector<HTMLElement>(selector);
    if (!el) {
      h.render();
      el = document.querySelector<HTMLElement>(selector);
    }
    if (!el) {
      fail(`找不到按钮：${label}`);
      return false;
    }
    if (pace > 0) {
      pointAt(el);
      renderPanel();
      await sleep(pace);
      await whilePaused();
      el = document.querySelector<HTMLElement>(selector) ?? el; // 页面每 200ms 重画，按钮可能换了
    }
    el.click();
    clicks++;
    return true;
  }

  // ---------- 一步 ----------

  // 连续失败 5 次就停，免得在同一个坏按钮上死循环
  let failStreak = 0;
  function fail(msg: string) {
    issue(msg);
    if (++failStreak >= 5) {
      outcome = 'error';
      stopReason = '连续 5 次操作没有生效';
    }
  }
  function expect(ok: boolean, what: string): boolean {
    if (ok) {
      failStreak = 0;
      return true;
    }
    const why = h.toast();
    fail(`${what}，但没有生效${why ? `（提示：${why}）` : ''}`);
    return false;
  }

  async function step(): Promise<boolean> {
    const s = h.state();
    const move = nextMove(h.game, s, h.now(), undefined, 'stars');

    switch (move.type) {
      case 'harvest': {
        const f = catalog.get(s.plots[move.plot]!.flowerId);
        const name = f?.name ?? '?';
        const before = { level: s.level, coins: s.coins, n: f ? s.harvested[f.id] ?? 0 : 0 };
        if (!(await press(`[data-act="plot"][data-arg="${move.plot}"]`, `收获 ${name}（第 ${move.plot + 1} 块地）`))) break;
        const after = h.state();
        if (!expect(after.plots[move.plot] === null, `点了收获 ${name}`)) break;
        addLog(`收获 ${name} +${fmt(after.coins - before.coins)} 🪙`);
        if (f && before.n === 0) milestones.push({ at: since(), text: `首次收获 <b>${name}</b>` });
        for (let l = before.level + 1; l <= after.level; l++) {
          const unlocks = catalog.all().filter((x) => x.unlock_level === l).map((x) => x.name);
          milestones.push({ at: since(), text: `升到 ${l} 级${unlocks.length ? `，开放 ${unlocks.join('、')}` : ''}` });
          addLog(`🎉 升到 ${l} 级`);
        }
        break;
      }
      case 'plant': {
        const f = catalog.get(move.flowerId)!;
        if (h.selected() !== f.id) {
          if (!(await press(`[data-act="select"][data-arg="${f.id}"]`, `选种子：${f.name}`))) break;
          if (!expect(h.selected() === f.id, `点了种子 ${f.name}`)) break;
        }
        if (!(await press(`[data-act="plot"][data-arg="${move.plot}"]`, `种 ${f.name}（第 ${move.plot + 1} 块地）`))) break;
        if (!expect(h.state().plots[move.plot]?.flowerId === f.id, `点了空地种 ${f.name}`)) break;
        addLog(`种下 ${f.name} −${fmt(f.seed_cost)} 🪙`);
        break;
      }
      case 'unlock': {
        const f = catalog.get(move.flowerId)!;
        if (!(await press(`[data-act="unlock"][data-arg="${f.id}"]`, `解锁 ${f.name}（🪙${fmt(f.unlock_cost)}）`))) break;
        if (!expect(h.state().unlocked.includes(f.id), `点了解锁 ${f.name}`)) break;
        addLog(`🔓 解锁 ${f.name} −${fmt(f.unlock_cost)} 🪙`);
        milestones.push({ at: since(), text: `解锁 <b>${f.name}</b>（🪙${fmt(f.unlock_cost)}）` });
        break;
      }
      case 'buyPlot': {
        const n = s.plots.length + 1;
        if (!(await press('[data-act="buy-plot"]', `买第 ${n} 块地`))) break;
        if (!expect(h.state().plots.length === n, `点了买第 ${n} 块地`)) break;
        addLog(`买下第 ${n} 块地`);
        milestones.push({ at: since(), text: `买下第 ${n} 块地` });
        break;
      }
      case 'starUp': {
        const f = catalog.get(move.flowerId)!;
        const n = (s.stars[f.id]?.length ?? 0) + 1;
        if (!(await press(`[data-act="star"][data-arg="${f.id}"]`, `${f.name} 升到 ${n} 星`))) break;
        const after = h.state().stars[f.id] ?? [];
        if (!expect(after.length === n, `点了 ${f.name} 升星`)) break;
        const text = `⭐ ${f.name} 升到 ${n} 星：${describeBuff(f, after[n - 1]!)}`;
        addLog(text);
        milestones.push({ at: since(), text });
        break;
      }
      case 'reroll': {
        const f = catalog.get(move.flowerId)!;
        if (!(await press(`[data-act="reroll"][data-arg="${f.id}:${move.slot}"]`, `刷新 ${f.name} 第 ${move.slot + 1} 个 buff`))) break;
        const p = h.state().pendingReroll;
        if (!expect(p?.flowerId === f.id && p.slot === move.slot, `点了刷新 ${f.name}`)) break;
        rerolls++;
        addLog(`🎲 刷新 ${f.name} 第 ${move.slot + 1} 个：刷出 ${describeBuff(f, p!.buff)}`);
        break;
      }
      case 'resolveReroll': {
        const p = s.pendingReroll!;
        const f = catalog.get(p.flowerId);
        const act = move.replace ? 'reroll-replace' : 'reroll-keep';
        if (!(await press(`[data-act="${act}"]`, move.replace ? '换上刷出来的 buff' : '保留原来的 buff'))) break;
        if (!expect(h.state().pendingReroll === null, '点了换上 / 保留')) break;
        if (move.replace && f) addLog(`换上 ${f.name} 的 ${describeBuff(f, p.buff)}`);
        break;
      }
      case 'wait': {
        const ms = move.until - h.now();
        if (ms > 0) {
          h.advance(ms);
          if (ms >= 1000) {
            current = `⏩ 快进 ${dur(ms)}（等花成熟）`;
            addLog(current);
          }
          h.render();
        }
        if (pace > 0) await sleep(Math.min(600, pace * 2));
        break;
      }
      case 'done':
      case 'stuck':
        outcome = move.type;
        if (move.type === 'stuck') issue('没有花在长，钱也不够买任何种子');
        return false;
    }
    return outcome === '';
  }

  async function run() {
    let burst = 0;
    while (true) {
      await whilePaused();
      if (!(await step())) break;
      if (issues.size > 30) {
        outcome = 'error';
        stopReason = '问题太多';
        break;
      }
      if (pace === 0 && ++burst % 30 === 0) await sleep(0); // 让页面喘口气、画出来
    }
    cursor.style.display = 'none';
    current = '';
    h.render();
    renderPanel();
    console.log('[bot] 结束', report());
  }

  function report() {
    return {
      outcome,
      stopReason,
      gameTime: hm(since()),
      realTime: hm(Date.now() - realStart),
      clicks,
      state: structuredClone(h.state()),
      milestones: milestones.map((m) => ({ at: hm(m.at), text: m.text.replace(/<[^>]+>/g, '') })),
      issues: Object.fromEntries(issues),
    };
  }
  (window as unknown as { __bot: { report: typeof report } }).__bot = { report };

  renderPanel();
  void run();
}
