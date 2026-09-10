import { expect, test } from 'vitest';
import { nextVisitAfter, simulate, type Schedule } from './simulate.ts';
import { at, testGame } from './test-helpers.ts';

// 北京时间 8:00–24:00 每 2 小时上线一次
const SCHEDULE: Schedule = {
  everyMin: 120, sessionMin: 10, firstSessionMin: 30, wakeHour: 8, sleepHour: 24, tzHours: 8,
};

test('the next visit is the next slot of the day', () => {
  expect(nextVisitAfter(at('2026-12-07T21:30:00+08:00'), SCHEDULE)).toBe(at('2026-12-07T22:00:00+08:00'));
});

test('a visit time that has just started does not count as next', () => {
  expect(nextVisitAfter(at('2026-12-07T22:00:00+08:00'), SCHEDULE)).toBe(at('2026-12-08T08:00:00+08:00'));
});

test('after the last slot of the day, the next visit is after waking up', () => {
  expect(nextVisitAfter(at('2026-12-07T23:10:00+08:00'), SCHEDULE)).toBe(at('2026-12-08T08:00:00+08:00'));
});

test('a scheduled player only acts while online', () => {
  const start = at('2026-12-07T23:50:00+08:00');
  const r = simulate(testGame(), start, { schedule: SCHEDULE, maxMs: 9 * 3600_000 });
  // 23:50 开局玩 30 分钟到 0:20，之后要到 8:00 才上线
  const actions = r.actionTimes.filter((t) => t > start + 30 * 60_000);
  expect(actions.length).toBeGreaterThan(0);
  expect(Math.min(...actions)).toBe(at('2026-12-08T08:00:00+08:00'));
});

test('records the state at the end of each day', () => {
  const start = at('2026-12-07T20:00:00+08:00');
  const r = simulate(testGame(), start, { maxMs: 30 * 3600_000 });
  expect(r.days[0]?.day).toBe(1);
  expect(r.days[1]?.day).toBe(2);
});

test('endless goal keeps playing after collection and stars flowers', () => {
  const r = simulate(testGame(), at('2026-12-14T00:00:00+08:00'), { goal: 'endless', maxMs: 3 * 86400_000 });
  expect(r.outcome).toBe('timeout');
  expect(r.milestones.some((m) => m.kind === 'collected')).toBe(true);
  expect(r.milestones.some((m) => m.kind === 'star')).toBe(true);
  expect(r.days.at(-1)!.stars).toBeGreaterThan(0);
});

test('the same seed gives the same run', () => {
  const run = () => simulate(testGame(), at('2026-12-14T00:00:00+08:00'), { goal: 'endless', maxMs: 86400_000, seed: 7 });
  const a = run();
  const b = run();
  expect(a.days).toEqual(b.days);
  expect(a.milestones).toEqual(b.milestones);
});
