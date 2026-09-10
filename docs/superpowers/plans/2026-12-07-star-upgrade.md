# 升星（升阶）Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Flowers can be upgraded to 3 stars with their own essence plus coins; each star rolls a tiered buff (essence / coins / grow time) that can be rerolled for coins, and the sim and bot play it.

**Architecture:** New `src/game/stars.ts` holds buff rolling, star-up, reroll and buff totals; `engine.ts` uses `buffTotals` in `plant`/`harvest`. Per-flower star numbers live in each flower's yaml (validated in `catalog.ts`); global numbers (open level, tier odds) in `config.ts`. Strategy gains star/reroll moves shared by `bun run sim` and the web bot.

**Tech Stack:** TypeScript (Node type stripping), zod 4, yaml, vitest, vite. Commands via bun.

**Spec:** `docs/superpowers/specs/2026-12-07-star-upgrade-design.md`

## Global Constraints

- Commands: `bun run test`, `bun run typecheck`, `bun run sim`, `bun run dev`; never npm/npx.
- Not a git repo: no commit steps. Each task ends with `bun run test` and `bun run typecheck` both clean.
- Engine stays pure: no DOM; time (`now`) and randomness (`rng: () => number` in [0,1)) are passed in.
- All player-facing text is Chinese; comments follow the existing Chinese style.
- Max 3 stars per flower; 5 buff tiers; buff types `essence | coins | grow`, each 1/3.
- Star upgrades open at level 20 (`RULES.starLevel = 20`); tier weights `[50, 25, 15, 7, 3]`.
- Grow buff percentages add up; `3 × buffs.grow[4] ≤ 90`.
- Essence is per flower and never crosses flowers.
- Save version 2 → 3; v2 saves are migrated, not reset.
- Schema problems keep the existing format `<file>: <path>: <message>`.

## Review Focus

1. Page reload while a reroll candidate is waiting → the candidate is still there afterwards (Task 2: JSON round-trip test).
2. Loading a v2 save with flowers still growing → no reset, timers unchanged (Task 2: migration test).
3. A flower removed from the yaml while the save still has its stars / essence / candidate → no crash, buffs count as zero (Task 2: unknown-flower test; Task 5: UI skips unknown ids).
4. Double press on reroll, or reroll while a candidate is waiting → refused without charging coins (Task 2: pending test).
5. `rng()` returning values near 1 → never an out-of-range type or tier (Task 2: rollBuff edge test).

---

### Task 1: Flower star fields — schema, starting values, docs

**Files:**
- Modify: `src/flowers/catalog.ts` (FlowerSchema)
- Modify: `src/flowers/catalog.test.ts` (VALID + new tests)
- Modify: `src/game/test-helpers.ts` (default star fields for test flowers)
- Modify: `content/flowers/*.yaml` (16 files, generated)
- Create (scratch, not in repo): `/private/tmp/claude-501/s/157881398455/scratchpad/gen-star-fields.ts`
- Modify: `README.md` (「花的字段」)

**Interfaces:**
- Produces: `FlowerDef` gains
  `essence: number`, `stars: { essence: number; coins: number }[]` (length 3),
  `reroll_cost: number`, `buffs: { essence: number[]; coins: number[]; grow: number[] }` (each length 5).

- [ ] **Step 1: Write failing catalog tests.** Add the new block to `VALID`:

```yaml
essence: 1
stars:
  - { essence: 2, coins: 5 }
  - { essence: 4, coins: 10 }
  - { essence: 8, coins: 20 }
reroll_cost: 3
buffs:
  essence: [1, 2, 3, 4, 5]
  coins: [1, 2, 3, 4, 5]
  grow: [10, 15, 20, 25, 30]
```

(`withField` only drops single lines; for nested keys add a helper `withBlock(yaml, key, block | null)` that drops the key line plus its indented lines.) New tests:
  - `reads star fields` → `get('rose')?.stars[2]` equals `{ essence: 8, coins: 20 }`, `buffs.grow[4]` is 30.
  - `reports missing star fields` → removing `stars` gives exactly one problem matching `/^rose\.yaml: stars:/`.
  - `rejects stars that are not exactly 3 levels` → 2 entries → `/^rose\.yaml: stars:/`.
  - `rejects buff values that go down` → `coins: [1, 2, 1, 4, 5]` → `/^rose\.yaml: buffs\.coins:/`.
  - `rejects grow buffs that could add up past 90%` → `grow: [10, 15, 20, 25, 31]` → `/^rose\.yaml: buffs\.grow:/`.
  - Real content: `daisy` has `essence >= 1` and `stars` of length 3.

