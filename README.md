# 梦幻花园

种花、浇水、收获，把花插成花艺，拿去市场卖或者交订单的养成游戏。玩法规则只在服务端运行，客户端只发操作。

## 目录

| 路径 | 内容 |
|---|---|
| `crates/engine` | 玩法规则：播种、浇水、收获、仓库、花瓶和插花、市场、订单、升级、解锁、买地、给花升级。纯函数，时间和随机数由外面传入 |
| `crates/content` | 读 `content/` 里的 yaml 并校验 |
| `crates/server` | 游戏服务端：axum（HTTP + WebSocket）+ sqlx（PostgreSQL） |
| `crates/admin` | `garden-admin` 管理命令：校验、导入花和数值，建测试账号，改最低客户端版本 |
| `crates/sim` | `garden-sim` 数值模拟：三种玩家直接用 engine 玩几十天，和节奏目标比 |
| `crates/bot` | `garden-bot` 机器人：像玩家一样通过 WebSocket 玩，做端到端测试 |
| `client/` | 客户端：Cocos Creator 3.8.8 工程，先做网页版 |
| `migrations/` | 数据库表结构 |
| `Dockerfile` | 服务端镜像，部署到 Railway 用 |
| `content/flowers/*.yaml` | 每朵花一个文件 |
| `content/vases/*.yaml` | 每个花瓶一个文件：三个槽位各能插哪三种花 |
| `content/rules.yaml` | 全局数值、每级经验、地价、市场位的价钱 |

## 玩法

- 种花：播种、浇水（耗水，水自己慢慢恢复）、等它成熟、收获。收获的花进仓库，另外给一点金币、经验和这种花的精华。
- 插花：一个花瓶有三个槽位，每个槽位只能插固定的三种花里的一种，所以一个花瓶能插出 27 种花艺。
  花艺进库存，没有上限，不能拆回花。第一个花瓶开局就有，后面的到了等级用花币买；
  每个槽位的第一种花跟着花瓶就能种，另外两种到了等级用花币解锁。
- 市场：12 个一样的花艺是一组，一个市场位上架一组，2 小时后卖出，玩家自己来收金币，金币主要从这里来。
  没卖出之前可以下架，但这一组花艺作废，也不给金币。市场位开局 2 个，最多 6 个，其余用金币买。
- 订单：同时有 3 张，每张要一两种花艺各几个，给花币（只有订单给）、少量金币和经验。
  交单或者拒绝以后，这个位置过一会儿来新订单。少数订单会要一朵等级到了、还没解锁的花。
- 花的等级：每种花从 1 级升到 20 级，每一级都要这种花的精华和金币。10、13、16 级各得一颗星，
  每颗星开一个 buff 位、随机一个 buff（之后可以花金币刷新）；10、16、20 级每次收获各多收 1 朵。
- 金币还用来买地（开局 4 块，最多 64 块）。

## 本地开发

需要 Rust 1.94 以上和一个 PostgreSQL。

```bash
docker compose up -d db     # 起一个 Postgres，端口 54329（不会和已有的 5432 冲突）
cp .env.example .env        # 想用自己已有的 Postgres，就改 .env 里的 DATABASE_URL
cargo run -p server         # 启动时自动建表，然后打开 http://localhost:8080/healthz
cargo test --workspace      # 测试会在 DATABASE_URL 那台库上自动建临时库，需要建库权限
cargo test -p engine        # 只测玩法规则，不需要数据库
```

提交前和 CI 一样检查一遍：

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

## 改花和数值

花和数值的源头是 `content/` 里的 yaml，用 garden-admin 校验后导入数据库，不要直接改表。

```bash
cargo run -p garden-admin -- check              # 只校验，不连数据库
cargo run -p garden-admin -- import --dry-run   # 和数据库对比，列出新增和修改，不写
cargo run -p garden-admin -- import             # 写入数据库，配置版本加一
```

- 改已有的花会先列出改了哪些字段，确认后加 `--allow-change` 再运行才会写入。
- 库里有、文件里没有的花和花瓶不会被删除，只会提示。花瓶的规则和花一样：改已有的要加 `--allow-change`。
- 每朵花都要至少在一个花瓶的槽位里，不然校验不过（种出来没处用）。
- 花的时间要带时区，如 `2026-12-01T00:00:00+08:00`。

改数值之前先跑数值模拟，看节奏有没有对上目标：

