//! 微信小游戏登录（M3）：用 `wx.login` 得到的 code 调 `jscode2session` 换 openid。
//! 玩家起的公司名走微信内容安全接口（M5，`msg_sec_check`）。
//! 接口走 `WxClient` trait，测试里注入 mock，不访问外网。AppSecret 只从环境变量来（见 config）。

use std::future::Future;
use std::pin::Pin;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::base::config::{Config, WxSecret};

pub const JSCODE2SESSION_URL: &str = "https://api.weixin.qq.com/sns/jscode2session";
pub const ACCESS_TOKEN_URL: &str = "https://api.weixin.qq.com/cgi-bin/token";
pub const MSG_SEC_CHECK_URL: &str = "https://api.weixin.qq.com/wxa/msg_sec_check";

/// 微信返回的身份。只用 openid；unionid 和 session_key 不存不记。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WxIdentity {
    pub openid: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WxError {
    /// 服务器没配 AppSecret。
    Unconfigured,
    /// 微信拒绝了这个 code（过期、用过、伪造，或被风控）。
    InvalidCode,
    /// 连不上微信，或返回的内容不对。详情只写日志。
    Upstream(String),
}

pub type WxFuture<'a> = Pin<Box<dyn Future<Output = Result<WxIdentity, WxError>> + Send + 'a>>;

/// 内容安全检查的结论。微信 v2 接口的 suggest：pass 通过；risky（违规）和 review（疑似）都当不通过。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextVerdict {
    Pass,
    Risky,
}

pub type CheckFuture<'a> = Pin<Box<dyn Future<Output = Result<TextVerdict, WxError>> + Send + 'a>>;

/// 换 openid、查内容安全的接口。生产用 `HttpWxClient`，测试用 mock。
pub trait WxClient: Send + Sync {
    fn jscode2session<'a>(&'a self, code: &'a str) -> WxFuture<'a>;

    /// 检查一段玩家输入的文字（公司名）。默认全部通过：只有登录用的 mock 不关心它。
    fn msg_sec_check<'a>(&'a self, _openid: &'a str, _content: &'a str) -> CheckFuture<'a> {
        Box::pin(async { Ok(TextVerdict::Pass) })
    }
}

/// 真正调用微信的实现。
pub struct HttpWxClient {
    url: String,
    appid: String,
    secret: Option<WxSecret>,
    http: reqwest::Client,
    /// access_token 缓存（微信给 2 小时，提前 5 分钟换新）。
    token: tokio::sync::Mutex<Option<(String, Instant)>>,
}

impl HttpWxClient {
    pub fn from_config(config: &Config) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("reqwest 客户端构建失败");
        Self {
            url: JSCODE2SESSION_URL.to_string(),
            appid: config.wx_app_id.clone(),
            secret: config.wx_app_secret.clone(),
            http,
            token: tokio::sync::Mutex::new(None),
        }
    }

    /// 取（必要时换新）access_token。
    async fn access_token(&self, force: bool) -> Result<String, WxError> {
        let secret = self.secret.as_ref().ok_or(WxError::Unconfigured)?;
        let mut cache = self.token.lock().await;
        if !force {
            if let Some((t, until)) = cache.as_ref() {
                if Instant::now() < *until {
                    return Ok(t.clone());
                }
            }
        }
        let resp = self
            .http
            .get(ACCESS_TOKEN_URL)
            .query(&[("grant_type", "client_credential"), ("appid", self.appid.as_str()), ("secret", secret.expose())])
            .send()
            .await
            .map_err(|e| WxError::Upstream(e.without_url().to_string()))?;
        let body: TokenBody = resp.json().await.map_err(|e| WxError::Upstream(e.without_url().to_string()))?;
        if let Some(errcode) = body.errcode.filter(|c| *c != 0) {
            return Err(WxError::Upstream(format!("token errcode {errcode}")));
        }
        let token = body.access_token.filter(|t| !t.is_empty()).ok_or_else(|| WxError::Upstream("响应里没有 access_token".to_string()))?;
        let ttl = body.expires_in.unwrap_or(7200).saturating_sub(300).max(60);
        *cache = Some((token.clone(), Instant::now() + Duration::from_secs(ttl)));
        Ok(token)
    }

    async fn check_once(&self, token: &str, openid: &str, content: &str) -> Result<SecBody, WxError> {
        let resp = self
            .http
            .post(MSG_SEC_CHECK_URL)
            .query(&[("access_token", token)])
            // scene 1 = 资料（昵称、简介等）；version 2 要 openid
            .json(&serde_json::json!({ "version": 2, "openid": openid, "scene": 1, "content": content }))
            .send()
            .await
            .map_err(|e| WxError::Upstream(e.without_url().to_string()))?;
        resp.json().await.map_err(|e| WxError::Upstream(e.without_url().to_string()))
    }
}