- [ ] **Step 2: Run** `bun run test -- src/flowers` — expected: new tests FAIL (unknown keys rejected by strictObject).

- [ ] **Step 3: Extend `FlowerSchema`.** `essence: z.int().positive()`; `stars: z.array(z.strictObject({ essence: z.int().positive(), coins: z.int().positive() })).length(3)`; `reroll_cost: z.int().positive()`; `buffs: z.strictObject({ essence, coins, grow })` where each is a length-5 array (`grow` ints 1–99, others positive ints) refined as non-decreasing (message `must not go down from one level to the next`); plus an object-level `.refine` with `path: ['buffs', 'grow']`, message `three level-5 grow buffs must add up to at most 90`.

- [ ] **Step 4: Add the same block to test flowers** in `test-helpers.ts` `flower()` defaults (flow YAML strings, e.g. `stars: '[{essence: 2, coins: 5}, {essence: 4, coins: 10}, {essence: 8, coins: 20}]'`), overridable per flower.

- [ ] **Step 5: Write and run the generator** (node script in the scratchpad, takes the content dir as an argument). For each yaml it strips any existing block starting at the line `# 升星` and appends a fresh one with Chinese comments like the spec's example. Formulas (`seed`, `sell`, `grow` = the flower's `seed_cost`, `sell_price`, `grow_seconds`):
  - `essence = max(1, round(grow / 600))`
  - `stars[k].essence = max(1, round(H[k] * 3600 / grow)) * essence`, `H = [2, 6, 16]`
  - `stars[k].coins = seed * [20, 60, 160][k]`
  - `reroll_cost = seed * 10`
  - `buffs.essence = essence * [1, 2, 3, 4, 5]`
  - `buffs.coins = [0.05, 0.10, 0.15, 0.20, 0.30].map(p => max(1, round(sell * p)))`
  - `buffs.grow = [4, 8, 12, 16, 20]`

  The constants live at the top of the script so Task 7 can re-run it.

- [ ] **Step 6: README.** Under 「花的字段」 add the star fields, one line each, matching the yaml comments; note that 升星 opens at level 20 and the tier odds are in `src/game/config.ts`.

- [ ] **Step 7: Verify** `bun run test` and `bun run typecheck` — all pass (existing 67 tests plus the new ones).

---

### Task 2: Star engine — essence, buffs, star-up, reroll, save migration

**Files:**
- Create: `src/game/stars.ts`, `src/game/stars.test.ts`
- Modify: `src/game/engine.ts` (state v3, Plot.growMs, plant/harvest/readyAt, createState, migrateState)
- Modify: `src/game/engine.test.ts` (expect `growMs`, v3 fields)
- Modify: `src/game/config.ts` (`starLevel: 20`, `tierWeights: [50, 25, 15, 7, 3]`)
- Modify: `src/game/test-helpers.ts` (rules `starLevel: 5`, `tierWeights: [50, 25, 15, 7, 3]`; export `rngOf`)
- Modify: `src/web/main.ts` (`loadSave` only)

**Interfaces:**
- Consumes: Task 1 `FlowerDef` star fields.
- Produces (`engine.ts`):
  - `Rules` += `starLevel: number; tierWeights: readonly number[]`
  - `Plot` += `growMs: number` (grow time fixed at planting)
  - `GameState`: `version: 3`, += `essence: Record<string, number>; stars: Record<string, Buff[]>; pendingReroll: PendingReroll | null`
  - `readyAt(game, plot)` = `plot.plantedAt + plot.growMs`
  - `migrateState(game: Game, raw: unknown): GameState | null` — accepts v2 or v3, else null