```bash
cargo run --release -p sim               # 三种玩家各 5 个种子、40 天，输出 Markdown 报告
cargo run --release -p sim -- --days 60 --seeds 10
cargo run --release -p sim -- --json     # 输出每天的数据，给调数值的脚本用
```

- 「一直在线」：8 点到 24 点每 5 分钟上线一次；「每 2 小时」：8、10……22 点各上线一次；
  「每天 2 小时」：8:00、12:30、18:30、22:00 各玩半小时，这半小时里每分钟动一次手。
- 模拟玩家用贪心策略（`crates/sim/src/strategy.rs` 开头有完整的顺序）：收获、收市场的金币、
  用花币买花瓶和花、交订单、上架、插花、给花升级、买市场位和地，再浇水、播种。
  花艺先供市场，剩下的做订单；只有等级到了、花瓶还没买的时候倒过来，先做订单攒花币。
  下线前种慢而值钱的花，在线时种赶得上卖的花。种不了的订单直接拒绝。
- 同一个种子每次结果都一样，方便对比改数前后。

现在的节奏（模拟的中位数）：

| | 一直在线 | 每 2 小时 | 每天 2 小时 |
|---|---|---|---|
| 第 2 个花瓶 | 15 分钟 | 6 小时 | 11 分钟 |
| 第 3 个花瓶 | 10 小时 | 4.3 天 | 2.2 天 |
| 第 3、第 4 个市场位 | 5.5 小时、1.6 天 | 5.6 天、9.2 天 | 2.5 天、6.5 天 |
| 到 20 级（能给花升级） | 3 天 | 8.5 天 | 10 天 |
| 买齐 64 块地 | 18 天 | 26 天 | 45 天 |

现在是 9 种花、每种 3 个颜色，一共 27 朵，分在 3 个花瓶里。同一种花的三个颜色数值一样，
只有解锁等级和花币不同。数值按同一套公式算，再取两位有效数字。加新花时照着算，再跑一遍模拟：

- 成熟时间：丁 1–10 分钟，丙 15–40 分钟，乙 1–3 小时，甲 4–8 小时。
- 每朵的价值 `value` ≈ 3.75 × 成熟分钟数^0.6 × 等级系数（丁 1、丙 1.15、乙 1.3、甲 1.5）。长得慢的花每小时赚得少一些，但适合不常上线的人。
- 每次收获 `harvest_qty` 都是 2 朵。收获金币 `harvest_coins` 和经验 `xp`：`value` ÷ 7.5，至少 1。精华 `essence`：`value` ÷ 3.75，至少 1。
- 花艺的单价 = 三朵花的 `value` 之和 × 花瓶的 `price_pct`（现在三个花瓶是 100%、110%、120%），一组卖 12 个的钱。
- 订单按它要的花艺的总价给：花币 30%、金币 25%、经验 10%；在市场上卖出一组，另给售价 10% 的经验。
- 花的升级写在 `upgrades` 里，一段一段给：升到 10、13、16、20 级这四段，精华一共是 1500 / 4000 / 8000 / 16000，
  金币大约是 `value` 的 27 / 80 / 210 / 530 倍，段里每一级平摊。刷新 buff 是第一段金币的 1.5 倍。
- buff：精华是 `essence` 的 1–5 倍，金币是 `harvest_coins` 的 25%、50%、75%、100%、150%。
- 花币：第 2 个花瓶要随便玩十几分钟就买得起（3 级、60 花币），第 3 个按「每天 2 小时」的玩家第 2–3 天买到定（10 级、1500 花币）；
  颜色从 20 花币到 3000 花币，越贵的花越贵，大约是交 1 到 16 张同档订单的花币。
- 每级经验 `level_xp` 和地价 `plot_costs` 是拟合出来的：经验让「每 2 小时」的玩家 8.5 天到 20 级，
  地价让「一直在线」的玩家 18 天买齐。动了花的价值、花瓶或者市场以后，这两张表要重新拟合。
- 市场位的价钱 `market_slot_costs` 按「每天 2 小时」的玩家定：一周左右买到第 3、第 4 个。

## 登录

用手机号加短信验证码登录，没有密码，第一次登录就自动注册。同一个账号同时只能在一处登录：新登录会让旧令牌失效。

现在还没有接短信服务商，**验证码只打印在服务端的终端里**。手测：

