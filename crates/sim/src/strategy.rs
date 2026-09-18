//! 模拟玩家和机器人共用的玩法策略：看着存档决定下一步做什么。
//!
//! 每次只给一步（[`next_action`]），调用方执行完拿到新存档再问下一步，直到没事可做。
//! 策略是贪心的，按这个顺序：
//!
//! 1. 收获熟了的花
//! 2. 有刷新出来的 buff 就决定换不换（等级更高才换）
//! 3. 市场上卖出的组，把金币收回来
//! 4. 花币够就买花瓶；没有花瓶等着买时，花币够就解锁最便宜的花
//! 5. 订单要的花还种不了（没解锁或者下架了），手里也没有现成的花艺，就拒绝
//! 6. 交订单、上架、插花（见下面「花艺给谁」）
//! 7. 玩家等级到了以后，精华和金币够就给花升级
//! 8. 金币够就买市场位或者下一块地（见 [`SLOT_PATIENCE`]）
//! 9. 地和市场位都买满以后，金币多就刷新最差的 buff
//! 10. 给播了种的地浇水
//! 11. 有水就在空地上播种：种「花艺给谁」里排在最前面、还缺的那种花；都不缺就种库存最少的花
//!
//! # 花艺给谁
//!
//! 要花艺的有两处：市场位（一个位子一组）和手上的订单。金币主要靠市场，花币只有订单给，
//! 所以手里的花艺、仓库里的花、地里快熟的花，按下面的顺序一处一处分下去，
//! 排在前面的先拿，还缺的花也先种：
//!
//! 1. 等级到了、花瓶还没买的时候，先做订单攒花币：新花瓶的花艺卖得贵，越早买越好
//! 2. 空着的市场位
//! 3. 有花等着用花币解锁的时候，订单排在这里
//! 4. 已经上架的市场位：给它备好下一组，一卖出就能接着上架
//! 5. 没有东西要用花币买的时候，订单排在最后
//!
//! 给一个市场位备哪种花艺，见 [`Pool::target`]：位子空一分钟就少挣一分钟的钱，
//! 所以赶得上的里面挑最贵的；都赶不上，就看晚多久、便宜多少，挑最划算的。
//! 花要多久长出来、人什么时候在线都算在里面，所以地少的时候先卖长得快的，
//! 下线前则种上慢而值钱的，回来正好上架。

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use engine::{
    Arrangement, Config, FlowerStatus, MarketSlot, Millis, Order, OrderSlot, PlayerState, Plot,
    Vase, VaseStatus,
};

/// 策略要做的一步，和客户端能发的操作一一对应
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Harvest {
        plot: usize,
    },
    ResolveReroll {
        replace: bool,
    },
    MarketCollect {
        slot: usize,
    },
    UnlockVase {
        vase_id: String,
    },
    UnlockFlower {
        flower_id: String,
    },
    RejectOrder {
        slot: usize,
    },
    CompleteOrder {
        slot: usize,
    },
    MarketList {
        slot: usize,
        arrangement: Arrangement,
    },
    Arrange {
        arrangement: Arrangement,
        qty: i64,
    },
    LevelUp {
        flower_id: String,
    },
    BuyMarketSlot,
    BuyPlot,
    Reroll {
        flower_id: String,
        slot: usize,
    },
    Water {
        plot: usize,
    },
    Plant {
        plot: usize,
        flower_id: String,
    },
}

/// 刷新时金币至少要有刷新价的这么多倍才刷，免得把钱花光
const REROLL_RESERVE: i64 = 5;

/// 市场位和地都要金币。市场位个个都占着（多一个也用得上）、而且下一块地的价钱
/// 已经超过下一个市场位的这么多分之一时，先攒钱买市场位，不买地。
/// 便宜的地马上能多种花，所以先买；地贵了以后，多一个市场位回本更快。
pub const SLOT_PATIENCE: i64 = 4;

