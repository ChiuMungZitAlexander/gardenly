-- 梦幻花园第一版数据库结构。
-- 正式环境第一次部署之前直接改这个文件；部署之后只追加新的迁移文件。

-- ============================================================
-- 配置：只由 garden-admin 写入
-- ============================================================

-- 每种花一行。花只能改、不能删，下架用 available_until。
CREATE TABLE flowers (
    id              TEXT PRIMARY KEY CHECK (id ~ '^[a-z][a-z0-9_]*$'),
    name            TEXT NOT NULL CHECK (name <> ''),
    description     TEXT NOT NULL DEFAULT '',
    -- 花的等级：ding 丁 / bing 丙 / yi 乙 / jia 甲 / te 特等（付费购买的花）
    grade           TEXT NOT NULL CHECK (grade IN ('ding', 'bing', 'yi', 'jia', 'te')),
    unlock_level    INT NOT NULL CHECK (unlock_level >= 1),
    unlock_cost     BIGINT NOT NULL CHECK (unlock_cost >= 0),  -- 解锁要多少花币
    grow_seconds    INT NOT NULL CHECK (grow_seconds > 0),
    harvest_qty     INT NOT NULL CHECK (harvest_qty > 0),      -- 每次收获几朵，进仓库
    harvest_coins   INT NOT NULL CHECK (harvest_coins >= 0),   -- 每次收获给的少量金币
    order_price     INT NOT NULL CHECK (order_price > 0),      -- 订单里每朵值多少
    xp              INT NOT NULL CHECK (xp >= 0),              -- 每次收获给的经验
    essence         INT NOT NULL CHECK (essence > 0),          -- 每次收获掉几个本花精华
    asset           TEXT NOT NULL CHECK (asset <> ''),         -- 图片路径，客户端从 CDN 加载
    available_from  TIMESTAMPTZ NOT NULL,
    available_until TIMESTAMPTZ CHECK (available_until IS NULL OR available_until > available_from),
    -- 升到 1、2、3 星各要多少：[{"essence": 108, "coins": 3600}, ...]
    stars           JSONB NOT NULL CHECK (jsonb_typeof(stars) = 'array' AND jsonb_array_length(stars) = 3),
    reroll_cost     BIGINT NOT NULL CHECK (reroll_cost > 0),
    -- 1 到 5 级 buff 的数值：{"essence": [..5], "coins": [..5], "grow": [..5]}
    buffs           JSONB NOT NULL CHECK (jsonb_typeof(buffs) = 'object'),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 每一级升到下一级要多少经验
CREATE TABLE level_xp (
    level      INT PRIMARY KEY CHECK (level >= 1),
    xp_to_next BIGINT NOT NULL CHECK (xp_to_next > 0)
);

-- 每块地的金币价格（开局送的几块不用写）
CREATE TABLE plot_tiers (
    plot_no INT PRIMARY KEY CHECK (plot_no >= 1),
    cost    BIGINT NOT NULL CHECK (cost >= 0)
);

-- 全局数值，只有一行：初始金币、初始和最多地块数、水上限和恢复速度、
-- 升星开放等级、buff 等级权重、订单冷却和数量范围等
CREATE TABLE game_rules (
    id    BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (id),
    rules JSONB NOT NULL CHECK (jsonb_typeof(rules) = 'object')
);

-- 版本号等，只有一行
CREATE TABLE server_meta (
    id                 BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (id),
    config_version     BIGINT NOT NULL DEFAULT 0 CHECK (config_version >= 0),
    min_client_version TEXT NOT NULL DEFAULT '0.0.0' CHECK (min_client_version ~ '^[0-9]+\.[0-9]+\.[0-9]+$'),
    -- 开发时用 DEV_TOOLS 快进过多少毫秒；服务端的时间 = 真实时间 + 它。正式环境一直是 0
    clock_offset_ms    BIGINT NOT NULL DEFAULT 0 CHECK (clock_offset_ms >= 0)
);
INSERT INTO server_meta DEFAULT VALUES;

-- ============================================================
-- 账号
-- ============================================================

-- 用手机号加短信验证码登录，没有密码；第一次登录成功时自动建号。
CREATE TABLE accounts (
    id            BIGSERIAL PRIMARY KEY,
    phone         TEXT NOT NULL UNIQUE CHECK (phone ~ '^\+[1-9][0-9]{5,14}$'),  -- E.164，比如 +85291234567
    nickname      TEXT NOT NULL CHECK (char_length(nickname) BETWEEN 1 AND 20),
    avatar        TEXT,
    -- 测试账号的固定验证码：不发短信，输这个码就能登录。普通账号为空。
    test_code     TEXT CHECK (test_code ~ '^[0-9]{6}$'),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_login_at TIMESTAMPTZ
);

-- 短信验证码，每个手机号最多一行：重发会替换旧的码，登录成功就删掉。
-- 码只有 6 位，存哈希挡不住暴力试，所以直接存；靠 5 分钟过期和输错次数上限保护。
CREATE TABLE sms_codes (
    phone      TEXT PRIMARY KEY,
    code       TEXT NOT NULL CHECK (code ~ '^[0-9]{6}$'),
    sent_at    TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    attempts   INT NOT NULL DEFAULT 0 CHECK (attempts >= 0)   -- 已经输错几次
);

-- 真正发出去的每条短信一行（测试账号不发，不记）。用来算发送限额，也方便对短信费。
CREATE TABLE sms_log (
    id      BIGSERIAL PRIMARY KEY,
    phone   TEXT NOT NULL,
    ip      INET,
    sent_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX sms_log_phone_idx ON sms_log (phone, sent_at);
CREATE INDEX sms_log_ip_idx ON sms_log (ip, sent_at);
CREATE INDEX sms_log_sent_at_idx ON sms_log (sent_at);

-- 登录令牌只存哈希。每个账号最多一行：新登录会替换掉旧令牌，同一时间只能一处登录。
CREATE TABLE sessions (
    token_hash BYTEA PRIMARY KEY,
    account_id BIGINT NOT NULL UNIQUE REFERENCES accounts (id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL
);

-- ============================================================
-- 玩家数据
-- ============================================================

CREATE TABLE players (
    account_id   BIGINT PRIMARY KEY REFERENCES accounts (id) ON DELETE CASCADE,
    coins        BIGINT NOT NULL CHECK (coins >= 0),           -- 金币
    flower_coins BIGINT NOT NULL CHECK (flower_coins >= 0),    -- 花币
    -- water 是 water_at 那一刻的水量；现在有多少由服务端按恢复速度算，不随时间写库
    water        INT NOT NULL CHECK (water >= 0),
    water_at     TIMESTAMPTZ NOT NULL,
    level        INT NOT NULL CHECK (level >= 1),
    xp           BIGINT NOT NULL CHECK (xp >= 0),              -- 当前等级内已攒的经验
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- 玩家拥有的每块地一行，买一块地就多一行。
-- stage：empty 空地 / planted 已播种、等浇水 / growing 已浇水在长（watered_at + grow_ms 过了就是成熟）
CREATE TABLE plots (
    account_id BIGINT NOT NULL REFERENCES players (account_id) ON DELETE CASCADE,
    idx        SMALLINT NOT NULL CHECK (idx >= 0),
    stage      TEXT NOT NULL DEFAULT 'empty' CHECK (stage IN ('empty', 'planted', 'growing')),
    flower_id  TEXT REFERENCES flowers (id),
    planted_at TIMESTAMPTZ,
    watered_at TIMESTAMPTZ,
    grow_ms    INT CHECK (grow_ms > 0),                        -- 浇水时按当时的时间 buff 算好
    PRIMARY KEY (account_id, idx),
    CHECK ((stage = 'empty') = (flower_id IS NULL AND planted_at IS NULL)),
    CHECK ((stage = 'growing') = (watered_at IS NOT NULL AND grow_ms IS NOT NULL))
);

-- 玩家和每种花的关系：解锁、图鉴、精华、仓库
CREATE TABLE player_flowers (
    account_id BIGINT NOT NULL REFERENCES players (account_id) ON DELETE CASCADE,
    flower_id  TEXT NOT NULL REFERENCES flowers (id),
    unlocked   BOOLEAN NOT NULL DEFAULT FALSE,
    harvested  INT NOT NULL DEFAULT 0 CHECK (harvested >= 0),  -- 累计收获次数（图鉴）
    essence    BIGINT NOT NULL DEFAULT 0 CHECK (essence >= 0), -- 本花精华，只能升这种花
    stock      BIGINT NOT NULL DEFAULT 0 CHECK (stock >= 0),   -- 仓库里有几朵，没有上限
    PRIMARY KEY (account_id, flower_id)
);

-- 每种花的星位，一星一行；行数就是星数
CREATE TABLE player_buffs (
    account_id BIGINT NOT NULL,
    flower_id  TEXT NOT NULL,
    slot       SMALLINT NOT NULL CHECK (slot BETWEEN 0 AND 2),
    buff_type  TEXT NOT NULL CHECK (buff_type IN ('essence', 'coins', 'grow')),
    tier       SMALLINT NOT NULL CHECK (tier BETWEEN 1 AND 5),
    PRIMARY KEY (account_id, flower_id, slot),
    FOREIGN KEY (account_id, flower_id) REFERENCES player_flowers (account_id, flower_id) ON DELETE CASCADE
);

-- 刷新出来、还没决定换不换的 buff；每人同一时间最多一个
CREATE TABLE pending_rerolls (
    account_id BIGINT PRIMARY KEY,
    flower_id  TEXT NOT NULL,
    slot       SMALLINT NOT NULL,
    buff_type  TEXT NOT NULL CHECK (buff_type IN ('essence', 'coins', 'grow')),
    tier       SMALLINT NOT NULL CHECK (tier BETWEEN 1 AND 5),
    FOREIGN KEY (account_id, flower_id, slot)
        REFERENCES player_buffs (account_id, flower_id, slot) ON DELETE CASCADE
);

-- 三个订单位，每个位要么有订单（items 不为空），要么在冷却（ready_at 不为空）
CREATE TABLE orders (
    account_id          BIGINT NOT NULL REFERENCES players (account_id) ON DELETE CASCADE,
    slot                SMALLINT NOT NULL CHECK (slot BETWEEN 0 AND 2),
    items               JSONB,      -- [{"flower_id": "lily", "qty": 3}, ...]
    reward_coins        BIGINT CHECK (reward_coins >= 0),
    reward_flower_coins BIGINT CHECK (reward_flower_coins >= 0),
    reward_xp           BIGINT CHECK (reward_xp >= 0),
    created_at          TIMESTAMPTZ,
    ready_at            TIMESTAMPTZ, -- 冷却到什么时候
    PRIMARY KEY (account_id, slot),
    CHECK ((items IS NULL) = (ready_at IS NOT NULL)),
    CHECK (items IS NULL OR (jsonb_typeof(items) = 'array'
        AND reward_coins IS NOT NULL AND reward_flower_coins IS NOT NULL
        AND reward_xp IS NOT NULL AND created_at IS NOT NULL))
);

-- 每次操作一行，用来查问题、查作弊；第一期全部保留
CREATE TABLE action_log (
    id         BIGSERIAL PRIMARY KEY,
    account_id BIGINT NOT NULL REFERENCES accounts (id) ON DELETE CASCADE,
    at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    action     TEXT NOT NULL,
    params     JSONB NOT NULL DEFAULT '{}',
    result     JSONB NOT NULL DEFAULT '{}'
);
CREATE INDEX action_log_account_at_idx ON action_log (account_id, at);
