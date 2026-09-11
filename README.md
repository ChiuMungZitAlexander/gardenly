# 梦幻花园

种花、浇水、收获、交订单的养成游戏。玩法规则只在服务端运行，客户端只发操作。

## 目录

| 路径 | 内容 |
|---|---|
| `crates/engine` | 玩法规则：播种、浇水、收获、仓库、订单、升级、解锁、买地、升星。纯函数，时间和随机数由外面传入 |
| `crates/content` | 读 `content/` 里的 yaml 并校验 |
| `crates/server` | 游戏服务端：axum（HTTP + WebSocket）+ sqlx（PostgreSQL） |
| `crates/admin` | `garden-admin` 管理命令：校验、导入花和数值，建测试账号 |
| `migrations/` | 数据库表结构 |
| `content/flowers/*.yaml` | 每朵花一个文件 |
| `content/rules.yaml` | 全局数值、每级经验、地价 |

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
- 库里有、文件里没有的花不会被删除，只会提示。
- 花的时间要带时区，如 `2026-12-01T00:00:00+08:00`。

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

## 数据库

表结构在 `migrations/0001_init.sql`，服务端启动时自动执行。正式环境第一次部署之前直接改这个文件；部署之后只追加新的迁移文件。
