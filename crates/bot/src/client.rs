//! 和服务端说话：HTTP 登录、拿配置，WebSocket 发操作、收推送。

use std::collections::BTreeMap;
use std::fmt;

use anyhow::{Context, anyhow, bail};
use engine::{Config, Flower, Rules, Vase};
use futures_util::{SinkExt, StreamExt};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

/// 用 ring 做 TLS，进程里只装一次。rustls 不再推荐 ring（没有抗量子的密钥交换），
/// 但 sqlx 也用它；换 aws-lc 要多装 cmake 编 C 代码，机器人只连自己的服务端，不值得
#[allow(deprecated)]
pub fn install_tls() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// HTTP 接口：登录、拿配置
pub struct Http {
    base: Url,
    client: reqwest::Client,
}

impl Http {
    /// `base` 是服务端地址，比如 `http://localhost:8080`
    pub fn new(base: &str) -> anyhow::Result<Self> {
        install_tls();
        let base = Url::parse(base).with_context(|| format!("服务端地址不对：{base}"))?;
        Ok(Self {
            base,
            client: reqwest::Client::new(),
        })
    }

    pub fn base(&self) -> &Url {
        &self.base
    }

    /// 发码再登录，返回令牌。只能用测试账号（`garden-admin test-account`）：
    /// 发码时服务端不发短信，验证码是建账号时定的
    pub async fn log_in(&self, phone: &str, code: &str) -> anyhow::Result<String> {
        self.post("/api/sms/code", json!({ "phone": phone }))
            .await
            .context("发验证码")?;
        let body = self
            .post("/api/login", json!({ "phone": phone, "code": code }))
            .await
            .context("登录")?;
        body["token"]
            .as_str()
            .map(str::to_owned)
            .context("登录结果里没有 token")
    }

    /// 整套配置和它的版本
    pub async fn config(&self) -> anyhow::Result<(i64, Config)> {
        #[derive(Deserialize)]
        struct View {
            version: i64,
            rules: Rules,
            level_xp: Vec<i64>,
            plot_costs: BTreeMap<usize, i64>,
            flowers: Vec<Flower>,
            vases: Vec<Vase>,
        }
        let res = self
            .client
            .get(self.base.join("/api/config")?)
            .send()
            .await
            .context("拿配置")?;
        let view: View = serde_json::from_value(check(res).await.context("拿配置")?)?;
        let config = Config::new(
            view.rules,
            view.flowers,
            view.vases,
            view.level_xp,
            view.plot_costs,
        )
        .map_err(|e| anyhow!("服务端的配置有问题：{e}"))?;
        Ok((view.version, config))
    }

    async fn post(&self, path: &str, body: Value) -> anyhow::Result<Value> {
        let res = self
            .client
            .post(self.base.join(path)?)
            .json(&body)
            .send()
            .await?;
        check(res).await
    }
}

async fn check(res: reqwest::Response) -> anyhow::Result<Value> {
    let status = res.status();
    let body: Value = res.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        bail!("服务端回了 {status}：{body}");
    }
    Ok(body)
}

/// 连接断了。`code` 是服务端给的关闭码，网络断了就没有
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub code: Option<u16>,
    pub reason: String,
}

impl fmt::Display for Closed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code {
            Some(code) => write!(f, "连接被关掉了（{code} {}）", self.reason),
            None => write!(f, "连接断了（{}）", self.reason),
        }
    }
}

impl std::error::Error for Closed {}

fn closed(code: Option<u16>, reason: impl Into<String>) -> anyhow::Error {
    Closed {
        code,
        reason: reason.into(),
    }
    .into()
}

/// 一条 WebSocket 游戏连接
pub struct Conn {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    next_id: u64,
    /// 收到过 `config_changed`：要重新拿配置
    pub config_changed: bool,
}

impl Conn {
    /// 连上并等到 `hello`，返回连接和 `hello` 推送
    pub async fn open(
        http: &Http,
        token: &str,
        client_version: &str,
    ) -> anyhow::Result<(Self, Value)> {
        let mut url = http.base().join("/ws")?;
        let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme)
            .map_err(|()| anyhow!("没法把 {url} 换成 {scheme}"))?;
        url.query_pairs_mut()
            .append_pair("token", token)
            .append_pair("client_version", client_version);
        let (ws, _) = tokio_tungstenite::connect_async(url.as_str())
            .await
            .map_err(|e| closed(None, e.to_string()))?;
        let mut conn = Self {
            ws,
            next_id: 1,
            config_changed: false,
        };
        loop {
            let msg = conn.recv().await?;
            if msg["push"] == "hello" {
                return Ok((conn, msg));
            }
        }
    }

    /// 发一个操作，等到它的回复；中间收到的推送记下要紧的
    pub async fn call(&mut self, op: Value) -> anyhow::Result<Value> {
        let id = self.send(op).await?;
        loop {
            let msg = self.recv().await?;
            if msg["re"] == id {
                return Ok(msg);
            }
        }
    }

    /// 只发不等回复（模拟发完就断线）
    pub async fn send(&mut self, mut op: Value) -> anyhow::Result<u64> {
        let id = self.next_id;
        self.next_id += 1;
        op["id"] = id.into();
        self.ws
            .send(Message::Text(op.to_string().into()))
            .await
            .map_err(|e| closed(None, e.to_string()))?;
        Ok(id)
    }

    /// 下一条文本消息；连接关了就是 [`Closed`]
    async fn recv(&mut self) -> anyhow::Result<Value> {
        loop {
            let msg = match self.ws.next().await {
                Some(Ok(msg)) => msg,
                Some(Err(e)) => return Err(closed(None, e.to_string())),
                None => return Err(closed(None, "服务端没说原因")),
            };
            match msg {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(&text)
                        .with_context(|| format!("服务端发来的不是 JSON：{text}"))?;
                    if value["push"] == "config_changed" {
                        self.config_changed = true;
                    }
                    return Ok(value);
                }
                Message::Close(frame) => {
                    let (code, reason) = frame
                        .map(|f| (Some(u16::from(f.code)), f.reason.to_string()))
                        .unwrap_or((None, String::new()));
                    return Err(closed(code, reason));
                }
                // ping 由 tungstenite 自动回 pong
                _ => {}
            }
        }
    }
}
