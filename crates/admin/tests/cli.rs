//! 真的跑一遍 garden-admin 命令。

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sqlx::PgPool;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 在仓库根目录跑 garden-admin；database_url 为 None 时不给数据库地址
fn garden_admin(args: &[&str], database_url: Option<&str>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_garden-admin"));
    cmd.args(args).current_dir(repo_root());
    // 不让 .env 或外面的 DATABASE_URL 混进来
    cmd.env_remove("DATABASE_URL");
    if let Some(url) = database_url {
        cmd.env("DATABASE_URL", url);
    }
    cmd.output().expect("garden-admin runs")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// sqlx::test 建的临时库的地址：把 DATABASE_URL 的库名换掉
fn url_of(db: &PgPool) -> String {
    let base = std::env::var("DATABASE_URL").expect("DATABASE_URL is set for tests");
    let name = db.connect_options().get_database().unwrap().to_owned();
    let (server, _) = base.rsplit_once('/').unwrap();
    format!("{server}/{name}")
}

fn real_content() -> engine::Config {
    content::load_dir(&repo_root().join("content")).unwrap()
}

#[test]
fn check_accepts_the_real_content() {
    let o = garden_admin(&["check"], None);
    assert!(o.status.success(), "{}", stderr(&o));
    let c = real_content();
    assert_eq!(
        stdout(&o),
        format!(
            "content 没问题：{} 种花，{} 个花瓶，最多 {} 块地、{} 个市场位，最高 {} 级。\n",
            c.flowers().len(),
            c.vases().len(),
            c.rules().max_plots,
            c.market_max_slots(),
            c.level_xp().len() + 1
        )
    );
}

#[test]
fn check_lists_the_problems_and_fails() {
    let dir = std::env::temp_dir().join(format!("garden-admin-check-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("flowers")).unwrap();
    std::fs::create_dir_all(dir.join("vases")).unwrap();
    std::fs::write(dir.join("flowers/rose.yaml"), "id: [unclosed").unwrap();
    std::fs::write(dir.join("vases/pot.yaml"), "id: pot\nslots: 3\n").unwrap();
    let o = garden_admin(&["check", "--content", dir.to_str().unwrap()], None);
    assert!(!o.status.success());
    let err = stderr(&o);
    assert!(err.contains("flowers/rose.yaml: "), "{err}");
    assert!(err.contains("vases/pot.yaml: "), "{err}");
    assert!(err.contains("rules.yaml: "), "{err}");
}

#[test]
fn import_needs_a_database_url() {
    // 在临时目录里跑，免得读到仓库里的 .env
    let content = repo_root().join("content");
    let o = Command::new(env!("CARGO_BIN_EXE_garden-admin"))
        .args([
            "import",
            "--dry-run",
            "--content",
            content.to_str().unwrap(),
        ])
        .current_dir(std::env::temp_dir())
        .env_remove("DATABASE_URL")
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("DATABASE_URL is not set"),
        "{}",
        stderr(&o)
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn import_writes_the_real_content(db: PgPool) {
    let url = url_of(&db);

    let o = garden_admin(&["import", "--dry-run"], Some(&url));
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    let flowers = real_content().flowers().len();
    assert!(
        out.starts_with(&format!("新增的花（{flowers}）：")),
        "{out}"
    );
    assert!(
        out.contains("\n新增的花瓶（3）：celadon, clay, glaze\n"),
        "{out}"
    );
    assert!(out.ends_with("这是 --dry-run，没有写入数据库。\n"), "{out}");

    let o = garden_admin(&["import"], Some(&url));
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(
        stdout(&o).ends_with("导入完成，配置版本现在是 1。\n"),
        "{}",
        stdout(&o)
    );

    let o = garden_admin(&["import"], Some(&url));
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(stdout(&o), "和数据库里一样，没有要导入的。\n");

    let stored = server::config_store::load(&db).await.unwrap().unwrap();
    assert_eq!(stored.version, 1);
    assert_eq!(stored.config.flowers().len(), flowers);
    assert_eq!(stored.config.vases().len(), 3);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn test_account_creates_then_updates(db: PgPool) {
    let url = url_of(&db);
    let args = [
        "test-account",
        "--phone",
        "+1 555 010 0100",
        "--code",
        "246810",
    ];
    let o = garden_admin(&args, Some(&url));
    assert!(o.status.success(), "{}", stderr(&o));
    let out = stdout(&o);
    assert!(out.starts_with("测试账号 +15550100100（花友"), "{out}");
    assert!(out.ends_with("）建好了，验证码固定是 246810。\n"), "{out}");

    let o = garden_admin(
        &[
            "test-account",
            "--phone",
            "+15550100100",
            "--code",
            "135790",
            "--nickname",
            "测试一号",
        ],
        Some(&url),
    );
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "测试账号 +15550100100（测试一号）已更新，验证码固定是 135790。\n"
    );

    let rows: Vec<(String, String, Option<String>)> =
        sqlx::query_as("SELECT phone, nickname, test_code FROM accounts")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(
        rows,
        [(
            "+15550100100".to_owned(),
            "测试一号".to_owned(),
            Some("135790".to_owned())
        )]
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn test_account_rejects_bad_input(db: PgPool) {
    let url = url_of(&db);
    for (args, message) in [
        (
            ["--phone", "5550100100", "--code", "246810"],
            "手机号格式不对",
        ),
        (
            ["--phone", "+15550100100", "--code", "2468"],
            "验证码要是 6 位数字",
        ),
    ] {
        let mut all = vec!["test-account"];
        all.extend(args);
        let o = garden_admin(&all, Some(&url));
        assert!(!o.status.success());
        assert!(stderr(&o).contains(message), "{}", stderr(&o));
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn min_client_version_shows_and_sets(db: PgPool) {
    let url = url_of(&db);
    let o = garden_admin(&["min-client-version"], Some(&url));
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(stdout(&o), "最低客户端版本是 0.0.0。\n");

    let o = garden_admin(&["min-client-version", "1.2.0"], Some(&url));
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(
        stdout(&o),
        "最低客户端版本 0.0.0 → 1.2.0。低于 1.2.0 的客户端要更新才能进，在线的会被断开。\n"
    );
    let o = garden_admin(&["min-client-version", "1.2.0"], Some(&url));
    assert_eq!(stdout(&o), "最低客户端版本本来就是 1.2.0，没有变。\n");

    let o = garden_admin(&["min-client-version", "1.2"], Some(&url));
    assert!(!o.status.success());
    assert!(
        stderr(&o).contains("不是 主.次.修订 格式的版本号"),
        "{}",
        stderr(&o)
    );

    let stored: String = sqlx::query_scalar("SELECT min_client_version FROM server_meta")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(stored, "1.2.0");
}