- Produces (`stars.ts`):
  - `type Rng = () => number`; `const BUFF_TYPES = ['essence', 'coins', 'grow'] as const`; `type BuffType`; `interface Buff { type: BuffType; tier: number }`; `interface PendingReroll { flowerId: string; slot: number; buff: Buff }`; `const MAX_STARS = 3`
  - `type BuffResult = { ok: true; buff: Buff } | { ok: false; reason: string }`
  - `rollBuff(weights: readonly number[], minTier: number, rng: Rng): Buff` — first `rng()` picks type `BUFF_TYPES[min(2, floor(r*3))]`, second picks tier among tiers ≥ `minTier` by weight (walk cumulative weights; result clamped to 5)
  - `buffTotals(game, state, flowerId): { essence: number; coins: number; growPct: number }` — zeros for unknown flowers
  - `effectiveGrowMs(game, state, flowerId): number` = `round(grow_seconds*1000*(1 - growPct/100))`
  - `harvestYield(game, state, flowerId): { coins: number; essence: number; xp: number }` (`sell_price + coins`, `essence + essence`, `xp`)
  - `nextStarCost(game, state, flowerId): { essence: number; coins: number } | null` (null at 3 stars or unknown)
  - `starUp(game, state, flowerId, rng): BuffResult`
  - `reroll(game, state, flowerId, slot, rng): BuffResult` — charges `reroll_cost`, stores the candidate in `pendingReroll`
  - `resolveReroll(state, replace: boolean): Result`
  - `describeBuff(f: FlowerDef, b: Buff, withTier = true): string` → `精华 +3（4 级）`, `金币 +38（3 级）`, `时间 −12%（3 级）`; without tier: `时间 −12%`
  - `seededRng(seed: number): Rng` (mulberry32)
  - Failure reasons: `${starLevel} 级开放升星`, `已经满星了`, `精华不够`, `金币不够`, `没有这种花`, `这个星位还没有 buff`, `先决定上一次刷新的结果`, `没有待选的 buff`

- [ ] **Step 1: Write failing tests in `stars.test.ts`** (`rngOf(...xs)` returns the values in order, cycling). Test flowers use the Task 1 test block (`stars` 2/5, 4/10, 8/20; `reroll_cost` 3; buffs essence/coins `[1..5]`, grow `[10,15,20,25,30]`).
  - `harvest drops the flower's own essence` → plant/harvest `fast` → `s.essence` equals `{ fast: 1 }`.
  - `rollBuff picks the type from the first roll` → rng 0 → essence, 0.34 → coins, 0.999999 → grow.
  - `rollBuff picks the tier by weight` → minTier 1: 0.49 → 1, 0.5 → 2, 0.9699 → 4, 0.97 → 5; minTier 4: 0.69 → 4, 0.7 → 5; minTier 5: 0 → 5, 0.999999 → 5.
  - `star up below the open level is refused` → level 4 → `{ ok: false, reason: '5 级开放升星' }`, nothing charged.
  - `star up with exactly enough essence and coins` → level 5, essence.fast 2, coins 5, `rngOf(0.5, 0)` → `{ ok: true, buff: { type: 'coins', tier: 1 } }`, essence 0, coins 0, `stars.fast` = `[{ type: 'coins', tier: 1 }]`.
  - `star up without enough essence or coins is refused and charges nothing` (essence 1; then coins 4).
  - `nextStarCost` → `{ essence: 2, coins: 5 }` fresh; `null` with 3 stars; `starUp` at 3 stars → `已经满星了`.
  - `buffs change what a harvest pays` → `stars.fast = [{coins,2},{coins,1},{essence,3}]` → `harvestYield` = `{ coins: 6, essence: 4, xp: 1 }`, and `harvest` adds exactly that.
  - `grow buffs shorten new plantings only` → plant fast (growMs 10000); set `stars.fast = [{grow,3}]` → `readyAt` still `NOW + 10_000`; plant on plot 1 → growMs 8000.
  - `reroll charges coins and waits for a decision` → level 5, `stars.fast = [{essence,2}]`, coins 3, `rngOf(0.99, 0)` → ok, buff `{ grow, 2 }`, coins 0, `pendingReroll` = `{ flowerId: 'fast', slot: 0, buff: { type: 'grow', tier: 2 } }`, `stars.fast` unchanged.
  - `reroll is refused without charging` for: empty slot, too few coins, a candidate already waiting.
  - `resolveReroll` → replace=true puts the candidate in the slot; false leaves it; both clear `pendingReroll`; with none waiting → `没有待选的 buff`.
  - `buffTotals ignores a flower that is no longer in the catalog` → `stars.gone = [{coins,5}]` → zeros.
  - Engine tests (in `engine.test.ts`): new game has `version: 3`, `essence: {}`, `stars: {}`, `pendingReroll: null`; plant test expects `growMs: 10_000`.
  - Migration: v2 JSON with plot `{ flowerId: 'fast', plantedAt: NOW }` → v3 with the new empty fields and `growMs: 10_000`; plot of unknown flower → `growMs: 0`; `JSON.parse(JSON.stringify(state))` of a v3 state with a pending candidate → `migrateState` returns an equal state; `{ version: 1 }` and `null` → `null`.

