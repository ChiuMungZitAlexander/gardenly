# 梦幻花园

种花、浇水、收获、交订单的养成游戏。玩法规则只在服务端运行，客户端只发操作。

## 目录

| 路径 | 内容 |
|---|---|
| `crates/engine` | 玩法规则：播种、浇水、收获、仓库、订单、升级、解锁、买地、升星。纯函数，时间和随机数由外面传入 |
| `crates/content` | 读 `content/` 里的 yaml 并校验 |
| `crates/server` | 游戏服务端：axum（HTTP + WebSocket）+ sqlx（PostgreSQL） |
| `crates/admin` | `garden-admin` 管理命令：校验、导入花和数值 |
| `migrations/` | 数据库表结构 |
| `content/flowers/*.yaml` | 每朵花一个文件 |
| `content/rules.yaml` | 全局数值、每级经验、地价 |
| `src/`、`index.html`、`package.json` | 旧的 TypeScript 网页原型，规则移植完成后删除 |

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

## 数据库

表结构在 `migrations/0001_init.sql`，服务端启动时自动执行。正式环境第一次部署之前直接改这个文件；部署之后只追加新的迁移文件。

## 旧的网页原型

花的 yaml 已经换成新格式，原型读不了了，之后删除。

```bash
bun install
bun run dev      # http://localhost:5180
bun run test
bun run sim      # 两种玩家玩 30 天的数值模拟
```