#[derive(Deserialize)]
struct TokenBody {
    access_token: Option<String>,
    expires_in: Option<u64>,
    errcode: Option<i64>,
}

#[derive(Deserialize)]
struct SecResult {
    suggest: Option<String>,
}

#[derive(Deserialize)]
struct SecBody {
    errcode: Option<i64>,
    result: Option<SecResult>,
}

/// access_token 失效 / 过期（缓存的那个被微信作废了）：换新的再试一次。
const TOKEN_EXPIRED: [i64; 3] = [40001, 40014, 42001];

#[derive(Deserialize)]
struct Jscode2SessionBody {
    openid: Option<String>,
    errcode: Option<i64>,
}

/// 微信的错误码里，这几个表示 code 本身有问题（对玩家是“登录失败”）；其余是配置或上游问题。
const CODE_PROBLEMS: [i64; 4] = [40029, 40163, 41008, 40226];

impl WxClient for HttpWxClient {
    fn jscode2session<'a>(&'a self, code: &'a str) -> WxFuture<'a> {
        Box::pin(async move {
            let secret = self.secret.as_ref().ok_or(WxError::Unconfigured)?;
            // reqwest 的错误里带 URL，URL 含 secret；一律用 without_url() 去掉。
            let resp = self
                .http
                .get(&self.url)
                .query(&[
                    ("appid", self.appid.as_str()),
                    ("secret", secret.expose()),
                    ("js_code", code),
                    ("grant_type", "authorization_code"),
                ])
                .send()
                .await
                .map_err(|e| WxError::Upstream(e.without_url().to_string()))?;
            let body: Jscode2SessionBody = resp
                .json()
                .await
                .map_err(|e| WxError::Upstream(e.without_url().to_string()))?;

            if let Some(errcode) = body.errcode.filter(|c| *c != 0) {
                if CODE_PROBLEMS.contains(&errcode) {
                    return Err(WxError::InvalidCode);
                }
                return Err(WxError::Upstream(format!("jscode2session errcode {errcode}")));
            }
            let openid = body
                .openid
                .filter(|s| !s.is_empty())
                .ok_or_else(|| WxError::Upstream("响应里没有 openid".to_string()))?;
            Ok(WxIdentity { openid })
        })
    }

    fn msg_sec_check<'a>(&'a self, openid: &'a str, content: &'a str) -> CheckFuture<'a> {
        Box::pin(async move {
            let mut token = self.access_token(false).await?;
            let mut body = self.check_once(&token, openid, content).await?;
            if body.errcode.is_some_and(|c| TOKEN_EXPIRED.contains(&c)) {
                token = self.access_token(true).await?;
                body = self.check_once(&token, openid, content).await?;
            }
            if let Some(errcode) = body.errcode.filter(|c| *c != 0) {
                // 87014 是旧接口的「内容含违法违规」；v2 正常走 result.suggest
                if errcode == 87014 {
                    return Ok(TextVerdict::Risky);
                }
                return Err(WxError::Upstream(format!("msg_sec_check errcode {errcode}")));
            }
            match body.result.and_then(|r| r.suggest).as_deref() {
                Some("pass") => Ok(TextVerdict::Pass),
                Some(_) => Ok(TextVerdict::Risky),
                None => Err(WxError::Upstream("响应里没有 suggest".to_string())),
            }
        })
    }
}