- [ ] **Step 2: Run** `bun run test -- src/game` — expected: FAIL (module `./stars.ts` not found).

- [ ] **Step 3: Implement** `stars.ts` per Interfaces (type-only imports from `engine.ts` to avoid a runtime cycle); update `engine.ts`: `createState` adds the v3 fields, `plant` stores `growMs: effectiveGrowMs(...)`, `harvest` adds `harvestYield` coins and essence, `readyAt` uses `plot.growMs`; add `migrateState`. In `main.ts`, `loadSave` replaces the `version !== 2` check with `G.migrateState(game, data.state)` (null → new game). `starUp`/`reroll` require `state.level >= rules.starLevel`; neither cares about the flower's release status, only that it is in the catalog.

- [ ] **Step 4: Run** `bun run test` and `bun run typecheck` — all pass. (`strategy.ts` may need minimal type fixes to compile; anything beyond that belongs to later tasks.)

---

### Task 3: Strategy — buff-aware planting, star-up, reroll

**Files:**
- Modify: `src/game/strategy.ts`, `src/game/strategy.test.ts`

**Interfaces:**
- Consumes: Task 2 `stars.ts` functions.
- Produces:
  - `Move` += `{ type: 'starUp'; flowerId: string } | { type: 'reroll'; flowerId: string; slot: number } | { type: 'resolveReroll'; replace: boolean }`
  - `type Goal = 'collect' | 'stars' | 'endless'`
  - `nextMove(game, state, now, visit?: Visit, goal: Goal = 'collect'): Move`
  - `isCollected(game, state, now): boolean` (the current "missing" check)
  - `buffScore(state, flowerId, b: Buff): number` → 0 for an essence buff on a 3-star flower, else `b.tier`

Decision order in `nextMove`:
1. harvest a grown plot (unchanged)
2. `done`: `collect` → when collected; `stars` → collected and every flower with status `ok` has 3 stars; `endless` → never
3. a waiting candidate → `resolveReroll` with `replace = buffScore(candidate) > buffScore(current)`
4. empty plot → plant: (a) never-harvested flower not already growing (unchanged); (b) if `level >= starLevel`: the plantable flower with stars < 3 whose remaining essence to 3 stars (`sum of remaining stars[k].essence − held`) is not yet covered by what is already growing, maximising `harvestYield.essence / remaining / cycleHours` (cycle as in `valuePerHour`), ties by value per hour; (c) else most value per hour
5. no empty plot → unlock (unchanged) → buy plot (unchanged) → `starUp` the affordable flower with the lowest next coin cost (only `level >= starLevel`) → `reroll` the slot with the lowest `buffScore` that is not final (final = tier 5 and not essence), ties by lower `reroll_cost`, only if `coins − reserve >= reroll_cost`; `reserve = (largest next-star coin cost among status-ok flowers below 3 stars, else 0) + plots × (largest seed_cost among status-ok flowers)`
6. wait / stuck (unchanged)

`valuePerHour` uses `harvestYield(...).coins` and `effectiveGrowMs(...)` instead of the raw yaml values.