/// 下一步做什么；没有要做的就是 None。
/// `visit_at(t)` 是 t 那一刻或之后玩家最早什么时候在线，
/// 用来估一组花艺最早什么时候能上架、卖出的金币什么时候能收。
pub fn next_action(
    state: &PlayerState,
    config: &Config,
    now: Millis,
    visit_at: &dyn Fn(Millis) -> Millis,
) -> Option<Action> {
    let rules = config.rules();

    if let Some(plot) = state
        .plots
        .iter()
        .position(|p| p.ready_at().is_some_and(|at| at <= now))
    {
        return Some(Action::Harvest { plot });
    }

    if let Some(p) = &state.pending_reroll {
        let current = state.buffs(&p.flower_id).get(p.slot).map_or(0, |b| b.tier);
        return Some(Action::ResolveReroll {
            replace: p.buff.tier > current,
        });
    }

    if let Some(slot) = state
        .market
        .iter()
        .position(|m| m.ready_at().is_some_and(|at| at <= now))
    {
        return Some(Action::MarketCollect { slot });
    }

    let wanted = Wanted::of(state, config, now);
    if let Some(action) = wanted.buy(state) {
        return Some(action);
    }

    for (slot, order) in state.orders.iter().enumerate() {
        if let OrderSlot::Open(order) = order
            && !can_be_made(state, config, order, now)
        {
            return Some(Action::RejectOrder { slot });
        }
    }

    let plan = plan(state, config, now, visit_at, &wanted);
    if let Some(action) = plan.action {
        return Some(action);
    }

    if state.level >= rules.flower_upgrade_level {
        for f in config.flowers() {
            if let Some(cost) = state.next_level_cost(config, &f.id)
                && state.essence(&f.id) >= cost.essence
                && state.coins >= cost.coins
            {
                return Some(Action::LevelUp {
                    flower_id: f.id.clone(),
                });
            }
        }
    }

    if let Some(action) = spend_coins(state, config) {
        return Some(action);
    }

    if state.water_now(config, now) >= rules.water_per_plot {
        if let Some(plot) = state
            .plots
            .iter()
            .position(|p| matches!(p, Plot::Planted { .. }))
        {
            return Some(Action::Water { plot });
        }
        if let Some(plot) = state.plots.iter().position(|p| matches!(p, Plot::Empty))
            && let Some(flower_id) = plan.plant
        {
            return Some(Action::Plant { plot, flower_id });
        }
    }
    None
}

/// 现在有什么等着用花币买
struct Wanted<'c> {
    /// 等级到了、还没买的花瓶里最便宜的一个，和它的价钱
    vase: Option<(&'c Vase, i64)>,
    /// 等级到了、还没解锁的花里最便宜的一种，和它的价钱
    flower: Option<(&'c str, i64)>,
}

impl<'c> Wanted<'c> {
    fn of(state: &PlayerState, config: &'c Config, now: Millis) -> Self {
        let vase = config
            .vases()
            .iter()
            .filter_map(|v| match state.vase_status(config, &v.id) {
                VaseStatus::Purchasable { cost } => Some((v, cost)),
                _ => None,
            })
            .min_by_key(|(_, cost)| *cost);
        let flower = config
            .flowers()
            .iter()
            .filter_map(|f| match state.flower_status(config, &f.id, now) {
                FlowerStatus::Purchasable { cost } => Some((f.id.as_str(), cost)),
                _ => None,
            })
            .min_by_key(|(_, cost)| *cost);
        Self { vase, flower }
    }

    /// 花币够就买花瓶；有花瓶等着买时花币先攒着，否则解锁最便宜的花
    fn buy(&self, state: &PlayerState) -> Option<Action> {
        if let Some((vase, cost)) = self.vase {
            return (cost <= state.flower_coins).then(|| Action::UnlockVase {
                vase_id: vase.id.clone(),
            });
        }
        let (flower_id, cost) = self.flower?;
        (cost <= state.flower_coins).then(|| Action::UnlockFlower {
            flower_id: flower_id.to_owned(),
        })
    }
}

/// 这张订单做得出来吗：要的花都能种，或者手里已经有够数的花艺
fn can_be_made(state: &PlayerState, config: &Config, order: &Order, now: Millis) -> bool {
    order.items.iter().all(|item| {
        state.arrangement_stock(&item.arrangement) >= item.qty
            || (state.has_vase(config, &item.arrangement.vase_id)
                && item
                    .arrangement
                    .flowers
                    .iter()
                    .all(|id| state.flower_status(config, id, now) == FlowerStatus::Ok))
    })
}

/// 买市场位、买地、刷新 buff 里现在该做的一件；该攒钱的时候是 None
fn spend_coins(state: &PlayerState, config: &Config) -> Option<Action> {
    let slot = state.next_market_slot(config);
    let plot = state.next_plot(config);
    // 有位子空着说明花艺还供不上，再多一个位子也没用
    let slots_all_busy = state
        .market
        .iter()
        .all(|m| matches!(m, MarketSlot::Listed { .. }));
    match (slot, plot) {
        (Some(slot), Some(plot)) if slots_all_busy && plot.cost * SLOT_PATIENCE > slot.cost => {
            (state.coins >= slot.cost).then_some(Action::BuyMarketSlot)
        }
        (Some(slot), None) if slots_all_busy => {
            (state.coins >= slot.cost).then_some(Action::BuyMarketSlot)
        }
        (_, Some(plot)) => (state.coins >= plot.cost).then_some(Action::BuyPlot),
        (Some(_), None) => None,
        (None, None) => reroll(state, config),
    }
}

/// 地和市场位都买满以后，金币富余时刷新等级最低的 buff
fn reroll(state: &PlayerState, config: &Config) -> Option<Action> {
    if state.level < config.rules().flower_upgrade_level {
        return None;
    }
    let (f, slot, _) = config
        .flowers()
        .iter()
        .filter(|f| state.coins >= f.reroll_cost * REROLL_RESERVE)
        .flat_map(|f| {
            state
                .buffs(&f.id)
                .iter()
                .enumerate()
                .map(move |(slot, b)| (f, slot, b.tier))
        })
        .filter(|&(_, _, tier)| usize::from(tier) < engine::TIERS)
        .min_by_key(|&(_, _, tier)| tier)?;
    Some(Action::Reroll {
        flower_id: f.id.clone(),
        slot,
    })
}

/// a ÷ b 向上取整（a 不为负）；b 不是正数时当 1
fn div_up(a: i64, b: i64) -> i64 {
    let b = b.max(1);
    (a + b - 1) / b
}

/// 「花艺给谁」排下来的结果
struct Plan {
    /// 现在就能做的一步：交单、上架或者插花
    action: Option<Action>,
    /// 接下来该种的花
    plant: Option<String>,
}

/// 要花艺的一处
enum Demand<'a> {
    /// 第 slot 个市场位要一组；sold_at 是位子上那一组什么时候卖出，空着是 None
    Group {
        slot: usize,
        sold_at: Option<Millis>,
    },
    Order {
        slot: usize,
        order: &'a Order,
    },
}