```bash
cargo run -p server
# 另开一个终端
curl -X POST localhost:8080/api/sms/code -H 'content-type: application/json' \
     -d '{"phone": "+852 9123 4567"}'
# 服务端终端里会出现：模拟短信 → +85291234567：【梦幻花园】验证码 123456，……
curl -X POST localhost:8080/api/login -H 'content-type: application/json' \
     -d '{"phone": "+852 9123 4567", "code": "123456"}'
# 返回 token，之后放在请求头里
curl localhost:8080/api/me -H 'authorization: Bearer <token>'
curl -X POST localhost:8080/api/logout -H 'authorization: Bearer <token>'
```

- 手机号要带国家码，空格和横线随便写。只给真实的手机号发短信，座机、付费号码、虚构号码都会被拒绝。
- 验证码 6 位，5 分钟有效，输错 5 次作废，60 秒后才能重发。
- 每个号码 24 小时最多 10 条，每个 IP 1 小时最多 20 条，全站 24 小时最多 `SMS_PER_DAY` 条（默认 500）。
- `REGISTRATION_OPEN=false` 时只有已有账号能登录。
- 令牌 30 天有效，库里只存它的哈希。

测试账号不发短信，用固定验证码登录，号码可以是虚构的：

```bash
cargo run -p garden-admin -- test-account --phone "+1 555 010 0100" --code 246810 --nickname 测试一号
```

## 游戏连接

客户端先 `GET /api/config` 拿整套配置（花、花瓶、全局数值、每级经验、地价）。响应带 ETag，
下次带上 `If-None-Match`，配置没变就是 304，可以用缓存。

然后连 WebSocket：`GET /ws?token=<登录令牌>&client_version=<主.次.修订>`。消息都是 JSON 文本。

```text
← {"push": "hello", "server_now": 1765270000000, "config_version": 3, "account": {…}, "state": {…}}
→ {"id": 1, "op": "plant", "plot": 0, "flower_id": "daisy_white"}
← {"re": 1, "ok": true, "server_now": …, "result": null, "state": {…}}
→ {"id": 2, "op": "harvest", "plot": 0}
← {"re": 2, "ok": false, "code": "not_grown", "msg": "还没成熟", "server_now": …, "state": {…}}
```

- `id` 是客户端自己编的非负整数，回复里的 `re` 就是它。
- 每个回复和大多数推送都带完整的 `state`，客户端直接整个换掉，不用自己算。
  `state` 里除了存档，还有现在的水量 `water_now`、下一滴水的时间 `next_water_at`、
  升级还差的经验 `xp_to_next`、下一块地 `next_plot`、下一个市场位 `next_market_slot`。
  存档里 `vases` 是买下的花瓶，`arrangements` 是花艺库存（`[{vase_id, flowers, qty}]`），
  `market` 是市场位（`{state: "empty"}` 或者 `{state: "listed", arrangement, qty, price, listed_at, ready_at}`），
  每种花的等级在 `flowers.<花>.level`。
- 倒计时按 `server_now` 和本机时间的差来算，不要直接用本机时间。
- 断线重连后以 `hello` 里的状态为准，**不要自动重发没收到回复的操作**，免得重复扣钱。
- 每条连接每秒最多 10 个操作，超了回 `rate_limited`（开了开发工具时不限）。

| 操作 | 参数 | `result` |
|---|---|---|
| `sync` | | null，只拿最新状态 |
| `plant` | `plot`, `flower_id` | null |
| `clear` | `plot` | null，铲掉还没成熟的花（没浇水的、正在长的都行），什么也不退；成熟了的回 `already_ripe` |
| `water` | `plot` | null |
| `harvest` | `plot` | 这次得到的 `qty` `coins` `essence` `xp` |
| `unlock_flower` | `flower_id` | null |
| `buy_plot` | | null |
| `level_up` | `flower_id` | 升到的 `level`；这一级得了星的话，`buff` 是新星位的 `{type, tier}`，否则是 null |
| `reroll` | `flower_id`, `slot` | 刷出来的 buff，等 `resolve_reroll` |
| `resolve_reroll` | `replace` | null |
| `order_complete` | `slot` | 拿到的 `coins` `flower_coins` `xp` |
| `order_reject` | `slot` | null |
| `unlock_vase` | `vase_id` | null，用花币买花瓶 |
| `arrange` | `vase_id`, `flowers`, `qty` | null；`flowers` 是三个槽位各插哪朵花，`qty` 是插几个 |
| `market_list` | `slot`, `vase_id`, `flowers` | 这一组的售价 `price`；从库存扣一组（12 个） |
| `market_collect` | `slot` | 拿到的 `coins` `xp`；卖出以后才能收 |
| `market_cancel` | `slot` | null；下架还没卖出的一组，花艺作废，不给金币 |
| `buy_market_slot` | | null |