- [ ] **Step 1: Write failing tests** (all existing tests stay unchanged and must still pass):
  - `plants a flower whose coin buffs make it the most profitable` → `stars.fast = 3 × {coins,5}`, everything harvested → plants `fast`.
  - `resolves a waiting reroll before anything else, keeping the better buff` → `stars.fast=[{coins,1}]`, candidate `{grow,3}` → `{ type: 'resolveReroll', replace: true }`; current `{coins,3}` vs candidate `{essence,3}` on a 1-star flower → `replace: false`.
  - `replaces a useless essence buff on a maxed flower` → fast 3 stars with slot 0 `{essence,5}`, candidate `{coins,5}` → `replace: true`.
  - `stars up an affordable flower once every plot is busy` → level 5, both plots growing, essence.mid 2, coins 5 → `{ type: 'starUp', flowerId: 'mid' }`; same at level 4 → `wait`.
  - `after the open level, plants for essence a flower still short of 3 stars` → level 5, everything harvested, mid at 3 stars → plants `fast` (at level 4 the same state plants `mid`).
  - `rerolls the weakest buff with spare coins` → 3 plots all growing `sleepy`, `unlocked: ['slow']`, every status-ok flower 3 stars of `{grow,5}` except `fast` slot 1 `{coins,2}`, coins 1000 → `{ type: 'reroll', flowerId: 'fast', slot: 1 }`; with coins 2 → `wait`.
  - `goal stars is done only when collected and every plantable flower has 3 stars`; `goal endless is never done`.

- [ ] **Step 2: Run** `bun run test -- src/game/strategy` — expected: new tests FAIL.

- [ ] **Step 3: Implement** per the decision order above.

- [ ] **Step 4: Run** `bun run test` and `bun run typecheck` — all pass.

---

### Task 4: Simulation keeps playing after collection

**Files:**
- Modify: `src/game/simulate.ts`, `src/game/simulate.test.ts`, `src/sim.ts`, `README.md` (「数值」)

**Interfaces:**
- Consumes: Task 3 `nextMove(..., goal)`, `isCollected`; Task 2 `starUp`, `reroll`, `resolveReroll`, `seededRng`, `describeBuff`.
- Produces:
  - `SimOptions` += `goal?: Goal` (default `'collect'`), `seed?: number` (default 1)
  - `Milestone.kind` += `'star' | 'collected'`; `Milestone` += `stars?: number`
  - `DaySnapshot` += `stars: number` (total stars), `rerolls: number` (rerolls that day)
  - `SimResult` += `rerolls: number`

- [ ] **Step 1: Write failing tests** in `simulate.test.ts`:
  - `endless goal keeps playing after collection and stars flowers` → `simulate(testGame(), at('2026-12-14T00:00:00+08:00'), { goal: 'endless', maxMs: 3 * 86400_000 })` → `outcome` `'timeout'`; has a `'collected'` milestone and at least one `'star'` milestone; last day snapshot `stars > 0`.
  - `the same seed gives the same run` → two runs with `seed: 7` have equal `days` and `milestones`.

- [ ] **Step 2: Run** `bun run test -- src/game/simulate` — expected: FAIL.

- [ ] **Step 3: Implement.** Handle the three new moves (count them in `actionTimes`); record `'collected'` the first time `isCollected` is true after a harvest; record `'star'` milestones with text `${name} 升到 ${n} 星：${describeBuff}`; count rerolls per day.

- [ ] **Step 4: Update `src/sim.ts`:** both players run with `goal: 'endless'`, `maxMs: 30 days`. Output:
  - Flower table: add columns `A 满星` and `B 满星` (time of the third `'star'` milestone).
  - Summary rows: `收集齐` from the `'collected'` milestone; new row `全部满星`.
  - Daily table: `Lv / 地 / 金币 / 星 / 刷新` for A and B.
  - Last line per player: buff mix at the end, e.g. `buff：精华 3 · 金币 20 · 时间 25；5 级 30 个`.

  README 「数值」: the sim now runs to day 30 and shows stars and rerolls.

- [ ] **Step 5: Run** `bun run test`, `bun run typecheck`, `bun run sim` — tests pass, the sim prints the new columns without errors.

---

### Task 5: Web UI for stars and rerolls

**Files:**
- Modify: `src/web/main.ts`, `src/web/style.css`
- Create (if missing): `.claude/launch.json` with a `garden` config running `bun run dev` on port 5180