fn plan(
    state: &PlayerState,
    config: &Config,
    now: Millis,
    visit_at: &dyn Fn(Millis) -> Millis,
    wanted: &Wanted,
) -> Plan {
    let mut pool = Pool::new(state, config, now, visit_at);

    let orders = || {
        state
            .orders
            .iter()
            .enumerate()
            .filter_map(|(slot, o)| match o {
                OrderSlot::Open(order) => Some(Demand::Order { slot, order }),
                OrderSlot::Cooling { .. } => None,
            })
    };
    // 空着的市场位在前，上架了的按卖出的先后
    let mut groups: Vec<(Option<Millis>, usize)> = state
        .market
        .iter()
        .enumerate()
        .map(|(slot, m)| (m.ready_at(), slot))
        .collect();
    groups.sort();
    let group = |&(sold_at, slot): &(Option<Millis>, usize)| Demand::Group { slot, sold_at };
    let empty = groups.iter().filter(|g| g.0.is_none()).map(group);
    let busy = groups.iter().filter(|g| g.0.is_some()).map(group);

    let mut demands: Vec<Demand> = Vec::new();
    if wanted.vase.is_some() {
        demands.extend(orders());
    }
    demands.extend(empty);
    if wanted.vase.is_none() && wanted.flower.is_some() {
        demands.extend(orders());
    }
    demands.extend(busy);
    if wanted.vase.is_none() && wanted.flower.is_none() {
        demands.extend(orders());
    }

    let mut action = None;
    for (i, demand) in demands.iter().enumerate() {
        let step = match demand {
            Demand::Group { slot, sold_at } => pool.group(i, *slot, *sold_at),
            Demand::Order { slot, order } => pool.order(i, *slot, order),
        };
        action = action.or(step);
    }
    Plan {
        action,
        plant: pool.plant(),
    }
}

/// 手里的东西，按顺序一处一处分下去，分掉的后面就用不了
struct Pool<'a> {
    state: &'a PlayerState,
    config: &'a Config,
    now: Millis,
    visit_at: &'a dyn Fn(Millis) -> Millis,
    /// 花艺库存
    arrangements: BTreeMap<Arrangement, i64>,
    /// 仓库里的花
    stems: HashMap<&'a str, i64>,
    /// 地里还没收的花，按现在的收获量算
    growing: HashMap<&'a str, i64>,
    /// 地里的每种花，最晚的一块还要多久才熟（毫秒）
    ripe_in: HashMap<&'a str, Millis>,
    /// 还缺的花：(第几处要的, 花, 缺几朵)
    missing: Vec<(usize, &'a str, i64)>,
    /// 把前面几处缺的花种出来，一共要收几次、要占多少「地 × 时间」（毫秒）
    harvests: i64,
    plot_ms: i64,
}