`plot` 和 `slot` 都从 0 数。被规则拒绝时 `ok` 是 false，`code` 是给程序看的，`msg` 是给玩家看的中文；
看不懂的请求回 `bad_request`，服务端出错回 `internal`。

服务端主动推的：

| 推送 | 什么时候 | 带状态 |
|---|---|---|
| `hello` | 刚连上 | 是 |
| `plot_ready` | 有花熟了，`plots` 是哪几块地 | 否，存档没变 |
| `market_sold` | 市场上有一组卖出了，`slots` 是哪几个市场位 | 否，存档没变 |
| `order_arrived` | 订单位冷却完来了新订单，`slots` 是哪几个位置 | 是 |
| `config_changed` | 导入了新配置，客户端要重新拿 `/api/config` | 是 |
| `kicked` / `update_required` | 连接马上要被关掉，`msg` 是原因 | 否 |

客户端收到状态时已经熟了的花、已经卖出的组、已经来了的订单不会再推。

服务端关连接用的关闭码：

| 关闭码 | 原因 |
|---|---|
| 4400 | 请求不对，比如没带 `client_version` |
| 4401 | 令牌无效或过期，要重新登录 |
| 4408 | 90 秒没收到任何消息（服务端每 30 秒 ping 一次，浏览器会自动回 pong） |
| 4409 | 账号在别处登录了，或者已经退出登录 |
| 4426 | 客户端版本太旧，要更新 |
| 4503 | 服务端还没导入配置 |

### 最低客户端版本

```bash
cargo run -p garden-admin -- min-client-version         # 看现在的
cargo run -p garden-admin -- min-client-version 1.2.0   # 改：低于 1.2.0 的连不上，在线的收到 update_required 后断开
```

### 开发时快进时间

`.env` 里设 `DEV_TOOLS=true` 后，客户端可以发 `{"id": 9, "op": "dev_advance", "ms": 3600000}`
让服务端时间快进一小时，不用真的等花长熟、订单冷却。快进对所有玩家生效，不能倒回去；
快进的总量存在库里，重启后接着用。没开时回 `dev_tools_off`。开着时也不限频，方便机器人一口气玩很多天。
**正式环境不要开。**

### 机器人

`garden-bot` 用测试账号连服务端，像玩家一样从新号开始玩，玩法和作息都和数值模拟里的玩家一样，
两次上线之间用 `dev_advance` 快进，所以服务端要开开发工具：

```bash
cargo run -p garden-admin -- test-account --phone "+1 555 010 0100" --code 246810
DEV_TOOLS=true cargo run --release -p server
# 另开一个终端
cargo run --release -p bot -- --phone "+1 555 010 0100" --code 246810                 # 一直在线，玩到给花升出第一颗星
cargo run --release -p bot -- --phone "+1 555 010 0100" --code 246810 --player 2h --until days --days 7
cargo run --release -p bot -- --phone "+1 555 010 0100" --code 246810 --until all      # 玩到所有花都能种
```

- 一路打印升级、买地、买市场位、花瓶、解锁、升星，最后打印一共发了几个操作、被拒绝几个；有被拒绝的就算失败。
- `--player` 选作息：`online`（一直在线，默认）、`2h`（每 2 小时）、`2h-a-day`（每天 2 小时）。
- `--drop-every 500`：每 500 个操作故意断一次线（发完不等回复就断），重连后按服务端的状态接着玩。
- `--relogin-every 1000`：每 1000 个操作在「另一台设备」上登录一次，把自己挤下线，再用新令牌连回来。
- 快进对所有玩家生效，别和手测用同一个库。
- `--until visit`：只上线一次，做完能做的就停，不快进时间，服务端不用开开发工具，可以拿来检查线上。
  没开开发工具的服务端会限速，机器人被限速了会歇半秒再接着发。
- `cargo test` 里有同样的端到端测试：起一个服务端，机器人一直在线玩到 20 级、给花升出第一颗星，
  一路上买花瓶、插花、上架、交订单、买市场位，中途断线、被挤下线。