**Interfaces:**
- Consumes: Task 2 functions; `migrateState` for loading saves.
- Produces (DOM contract used by Task 6): buttons `[data-act="star"][data-arg="<flowerId>"]`, `[data-act="reroll"][data-arg="<flowerId>:<slot>"]`, `[data-act="reroll-replace"]`, `[data-act="reroll-keep"]`, debug `[data-act="essence"]`.

- [ ] **Step 1: Actions.** New `act` cases `star`, `reroll` (arg `<flowerId>:<slot>`), `reroll-replace`, `reroll-keep`, `essence` (+100 to the selected flower); rng is `Math.random`; failures go through the existing `say(reason)`.

- [ ] **Step 2: Codex card** (layout as in the spec's sketch): stars `★★☆` after the name; `<花名>精华 N`; one row per buff `①/②/③ <describeBuff(f, b, false)> <tier badge> [刷新 🪙cost]`; under the slot with a candidate: `→ <candidate>  [换上] [保留原来的]`; star button `升到 N 星 · 精华 X · 🪙Y` (class `poor` and a `还差 …` line when short), `已满星` at 3 stars; below level 20 only the essence count and `🔒 20 级开放升星`. Tier badges `t1`–`t5` reuse the five rarity colors. Ids in `state.stars` / `state.essence` that the catalog no longer knows are skipped.

- [ ] **Step 3: Elsewhere.** Seed buttons show stars and `effectiveGrowMs`; growing plots use `plot.growMs` for the bar; ready plots show `+coins 🪙 · +xp 经验 · +essence 精华` from `harvestYield`; codex 「每小时赚」 uses `harvestYield` and `effectiveGrowMs`. Toasts: star up → `${name}升到 ${n} 星：获得 ${describeBuff}`; reroll → `刷出 ${describeBuff}，选择换不换`. Debug row: `+100 精华（<选中的花>）`.

- [ ] **Step 4: Verify in the browser.** Start `garden` with the preview tool. In the console: `__garden.state().level = 20; __garden.state().essence.daisy = 10000; __garden.state().coins = 100000`. Then click 升星 three times on the 雏菊 card, 刷新 a slot, and 换上 → each changes the card as expected; reload the page with a candidate waiting → it is still shown; console has no errors.

---

### Task 6: Bot plays stars

**Files:**
- Modify: `src/web/bot.ts`

**Interfaces:**
- Consumes: Task 3 moves and `nextMove(..., 'stars')`; Task 5 DOM contract.

- [ ] **Step 1: Implement.** `nextMove(h.game, s, h.now(), undefined, 'stars')`. New cases press the Task 5 buttons and `expect` the state change (star count +1; `pendingReroll` set; `pendingReroll` cleared). Log lines and milestones: `⭐ ${name} 升到 ${n} 星：${describeBuff}`, `🎲 刷新 …`. Done status text: `✅ 全部升满 3 星`. Panel stats add total stars and reroll count.

- [ ] **Step 2: Verify.** Open `http://localhost:5180/?bot&pace=0`; wait until the panel shows `✅ 全部升满 3 星`; `__bot.report()` has `outcome: 'done'` and an empty `issues`.

---

### Task 7: Tune the numbers against the targets

**Files:**
- Modify: `content/flowers/*.yaml` (via the Task 1 generator), maybe `src/game/config.ts` `tierWeights`
- Modify: `docs/superpowers/specs/2026-12-07-star-upgrade-design.md` (「初始数值和节奏目标」 records the final formulas)

- [ ] **Step 1: Run `bun run sim`** and check:
  - B reaches level 20 on days 7–10, A about day 3 (unchanged from before).
  - B has every flower at 3 stars around day 30.
  - B's coins grow clearly slower during the star phase than the ~100k/day before.
  - No buff type is clearly best: for each flower, a level-5 coins buff and a level-5 grow buff change profit per hour by a similar amount (compute in a scratch script from the yaml).
  - A starred cheap flower (雏菊, 三色堇) does not out-earn the top flowers.
- [ ] **Step 2: Adjust** only the generator constants (`H`, coin multipliers, reroll multiplier, buff percentages), per-flower yaml values, or `tierWeights`; re-run the generator and the sim. Do not change gameplay rules. Stop when the checks hold, or after a few rounds report the closest result to the user with the sim output.
- [ ] **Step 3: Final check** `bun run test`, `bun run typecheck`, the bot run from Task 6.