impl<'a> Pool<'a> {
    fn new(
        state: &'a PlayerState,
        config: &'a Config,
        now: Millis,
        visit_at: &'a dyn Fn(Millis) -> Millis,
    ) -> Self {
        let mut stems = HashMap::new();
        let mut growing: HashMap<&str, i64> = HashMap::new();
        let mut ripe_in: HashMap<&str, Millis> = HashMap::new();
        for f in config.flowers() {
            stems.insert(f.id.as_str(), state.stock(&f.id));
        }
        for p in &state.plots {
            if let Some(f) = p.flower_id().and_then(|id| config.flower(id)) {
                *growing.entry(&f.id).or_default() += state.harvest_yield(config, &f.id).qty;
                // 还没浇水的，当成现在浇
                let wait = match p.ready_at() {
                    Some(at) => (at - now).max(0),
                    None => state.grow_ms(config, &f.id),
                };
                let latest = ripe_in.entry(&f.id).or_default();
                *latest = wait.max(*latest);
            }
        }
        Self {
            state,
            config,
            now,
            visit_at,
            arrangements: state.arrangements.clone(),
            stems,
            growing,
            ripe_in,
            missing: Vec::new(),
            harvests: 0,
            plot_ms: 0,
        }
    }

    /// 仓库里和地里一共还有几朵没分掉
    fn on_hand(&self, flower_id: &str) -> i64 {
        self.stems.get(flower_id).copied().unwrap_or(0)
            + self.growing.get(flower_id).copied().unwrap_or(0)
    }

    fn plantable(&self, flower_id: &str) -> bool {
        self.state.flower_status(self.config, flower_id, self.now) == FlowerStatus::Ok
    }

    /// 一张订单：花艺够就交，花够就插，都不够就记下缺什么花
    fn order(&mut self, demand: usize, slot: usize, order: &Order) -> Option<Action> {
        let mut action = None;
        let mut ready = true;
        for item in &order.items {
            let short = self.take_arrangements(&item.arrangement, item.qty);
            if short > 0 {
                ready = false;
                action = action.or(self.make(demand, &item.arrangement, short));
            }
        }
        if ready {
            return Some(Action::CompleteOrder { slot });
        }
        action
    }

    /// 一个市场位的一组：手里有整组，位子又空着就上架（位子没空就留着）；没有就挑一种花艺备货
    fn group(&mut self, demand: usize, slot: usize, sold_at: Option<Millis>) -> Option<Action> {
        let size = self.config.rules().market_group_size;
        // 手里已经有整组的，挑卖得最贵的
        let whole = self
            .arrangements
            .iter()
            .filter(|&(_, &qty)| qty >= size)
            .filter_map(|(a, _)| Some((self.config.group_price(a)?, a)))
            .max_by_key(|(price, _)| *price)
            .map(|(_, a)| a.clone());
        if let Some(arrangement) = whole {
            self.take_arrangements(&arrangement, size);
            return sold_at
                .is_none()
                .then_some(Action::MarketList { slot, arrangement });
        }

        let target = self.target(sold_at)?;
        let short = self.take_arrangements(&target, size);
        self.make(demand, &target, short)
    }

    /// 从库存里拿 qty 个这种花艺，返回还差几个
    fn take_arrangements(&mut self, arrangement: &Arrangement, qty: i64) -> i64 {
        let Some(have) = self.arrangements.get_mut(arrangement) else {
            return qty;
        };
        let used = (*have).min(qty);
        *have -= used;
        qty - used
    }

    /// 还差 short 个这种花艺：仓库里的花够就现在插；不够就把地里的也算上，再不够的记成缺的花。
    /// 花不够的时候一个都不插，免得目标变了以后剩下零散的花艺
    fn make(&mut self, demand: usize, arrangement: &Arrangement, short: i64) -> Option<Action> {
        if !self.state.has_vase(self.config, &arrangement.vase_id) {
            return None;
        }
        let mut in_stock = true;
        for id in &arrangement.flowers {
            let Some(f) = self.config.flower(id) else {
                in_stock = false;
                continue;
            };
            let id = f.id.as_str();
            let mut need = short;
            for from in [&mut self.stems, &mut self.growing] {
                if let Some(have) = from.get_mut(id) {
                    let used = (*have).min(need);
                    *have -= used;
                    need -= used;
                }
                if need == 0 {
                    break;
                }
                in_stock = false;
            }
            if need > 0 && self.plantable(id) {
                let harvests = div_up(need, self.state.harvest_yield(self.config, id).qty);
                self.missing.push((demand, id, need));
                self.harvests += harvests;
                self.plot_ms += harvests * self.state.grow_ms(self.config, id);
            }
        }
        in_stock.then(|| Action::Arrange {
            arrangement: arrangement.clone(),
            qty: short,
        })
    }