## 客户端

`client/` 是一个 Cocos Creator 3.8.8 工程，竖屏（设计分辨率 750 × 1334）。

整个界面都是用代码搭的，代码在 `client/assets/scripts/`。场景里只有一个空的画布，
所以**在编辑器里看场景是空的，点预览才看得到游戏**。溪畔花坊的背景、花丛、地块、花瓶和界面图片
放在 `client/assets/resources/art/`。素材清单和生成提示词见[溪畔花坊美术说明](art/riverside.md)。

### 打开玩

1. 装 [Cocos Dashboard](https://www.cocos.com/creator-download)，在它的「安装」页里装 Creator 3.8.8。
2. 在 Dashboard 的「项目」页点「导入」，选仓库里的 `client` 文件夹，用 3.8.8 打开。第一次打开要等一两分钟。
3. 起本地服务端（见上面的「本地开发」）。`.env` 里要有这两行，改完重启服务端：

   ```bash
   DEV_TOOLS=true                        # 游戏里多一个「快进」按钮，不用干等花熟
   CORS_ORIGINS=http://localhost:7456    # 允许编辑器的预览页访问接口
   ```

   新建的库还要导入一次花和数值：`cargo run -p garden-admin -- import`。
4. 在编辑器正上方点预览按钮（三角形，旁边的下拉框选「浏览器」），浏览器会打开 `http://localhost:7456`。
   如果打开的端口不是 7456，把 `CORS_ORIGINS` 改成浏览器地址栏里的那个。
5. 登录页的服务器选「本地」，填一个带国家码的手机号（比如 `+85291234567`），点「获取验证码」，
   验证码打印在服务端的终端里。

怎么玩：

- 点空地，弹出现在能种的花，点哪个种哪个；点框外面关掉。
- 种下的是一棵幼苗，上面浮着水滴的是还没浇水。点它，选「浇水」或者「铲除」。
- 浇过水的土颜色更深，生长过半会长出花苞。点它能看到是什么花、还要多久，还有「加速」（还没开放）和「铲除」。没成熟的花都能铲，铲了什么也不退。
- 开成一大丛就可以收了，点一下就收。点带价格的地开垦。
- 收了花点下面的「插花」：选花瓶，三个槽位各选一朵，插成花艺。没买的花瓶也在这里用花币买。
- 「市场」里把 12 个一样的花艺上架，卖出以后回来收金币。有卖出的，「市场」按钮角上会亮一个红点。
- 点「花艺订单」收起或展开三张订单。点订单上的花艺图标会直接打开插花，「去插花」会选中第一种缺货的花艺。备齐后点「交付」。
- 「仓库」看花和花艺的库存，「升级」里用精华和金币给花升级，「种子」里看所有的花、用花币解锁新颜色。

### 让别的网址上的客户端访问服务端

浏览器不允许一个网址上的网页随便访问另一个网址上的接口，要服务端点头才行。
`CORS_ORIGINS` 就是服务端点头的名单：客户端网页所在的网址，多个用逗号隔开，不带路径和结尾的斜杠。
不设就是谁都不让，这样别的网站没法借玩家的浏览器来刷验证码。只在本地开发时可以写 `*`（谁都让）。

想让编辑器的预览连线上的服务端，就在 Railway 的 Variables 里加 `CORS_ORIGINS=http://localhost:7456`。
以后网页版正式上线，再把正式的网址加进去。

### 代码怎么分的

| 路径（在 `client/assets/scripts/` 下） | 内容 |
|---|---|
| `Boot.ts` | 入口：场景一启动就把界面搭起来。不用挂在节点上 |
| `App.ts` | 整个流程：登录、拿配置、连游戏、断线重连；界面上点了什么都回到这里发给服务端 |
| `env/Env.ts` | 客户端版本号、服务器地址 |
| `net/` | `Http.ts` 登录前后的接口，`GameSocket.ts` 游戏连接 |
| `game/` | `Types.ts` 协议里的数据长什么样，`Game.ts` 当前的配置和存档，`Field.ts` 64 块地怎么摆 |
| `views/` | 登录页、花园、状态栏、订单、底部按钮；弹窗在 `Panels.ts`（种子、仓库、升级）和 `VasePanels.ts`（插花、市场） |
| `ui/` | 搭界面的小工具：按钮、文字、弹窗、提示条、滚动列表 |
| `art/` | `Sprites.ts` 读取图片，`ArtHeights.ts` 记录花丛和花瓶高度。没有贴图的新花色可回退到代码绘制 |

- 界面不用网页元素（输入框也是画出来的数字键盘），以后出小游戏和原生版不用重写。
- 客户端不算玩法：每个操作发给服务端，界面只照着服务端回来的存档画。花、花瓶和数值也是登录后从 `/api/config` 拿的，加新花、新花瓶不用改客户端的代码，只是在有美术之前会用一个默认的样子。
- 预览时在浏览器控制台里敲 `gardenly` 可以看到游戏内部的状态，正式打包后没有。

## 数据库

表结构在 `migrations/` 里，一个文件一步，服务端启动时按文件名的顺序自动执行没执行过的。
已经部署过的迁移文件不能再改，改表结构只能加新的迁移文件。

`0002_vases_market.sql`（花瓶、花艺、市场、花的等级）顺带清空了存档和配置：花整个换了一批，
旧存档对不上，当时线上也只有测试账号。账号还在，下次连上就是新玩家；
配置清空以后服务端回 4503，要重新导入一次：

```bash
cargo run -p garden-admin -- import                 # 本地
railway ssh -- garden-admin import                  # 线上
```

0.1.0 的客户端对不上这一版的协议（订单、仓库、升级都变了）。线上导入完以后把最低客户端版本提到 0.2.0，
旧客户端会收到「要更新」的提示，不会带着旧界面进来：

```bash
railway ssh -- garden-admin min-client-version 0.2.0
```

想把本地库整个清掉重来（账号也没有了）：

```bash
docker compose down -v && docker compose up -d db   # 用 docker compose 起的库
cargo run -p garden-admin -- import                 # 重新导入花和数值
```

## 部署到 Railway

仓库根目录的 `Dockerfile` 构建服务端镜像，里面有 `server`、`garden-admin` 和 `content/`。
Railway 看到 Dockerfile 就用它构建，main 每次更新都会自动重新部署；服务端启动时自动建表。

第一次部署：

1. 在 Railway 项目里从 GitHub 导入 gardenly，再点「+ New」加一个 PostgreSQL。不需要 Redis。
2. 在 gardenly 服务的 Variables 里加下面这些（可以用「RAW Editor」一次贴进去）。**不要设 `DEV_TOOLS`。**

   | 变量 | 值 | 为什么 |
   |---|---|---|
   | `DATABASE_URL` | `${{Postgres.DATABASE_URL}}` | 走 Railway 内网连库；`Postgres` 是数据库服务的名字，改过名字这里也要改 |
   | `PORT` | `8080` | |
   | `CLIENT_IP_SOURCE` | `XRealIp` | Railway 的代理把玩家的 IP 放在 `X-Real-IP` 里；不设的话所有人共用一个按 IP 的发码限额 |
   | `REGISTRATION_OPEN` | `false` | 还没接短信服务，验证码只打在日志里，先只让测试账号登录 |
   | `RUST_LOG` | `info` | |

3. 在 Settings 里把 Healthcheck Path 填成 `/healthz`；在 Networking 里点「Generate Domain」，端口填 8080。
4. 部署好以后导入花和数值、建测试账号。用 Railway 命令行在线上的容器里跑 garden-admin，
   用的是镜像里的 `content/`，也就是这次部署的版本：

   ```bash
   brew install railway
   railway login
   railway link                                      # 在仓库目录里选这个项目和 gardenly 服务
   railway ssh -- garden-admin import --dry-run
   railway ssh -- garden-admin import
   railway ssh -- garden-admin test-account --phone "+1 555 010 0100" --code 246810
   ```

5. 检查线上：

   ```bash
   curl https://<域名>/healthz
   cargo run --release -p bot -- --server https://<域名> --phone "+1 555 010 0100" --code 246810 --until visit
   ```

   `--until visit` 只上线一次，种满、浇完水就停，不快进时间，线上不用开开发工具。

之后改了花和数值，等 Railway 部署完，再跑一次 `railway ssh -- garden-admin import --dry-run` 和 `import`。

- 已经部署过的迁移文件不能再改，改表结构只能加新的迁移文件。
- Railway 的 Postgres 默认只能从内网连。想从 Mac 上直接连库，在 Postgres 服务的 Settings → Networking 里打开
  Public Access，用它的 `DATABASE_PUBLIC_URL`（走公网的流量要收费）。
