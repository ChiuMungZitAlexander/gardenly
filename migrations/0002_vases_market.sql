-- 花瓶、花艺、市场，和花的等级。
--
-- 花从「一种一朵」改成了「一种花三个颜色」，旧的花、旧的数值和旧存档都对不上了，
-- 所以这个迁移会清空玩家存档和旧配置（账号和登录不动）。
-- 跑完以后要重新运行 garden-admin import，服务端才有配置可用；在那之前玩家连不上。

DELETE FROM players;       -- 连带清空地块、仓库、星位、订单
DELETE FROM flowers;
DELETE FROM game_rules;

-- 花不再直接进订单：每朵的价值算进花艺的售价里
ALTER TABLE flowers RENAME COLUMN order_price TO value;
ALTER TABLE flowers RENAME CONSTRAINT flowers_order_price_check TO flowers_value_check;

-- 花有了等级：从 1 级一级一级升，星是升到规定的等级时得的（哪几级写在 game_rules 里）。
-- level_costs 是从 1 级升到 2 级、2 级升到 3 级……各要多少：[{"essence": 166, "coins": 11}, ...]
ALTER TABLE flowers DROP COLUMN stars;
ALTER TABLE flowers ADD COLUMN level_costs JSONB NOT NULL CHECK (jsonb_typeof(level_costs) = 'array');
ALTER TABLE player_flowers ADD COLUMN level INT NOT NULL DEFAULT 1 CHECK (level >= 1);  -- 这种花升到了几级

-- ============================================================
-- 配置：只由 garden-admin 写入
-- ============================================================

-- 每个花瓶一行。和花一样只能改、不能删。
CREATE TABLE vases (
    id           TEXT PRIMARY KEY CHECK (id ~ '^[a-z][a-z0-9_]*$'),
    name         TEXT NOT NULL CHECK (name <> ''),
    description  TEXT NOT NULL DEFAULT '',
    grade        TEXT NOT NULL CHECK (grade IN ('ding', 'bing', 'yi', 'jia', 'te')),
    unlock_level INT NOT NULL CHECK (unlock_level >= 1),
    unlock_cost  BIGINT NOT NULL CHECK (unlock_cost >= 0),     -- 到等级后还要多少花币买；0 = 到等级就送
    price_pct    INT NOT NULL CHECK (price_pct > 0),           -- 花艺单价 = 三朵花的价值之和 × 这个百分比
    -- 三个槽位各能插哪三种花：[["daisy_white", "daisy_pink", "daisy_yellow"], [...], [...]]
    slots        JSONB NOT NULL CHECK (jsonb_typeof(slots) = 'array' AND jsonb_array_length(slots) = 3),
    asset        TEXT NOT NULL CHECK (asset <> ''),            -- 图片路径，客户端从 CDN 加载
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- ============================================================
-- 玩家数据
-- ============================================================

-- 玩家用花币买下的花瓶。到等级就送的花瓶不用记。
CREATE TABLE player_vases (
    account_id BIGINT NOT NULL REFERENCES players (account_id) ON DELETE CASCADE,
    vase_id    TEXT NOT NULL REFERENCES vases (id),
    PRIMARY KEY (account_id, vase_id)
);

-- 花艺库存：一种花艺（一个花瓶加三个槽位各一朵花）一行，没有上限；用完就删掉这一行
CREATE TABLE player_arrangements (
    account_id BIGINT NOT NULL REFERENCES players (account_id) ON DELETE CASCADE,
    vase_id    TEXT NOT NULL REFERENCES vases (id),
    flower_1   TEXT NOT NULL REFERENCES flowers (id),          -- 第 1、2、3 个槽位插的花
    flower_2   TEXT NOT NULL REFERENCES flowers (id),
    flower_3   TEXT NOT NULL REFERENCES flowers (id),
    qty        BIGINT NOT NULL CHECK (qty > 0),
    PRIMARY KEY (account_id, vase_id, flower_1, flower_2, flower_3)
);

-- 市场位：玩家有几个就有几行，买一个多一行。
-- 空着时后面几列都是 NULL；上架了一组时记下是哪种花艺、几个、卖多少、什么时候卖出。
-- 卖出以后要等玩家来收金币，这一行才清空。
CREATE TABLE market_slots (
    account_id BIGINT NOT NULL REFERENCES players (account_id) ON DELETE CASCADE,
    slot       SMALLINT NOT NULL CHECK (slot >= 0),
    vase_id    TEXT REFERENCES vases (id),
    flower_1   TEXT REFERENCES flowers (id),
    flower_2   TEXT REFERENCES flowers (id),
    flower_3   TEXT REFERENCES flowers (id),
    qty        INT CHECK (qty > 0),
    price      BIGINT CHECK (price >= 0),                      -- 这一组卖多少金币，上架时定好
    listed_at  TIMESTAMPTZ,
    ready_at   TIMESTAMPTZ,                                    -- 什么时候卖出
    PRIMARY KEY (account_id, slot),
    CHECK (num_nulls(vase_id, flower_1, flower_2, flower_3, qty, price, listed_at, ready_at) IN (0, 8))
);

-- 订单现在要的是花艺，orders.items 的格式随之变成：
-- [{"arrangement": {"vase_id": "clay", "flowers": ["daisy_white", "pansy_purple", "sunflower_gold"]}, "qty": 2}, ...]
COMMENT ON COLUMN orders.items IS
    '[{"arrangement": {"vase_id": "...", "flowers": ["...", "...", "..."]}, "qty": 2}, ...]';