    /// 给一个市场位备货，挑哪种花艺。
    ///
    /// 每个花瓶的每个槽位取手里最多的那种花（能种的里面挑），凑成一种花艺，
    /// 然后估它最早什么时候能上架（花要长、地要轮、水要等、人要在线）、
    /// 卖出的金币什么时候能收。位子从空出来到收完金币算一轮，
    /// 最好的情况是一空出来就上架最贵的那种；别的选择和它比：
    /// 一轮下来少卖多少，加上多占的时间按最好的情况能挣多少，亏得最少的就是要备的。
    fn target(&self, sold_at: Option<Millis>) -> Option<Arrangement> {
        let (state, config, now) = (self.state, self.config, self.now);
        let rules = config.rules();
        let size = rules.market_group_size;
        let sale = rules.market_sale_seconds * 1000;
        let plots = state.plots.len().max(1) as i64;
        let water = state.water_now(config, now) / rules.water_per_plot.max(1);
        // 这个位子什么时候能用：现在，或者上面那一组卖出后我第一次上线
        let free_at = sold_at.map_or(now, self.visit_at);

        // (售价, 最早什么时候做得出来, 花艺)
        let mut candidates: Vec<(i64, Millis, Arrangement)> = Vec::new();
        for vase in config.vases() {
            if !state.has_vase(config, &vase.id) {
                continue;
            }
            let flowers: Vec<&str> = vase
                .slots
                .iter()
                .filter_map(|options| {
                    options
                        .iter()
                        .filter(|id| self.plantable(id))
                        // 手里最多的；一样多就取排在前面的
                        .min_by_key(|id| Reverse(self.on_hand(id)))
                        .map(String::as_str)
                })
                .collect();
            let Ok(flowers) = <[&str; engine::VASE_SLOTS]>::try_from(flowers) else {
                continue;
            };
            let arrangement = Arrangement::new(&vase.id, flowers);
            let Some(price) = config.group_price(&arrangement) else {
                continue;
            };

            let have = self.arrangements.get(&arrangement).copied().unwrap_or(0);
            let short = size - have.min(size);
            // 还要种的花：最慢的那种要长一轮，地不够就得轮着种，水不够就得等水
            let (mut harvests, mut plot_ms, mut ready_in) = (0, 0, 0);
            for id in flowers {
                let in_stock = self.stems.get(id).copied().unwrap_or(0);
                if short > in_stock {
                    // 用得上地里的，就得等它熟
                    ready_in = ready_in.max(self.ripe_in.get(id).copied().unwrap_or(0));
                }
                let need = short - self.on_hand(id);
                if need > 0 {
                    let n = div_up(need, state.harvest_yield(config, id).qty);
                    let grow = state.grow_ms(config, id);
                    harvests += n;
                    plot_ms += n * grow;
                    ready_in = ready_in.max(grow);
                }
            }
            if harvests > 0 {
                let rotating = (self.plot_ms + plot_ms) / plots;
                let watering =
                    (self.harvests + harvests - water).max(0) * rules.water_regen_seconds * 1000;
                ready_in = ready_in.max(rotating).max(watering);
            }
            candidates.push((price, now + ready_in, arrangement));
        }

        let best_price = candidates.iter().map(|c| c.0).max()?;
        // 最好的情况下一轮多久
        let best_round = ((self.visit_at)(free_at + sale) - free_at).max(1);
        candidates
            .into_iter()
            .max_by_key(|(price, ready_at, _)| {
                let listed_at = if *ready_at <= free_at {
                    free_at
                } else {
                    (self.visit_at)(*ready_at)
                };
                let round = (self.visit_at)(listed_at + sale) - free_at;
                let score = i128::from(*price) * i128::from(best_round)
                    - i128::from(best_price) * i128::from(round);
                (score, *price)
            })
            .map(|(_, _, arrangement)| arrangement)
    }

    /// 接下来种什么：排在最前面、还缺花的那一处里缺得最多的（一样多就先种长得慢的）；
    /// 哪一处都不缺，就种手里最少的花，留着应付新订单
    fn plant(&self) -> Option<String> {
        let (state, config) = (self.state, self.config);
        if let Some(&(first, _, _)) = self.missing.first() {
            return self
                .missing
                .iter()
                .filter(|m| m.0 == first)
                .max_by_key(|m| (m.2, state.grow_ms(config, m.1)))
                .map(|m| m.1.to_owned());
        }
        config
            .flowers()
            .iter()
            .filter(|f| self.plantable(&f.id))
            .min_by_key(|f| self.on_hand(&f.id))
            .map(|f| f.id.clone())
    }
}
