//! 三级邀请返佣系统
//! 支持两种 Telegram 登录方式：
//! 1. Bot Deep Link（免手机验证，推荐）
//! 2. Telegram Login Widget（备用）

use axum::Json;
use axum::extract::{Path, Query, State};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::env;

use crate::db;
use crate::types::{ApiError, AppState};

// ───────── 常量 ─────────

const PLATFORM_FEE_RATE: f64 = 0.01;
const LEVEL1_RATE: f64 = 0.25;
const LEVEL2_RATE: f64 = 0.03;
const LEVEL3_RATE: f64 = 0.02;
const MIN_WITHDRAWAL: f64 = 5.0;

fn bot_token() -> String {
    env::var("TELEGRAM_BOT_TOKEN").unwrap_or_default()
}

fn bot_username() -> String {
    env::var("TELEGRAM_BOT_USERNAME").unwrap_or_else(|_| "folo_fun_bot".to_owned())
}

fn generate_referral_code() -> String {
    let mut rng = rand::thread_rng();
    let chars: Vec<char> = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789".chars().collect();
    (0..8)
        .map(|_| chars[rng.gen_range(0..chars.len())])
        .collect()
}

/// 对外暴露的邀请码生成器，供邮箱注册等非 Telegram 场景复用。
pub fn generate_public_referral_code() -> String {
    generate_referral_code()
}

fn tg_id_from(from: &Value) -> i64 {
    from.get("id").and_then(Value::as_i64).unwrap_or(0)
}

fn tg_display_name(from: &Value) -> String {
    from.get("username")
        .and_then(Value::as_str)
        .or_else(|| from.get("first_name").and_then(Value::as_str))
        .unwrap_or("user")
        .to_owned()
}

/// 确保 Telegram 用户在本地用户表里存在，并尽量同步 Telegram 实时头像。
async fn ensure_tg_user(from: &Value) -> Result<Option<db::ReferralUser>, anyhow::Error> {
    let tg_id = tg_id_from(from);
    if tg_id <= 0 {
        return Ok(None);
    }

    let tg_username = tg_display_name(from);
    let first_name = from
        .get("first_name")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let last_name = from
        .get("last_name")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let bot_tok = bot_token();
    let photo_url = if bot_tok.is_empty() {
        None
    } else {
        fetch_tg_avatar(&bot_tok, tg_id).await.ok()
    };

    let pool = db::pool().await?;
    sqlx::query(
        "INSERT INTO limebot_users (telegram_id, telegram_username, display_name, first_name, last_name, photo_url, referral_code) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE \
         telegram_username = VALUES(telegram_username), display_name = VALUES(display_name), \
         first_name = VALUES(first_name), last_name = VALUES(last_name), \
         photo_url = COALESCE(VALUES(photo_url), photo_url)"
    )
    .bind(tg_id)
    .bind(&tg_username)
    .bind(&tg_username)
    .bind(&first_name)
    .bind(&last_name)
    .bind(&photo_url)
    .bind(generate_referral_code())
    .execute(pool)
    .await?;

    let user = db::referral_user_by_tg_id(tg_id).await?;
    if let Some(user_ref) = &user {
        let _ = db::ensure_telegram_auth_account(user_ref.id, tg_id).await;
    }
    Ok(user)
}

fn simple_config_key(user_id: u64) -> String {
    format!("{user_id}_default")
}

fn default_simple_config_json() -> Value {
    json!({
        "targetUser": "",
        "forwardFollow": true,
        "followBuy": true,
        "followSell": true,
        "maxTotalSpend": "1000",
        "dailyOrderLimit": "50",
        "minuteOrderLimit": "5",
        "maxTokenSpend": "1000",
        "ratioMode": true,
        "copyRatio": "50",
        "fixedAmount": "1",
        "minBuyAmount": "5",
        "maxBuyAmount": "-",
        "slippagePct": "0",
        "tpSlEnabled": false,
        "percentMode": true,
        "takeProfitPct": "30",
        "stopLossPct": "20"
    })
}

async fn load_simple_config_json(user_id: u64) -> Result<Value, anyhow::Error> {
    Ok(db::load_simple_config(&simple_config_key(user_id))
        .await?
        .unwrap_or_else(default_simple_config_json))
}

async fn save_simple_config_json(
    user_id: u64,
    config: &Value,
    status: &str,
) -> Result<(), anyhow::Error> {
    let target = config
        .get("targetUser")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty());
    db::save_simple_config(&simple_config_key(user_id), target, config, status).await
}

async fn update_simple_config_field(
    user_id: u64,
    field: &str,
    value: &str,
    bool_field: Option<(&str, bool)>,
) -> String {
    let mut config = match load_simple_config_json(user_id).await {
        Ok(config) => config,
        Err(err) => return format!("读取配置失败: {err}"),
    };

    if field == "targetUser" && !value.starts_with("0x") {
        return "目标钱包地址必须是 0x 开头。".to_owned();
    }
    if matches!(field, "copyRatio" | "fixedAmount" | "slippagePct")
        && value.parse::<f64>().map(|v| v < 0.0).unwrap_or(true)
    {
        return "请输入大于等于 0 的数字。".to_owned();
    }

    config[field] = json!(value);
    if let Some((key, enabled)) = bool_field {
        config[key] = json!(enabled);
    }

    match save_simple_config_json(user_id, &config, "saved").await {
        Ok(()) => format_config_text(&config, "配置已更新"),
        Err(err) => format!("保存配置失败: {err}"),
    }
}

async fn start_simple_follow_from_tg(state: AppState, user_id: u64) -> String {
    let config = match load_simple_config_json(user_id).await {
        Ok(config) => config,
        Err(err) => return format!("读取配置失败: {err}"),
    };
    let target = config
        .get("targetUser")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let Some(target) = target else {
        return "请先用 /target 0x... 设置跟单目标。".to_owned();
    };

    let overrides = match crate::api::overrides_from_simple_config_value(&config) {
        Ok(overrides) => overrides,
        Err(err) => return format!("配置参数错误: {}", err.message),
    };

    if let Err(err) = save_simple_config_json(user_id, &config, "running").await {
        return format!("保存配置失败: {err}");
    }

    match crate::api::start_follow_for_target_with_overrides(
        state,
        target.to_owned(),
        overrides,
        None,
        user_id,
    )
    .await
    {
        Ok(resp) => format!(
            "已启动普通跟单。\n目标: {}\n任务 ID: {}\n启动时间: {}",
            resp.target_user, resp.task_id, resp.started_at_local
        ),
        Err(err) => format!("启动跟单失败: {}", err.message),
    }
}

fn format_config_text(config: &Value, title: &str) -> String {
    let target = config
        .get("targetUser")
        .and_then(Value::as_str)
        .unwrap_or("-");
    let ratio_mode = config
        .get("ratioMode")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let amount = if ratio_mode {
        format!(
            "按比例 {}%",
            config
                .get("copyRatio")
                .and_then(Value::as_str)
                .unwrap_or("50")
        )
    } else {
        format!(
            "固定金额 {} USD",
            config
                .get("fixedAmount")
                .and_then(Value::as_str)
                .unwrap_or("1")
        )
    };
    let slippage = config
        .get("slippagePct")
        .and_then(Value::as_str)
        .unwrap_or("0");
    format!(
        "{title}\n目标钱包: {target}\n金额模式: {amount}\n滑点: {slippage}%\n\n命令:\n/target 0x... 设置目标\n/ratio 50 按比例跟单\n/fixed 1 固定金额跟单\n/slippage 0 设置滑点\n/start_follow 启动\n/stop_follow 停止"
    )
}

fn config_keyboard() -> Value {
    json!({
        "inline_keyboard": [
            [
                {"text": "查看配置", "callback_data": "folo_config"},
                {"text": "启动跟单", "callback_data": "folo_start_follow"},
                {"text": "停止跟单", "callback_data": "folo_stop_follow"}
            ],
            [
                {"text": "邀请返佣", "callback_data": "folo_invite"}
            ]
        ]
    })
}

fn referral_keyboard() -> Value {
    json!({
        "inline_keyboard": [
            [
                {"text": "刷新", "callback_data": "folo_refresh_referral"},
                {"text": "申请提现", "callback_data": "folo_withdraw_help"}
            ],
            [
                {"text": "普通配置", "callback_data": "folo_config"}
            ]
        ]
    })
}

/// 安装 Telegram Bot 的命令菜单和默认菜单按钮，方便用户在聊天输入框旁快速展开命令。
pub async fn install_bot_commands() {
    let bot_tok = bot_token();
    if bot_tok.is_empty() {
        return;
    }

    let client = reqwest::Client::new();
    let commands_url = format!("https://api.telegram.org/bot{}/setMyCommands", bot_tok);
    let menu_url = format!("https://api.telegram.org/bot{}/setChatMenuButton", bot_tok);
    let commands = json!({
        "commands": [
            {"command": "config", "description": "查看普通跟单配置"},
            {"command": "target", "description": "设置目标钱包：/target 0x..."},
            {"command": "ratio", "description": "设置比例跟单：/ratio 50"},
            {"command": "fixed", "description": "设置固定金额：/fixed 1"},
            {"command": "slippage", "description": "设置滑点：/slippage 0"},
            {"command": "start_follow", "description": "启动跟单"},
            {"command": "stop_follow", "description": "停止跟单"},
            {"command": "invite", "description": "邀请返佣"},
            {"command": "help", "description": "查看帮助"}
        ],
        "scope": {"type": "default"}
    });

    let menu = json!({"menu_button": {"type": "commands"}});
    let _ = client.post(commands_url).json(&commands).send().await;
    let _ = client.post(menu_url).json(&menu).send().await;
}

// ───────── 请求/响应类型 ─────────

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BindRequest {
    pub referral_code: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferralSummary {
    pub referral_code: String,
    pub invite_link: String,
    pub available_commission: String,
    pub total_commission: String,
    pub withdrawn_commission: String,
    pub pending_withdrawal: String,
    pub invitee_count: u64,
    pub level1_count: u64,
    pub level2_count: u64,
    pub level3_count: u64,
    pub platform_fee_rate: String,
    pub level_rates: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommissionsQuery {
    pub page: Option<u64>,
    pub page_size: Option<u64>,
    pub level: Option<u32>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WithdrawalRequest {
    pub amount_usdc: String,
    pub payout_address: String,
    pub chain: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminCompleteReq {
    pub tx_hash: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminRejectReq {
    pub reason: String,
}

// ───────── API: Bot Deep Link 登录 (Legacy / Will be handled by auth.rs) ─────────

/// POST /api/referral/auth/telegram/webhook — Telegram Bot webhook。
/// 同时处理登录、普通配置命令、跟单启停和邀请返佣菜单。
pub async fn telegram_webhook(
    State(state): State<AppState>,
    Json(body): Json<Value>,
) -> Json<Value> {
    if let Some(callback) = body.get("callback_query") {
        handle_tg_callback(state, callback).await;
        return Json(json!({"ok": true}));
    }

    if let Some(msg) = body.get("message") {
        let text = msg.get("text").and_then(|t| t.as_str()).unwrap_or("");
        let chat_id = msg
            .get("chat")
            .and_then(|c| c.get("id"))
            .and_then(|v| v.as_i64());
        let from = msg.get("from").cloned().unwrap_or(json!({}));

        if let Some(nonce) = text.strip_prefix("/start login_") {
            let nonce = nonce.trim().to_owned();
            let tg_id = tg_id_from(&from);

            if tg_id > 0 {
                if let Ok(Some(_user)) = ensure_tg_user(&from).await {
                    // Update session
                    if let Ok(pool) = db::pool().await {
                        let _ = sqlx::query("UPDATE limebot_telegram_login_sessions SET telegram_id = ? WHERE nonce = ? AND status = 'pending'")
                            .bind(tg_id)
                            .bind(&nonce)
                            .execute(pool)
                            .await;
                    }
                }

                // Send Login Button
                let bot_tok = bot_token();
                if !bot_tok.is_empty() {
                    if let Some(cid) = chat_id {
                        let _ = send_tg_login_card(&bot_tok, cid, &nonce).await;
                    }
                }
            }
        } else if let Some(code) = text.strip_prefix("/start ref_") {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                let _ = bind_inviter_if_possible(user.id, code.trim()).await;
                send_referral_card(cid, user.id).await;
            }
        } else if text == "/start" || text.starts_with("/start ") {
            if let Some(cid) = chat_id {
                let _ = ensure_tg_user(&from).await;
                
                // Generate a login nonce for plain /start to allow direct login
                let nonce = generate_login_nonce();
                if let (Ok(pool), Ok(_)) = (db::pool().await, store_login_session(&nonce).await) {
                     let tg_id = tg_id_from(&from);
                     if tg_id > 0 {
                         let _ = sqlx::query("UPDATE limebot_telegram_login_sessions SET telegram_id = ? WHERE nonce = ? AND status = 'pending'")
                            .bind(tg_id)
                            .bind(&nonce)
                            .execute(pool)
                            .await;
                     }
                     let bot_tok = bot_token();
                     send_tg_login_card(&bot_tok, cid, &nonce).await;
                } else {
                    let bot_tok = bot_token();
                    send_tg_welcome(&bot_tok, cid).await;
                }
            }
        } else if text == "/config" {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                send_simple_config_card(cid, user.id).await;
            }
        } else if let Some(target) = text.strip_prefix("/target ") {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                let reply =
                    update_simple_config_field(user.id, "targetUser", target.trim(), None).await;
                let bot_tok = bot_token();
                send_tg_plain(&bot_tok, cid, &reply, Some(config_keyboard())).await;
            }
        } else if let Some(ratio) = text.strip_prefix("/ratio ") {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                let reply = update_simple_config_field(
                    user.id,
                    "copyRatio",
                    ratio.trim(),
                    Some(("ratioMode", true)),
                )
                .await;
                let bot_tok = bot_token();
                send_tg_plain(&bot_tok, cid, &reply, Some(config_keyboard())).await;
            }
        } else if let Some(fixed) = text.strip_prefix("/fixed ") {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                let reply = update_simple_config_field(
                    user.id,
                    "fixedAmount",
                    fixed.trim(),
                    Some(("ratioMode", false)),
                )
                .await;
                let bot_tok = bot_token();
                send_tg_plain(&bot_tok, cid, &reply, Some(config_keyboard())).await;
            }
        } else if let Some(slippage) = text.strip_prefix("/slippage ") {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                let reply =
                    update_simple_config_field(user.id, "slippagePct", slippage.trim(), None).await;
                let bot_tok = bot_token();
                send_tg_plain(&bot_tok, cid, &reply, Some(config_keyboard())).await;
            }
        } else if text == "/start_follow" {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                let reply = start_simple_follow_from_tg(state, user.id).await;
                let bot_tok = bot_token();
                send_tg_plain(&bot_tok, cid, &reply, Some(config_keyboard())).await;
            }
        } else if text == "/stop_follow" {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                let stopped = state.stop_running(user.id);
                let reply = if stopped {
                    "已停止当前跟单。"
                } else {
                    "当前没有运行中的跟单。"
                };
                let bot_tok = bot_token();
                send_tg_plain(&bot_tok, cid, reply, Some(config_keyboard())).await;
            }
        } else if text == "/invite" || text == "/referral" {
            if let (Some(cid), Ok(Some(user))) = (chat_id, ensure_tg_user(&from).await) {
                send_referral_card(cid, user.id).await;
            }
        } else if text == "/help" {
            let bot_tok = bot_token();
            if !bot_tok.is_empty() {
                if let Some(cid) = chat_id {
                    let text = "可用命令:\n/config 查看普通配置\n/target 0x... 设置跟单目标\n/ratio 50 设置比例跟单\n/fixed 1 设置固定金额\n/slippage 0 设置滑点\n/start_follow 启动跟单\n/stop_follow 停止跟单\n/invite 查看邀请返佣";
                    send_tg_plain(&bot_tok, cid, text, Some(config_keyboard())).await;
                }
            }
        }
    }

    Json(json!({"ok": true}))
}

// ───────── Telegram Bot API helpers ─────────

async fn handle_tg_callback(state: AppState, callback: &Value) {
    let bot_tok = bot_token();
    if bot_tok.is_empty() {
        return;
    }

    let callback_id = callback.get("id").and_then(Value::as_str).unwrap_or("");
    let data = callback.get("data").and_then(Value::as_str).unwrap_or("");
    let from = callback.get("from").cloned().unwrap_or(json!({}));
    let chat_id = callback
        .get("message")
        .and_then(|m| m.get("chat"))
        .and_then(|c| c.get("id"))
        .and_then(Value::as_i64);

    let user = match ensure_tg_user(&from).await {
        Ok(Some(user)) => user,
        _ => {
            answer_callback(&bot_tok, callback_id, "请先发送 /start 初始化账号").await;
            return;
        }
    };

    let Some(chat_id) = chat_id else {
        answer_callback(&bot_tok, callback_id, "无法读取会话").await;
        return;
    };

    match data {
        "folo_config" => {
            answer_callback(&bot_tok, callback_id, "已刷新配置").await;
            send_simple_config_card(chat_id, user.id).await;
        }
        "folo_start_follow" => {
            answer_callback(&bot_tok, callback_id, "正在启动").await;
            let reply = start_simple_follow_from_tg(state, user.id).await;
            send_tg_plain(&bot_tok, chat_id, &reply, Some(config_keyboard())).await;
        }
        "folo_stop_follow" => {
            let stopped = state.stop_running(user.id);
            answer_callback(
                &bot_tok,
                callback_id,
                if stopped {
                    "已停止"
                } else {
                    "没有运行中的跟单"
                },
            )
            .await;
            let reply = if stopped {
                "已停止当前跟单。"
            } else {
                "当前没有运行中的跟单。"
            };
            send_tg_plain(&bot_tok, chat_id, reply, Some(config_keyboard())).await;
        }
        "folo_invite" | "folo_refresh_referral" => {
            answer_callback(&bot_tok, callback_id, "已刷新返佣数据").await;
            send_referral_card(chat_id, user.id).await;
        }
        "folo_withdraw_help" => {
            answer_callback(&bot_tok, callback_id, "提现申请请在网页返佣页提交").await;
        }
        _ => {
            answer_callback(&bot_tok, callback_id, "未知操作").await;
        }
    }
}

async fn send_simple_config_card(chat_id: i64, user_id: u64) {
    let bot_tok = bot_token();
    if bot_tok.is_empty() {
        return;
    }
    let text = match load_simple_config_json(user_id).await {
        Ok(config) => format_config_text(&config, "普通跟单配置"),
        Err(err) => format!("读取配置失败: {err}"),
    };
    send_tg_plain(&bot_tok, chat_id, &text, Some(config_keyboard())).await;
}

async fn bind_inviter_if_possible(user_id: u64, referral_code: &str) -> Result<(), anyhow::Error> {
    let user = match db::referral_user_by_id(user_id).await? {
        Some(user) => user,
        None => return Ok(()),
    };
    if user.referred_by.is_some() {
        return Ok(());
    }
    let inviter = match db::referral_user_by_code(referral_code).await? {
        Some(inviter) => inviter,
        None => return Ok(()),
    };
    if inviter.id != user_id && !check_circular(user_id, inviter.id).await {
        db::bind_referral(user_id, inviter.id).await?;
    }
    Ok(())
}

/// 供邮箱注册完成后绑定邀请码使用。
pub async fn bind_inviter_for_registered_user(
    user_id: u64,
    referral_code: &str,
) -> Result<(), anyhow::Error> {
    bind_inviter_if_possible(user_id, referral_code).await
}

async fn send_referral_card(chat_id: i64, user_id: u64) {
    let bot_tok = bot_token();
    if bot_tok.is_empty() {
        return;
    }
    let text = match referral_card_text(user_id).await {
        Ok(text) => text,
        Err(err) => format!("读取返佣数据失败: {err}"),
    };
    send_tg_plain(&bot_tok, chat_id, &text, Some(referral_keyboard())).await;
}

async fn referral_card_text(user_id: u64) -> Result<String, anyhow::Error> {
    let user = db::referral_user_by_id(user_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("用户不存在"))?;
    let stats = db::referral_commission_stats(user_id).await?;
    let counts = db::referral_invitee_counts(user_id).await?;
    let pending = db::referral_pending_withdrawal_sum(user_id).await?;
    let link = format!(
        "https://t.me/{}?start=ref_{}",
        bot_username(),
        user.referral_code
    );

    Ok(format!(
        "邀请链接: {link}\n\
         邀请码: {}\n\n\
         邀请返佣比例:\n\
         一级: {:.0}%\n\
         二级: {:.0}%\n\
         三级: {:.0}%\n\n\
         可提现: {:.6} USDC\n\
         累计返佣: {:.6} USDC\n\
         已提现: {:.6} USDC\n\
         处理中: {:.6} USDC\n\
         累计邀请: {} 人\n\n\
         规则:\n\
         1. 好友通过你的链接进入并完成跟单后产生返佣。\n\
         2. 返佣按平台手续费计算，支持三级邀请。\n\
         3. 满 {:.2} USDC 可在网页返佣页申请提现。",
        user.referral_code,
        LEVEL1_RATE * 100.0,
        LEVEL2_RATE * 100.0,
        LEVEL3_RATE * 100.0,
        stats.available,
        stats.total,
        stats.withdrawn,
        pending,
        counts.total,
        MIN_WITHDRAWAL
    ))
}

async fn send_tg_plain(bot_token: &str, chat_id: i64, text: &str, reply_markup: Option<Value>) {
    if bot_token.is_empty() {
        return;
    }
    let url = format!("https://api.telegram.org/bot{}/sendMessage", bot_token);
    let client = reqwest::Client::new();
    let mut body = json!({
        "chat_id": chat_id,
        "text": text,
        "disable_web_page_preview": true,
    });
    if let Some(markup) = reply_markup {
        body["reply_markup"] = markup;
    }
    match client.post(&url).json(&body).send().await {
        Ok(resp) if !resp.status().is_success() => {
            if let Ok(err_body) = resp.text().await {
                eprintln!("Telegram API error: {}", err_body);
            }
        }
        Err(err) => eprintln!("Telegram network error: {}", err),
        _ => {}
    }
}

async fn send_tg_login_card(bot_token: &str, chat_id: i64, nonce: &str) {
    let url = format!("https://api.telegram.org/bot{}/sendMessage", bot_token);
    let client = reqwest::Client::new();
    let text = "🚀 *Welcome to FOLO\\.fun*\n\n\
                Unlock your copy\\-trading edge\\.\n\
                Click the button below to log in\\.";
    let web_origin =
        env::var("PUBLIC_WEB_ORIGIN").unwrap_or_else(|_| "https://folo.fun".to_string());
    let login_url = format!("{}/auth/telegram/callback?token={}", web_origin, nonce);
    let keyboard = json!({
        "inline_keyboard": [[{
            "text": "🔐 Login",
            "url": login_url
        }]]
    });
    let resp = client
        .post(&url)
        .json(&json!({
            "chat_id": chat_id,
            "text": text,
            "parse_mode": "MarkdownV2",
            "reply_markup": keyboard,
        }))
        .send()
        .await;
    
    match resp {
        Ok(r) if !r.status().is_success() => {
            if let Ok(err_body) = r.text().await {
                eprintln!("Telegram API error (Login Card): {}", err_body);
            }
        }
        Err(err) => eprintln!("Telegram network error (Login Card): {}", err),
        _ => {}
    }
}

async fn send_tg_welcome(bot_token: &str, chat_id: i64) {
    let url = format!("https://api.telegram.org/bot{}/sendMessage", bot_token);
    let client = reqwest::Client::new();
    let resp = client
        .post(&url)
        .json(&json!({
            "chat_id": chat_id,
            "text": "👋 Welcome to FOLO.fun Bot!\n\nVisit https://folo.fun to start copy-trading.",
        }))
        .send()
        .await;

    match resp {
        Ok(r) if !r.status().is_success() => {
            if let Ok(err_body) = r.text().await {
                eprintln!("Telegram API error (Welcome): {}", err_body);
            }
        }
        Err(err) => eprintln!("Telegram network error (Welcome): {}", err),
        _ => {}
    }
}

async fn answer_callback(bot_token: &str, callback_query_id: &str, text: &str) {
    let url = format!(
        "https://api.telegram.org/bot{}/answerCallbackQuery",
        bot_token
    );
    let client = reqwest::Client::new();
    let _ = client
        .post(&url)
        .json(&json!({"callback_query_id": callback_query_id, "text": text}))
        .send()
        .await;
}

async fn fetch_tg_avatar(bot_token: &str, tg_id: i64) -> Result<String, anyhow::Error> {
    let client = reqwest::Client::new();

    // 1. Get photos
    let photos_url = format!(
        "https://api.telegram.org/bot{}/getUserProfilePhotos",
        bot_token
    );
    let resp = client
        .get(&photos_url)
        .query(&[("user_id", tg_id), ("limit", 1)])
        .send()
        .await?
        .json::<Value>()
        .await?;

    let file_id = resp
        .get("result")
        .and_then(|r| r.get("photos"))
        .and_then(|p| p.as_array())
        .and_then(|p| p.first())
        .and_then(|p| p.as_array())
        .and_then(|p| p.last()) // Get the largest size
        .and_then(|p| p.get("file_id"))
        .and_then(|v| v.as_str());

    let Some(file_id) = file_id else {
        return Err(anyhow::anyhow!("No profile photo"));
    };

    // 2. Get file path
    let file_info_url = format!("https://api.telegram.org/bot{}/getFile", bot_token);
    let file_resp = client
        .get(&file_info_url)
        .query(&[("file_id", file_id)])
        .send()
        .await?
        .json::<Value>()
        .await?;

    let file_path = file_resp
        .get("result")
        .and_then(|r| r.get("file_path"))
        .and_then(|v| v.as_str());

    let Some(file_path) = file_path else {
        return Err(anyhow::anyhow!("Could not get file path"));
    };

    Ok(format!(
        "https://api.telegram.org/file/bot{}/{}",
        bot_token, file_path
    ))
}

fn generate_login_nonce() -> String {
    let mut rng = rand::thread_rng();
    let chars: Vec<char> = "abcdefghjkmnpqrstuvwxyz23456789".chars().collect();
    (0..24)
        .map(|_| chars[rng.gen_range(0..chars.len())])
        .collect()
}

async fn store_login_session(nonce: &str) -> Result<(), anyhow::Error> {
    let pool = db::pool().await?;
    sqlx::query(
        "INSERT INTO limebot_telegram_login_sessions (nonce, expires_at) VALUES (?, DATE_ADD(NOW(), INTERVAL 10 MINUTE))",
    )
    .bind(nonce)
    .execute(pool)
    .await?;
    Ok(())
}

// ───────── API: 绑定邀请码 ─────────

/// POST /api/referral/bind
pub async fn bind(
    user: crate::auth::CurrentUser,
    Json(req): Json<BindRequest>,
) -> Result<Json<Value>, ApiError> {
    let user_id = user.id;
    let user = db::referral_user_by_id(user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("用户不存在"))?;
    if user.referred_by.is_some() {
        return Err(ApiError::bad_request("已绑定邀请人，不能重复绑定"));
    }
    let inviter = db::referral_user_by_code(req.referral_code.trim())
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("邀请码不存在"))?;
    if inviter.id == user_id {
        return Err(ApiError::bad_request("不能使用自己的邀请码"));
    }
    if check_circular(user_id, inviter.id).await {
        return Err(ApiError::bad_request("不能形成循环邀请关系"));
    }
    db::bind_referral(user_id, inviter.id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"ok": true, "message": "邀请码绑定成功"})))
}

// ───────── API: Summary ─────────

/// GET /api/referral/summary
pub async fn summary(user: crate::auth::CurrentUser) -> Result<Json<ReferralSummary>, ApiError> {
    let user_id = user.id;
    let user = db::referral_user_by_id(user_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("用户不存在"))?;
    let stats = db::referral_commission_stats(user_id)
        .await
        .map_err(ApiError::internal)?;
    let counts = db::referral_invitee_counts(user_id)
        .await
        .map_err(ApiError::internal)?;
    let pending = db::referral_pending_withdrawal_sum(user_id)
        .await
        .map_err(ApiError::internal)?;
    let base = env::var("REFERRAL_BASE_URL").unwrap_or_else(|_| "https://folo.fun".to_owned());

    Ok(Json(ReferralSummary {
        referral_code: user.referral_code.clone(),
        invite_link: format!("{}/referrals?ref={}", base, user.referral_code),
        available_commission: format!("{:.6}", stats.available),
        total_commission: format!("{:.6}", stats.total),
        withdrawn_commission: format!("{:.6}", stats.withdrawn),
        pending_withdrawal: format!("{:.6}", pending),
        invitee_count: counts.total,
        level1_count: counts.level1,
        level2_count: counts.level2,
        level3_count: counts.level3,
        platform_fee_rate: "0.01".to_owned(),
        level_rates: json!({"level1": "0.25", "level2": "0.03", "level3": "0.02"}),
    }))
}

// ───────── API: Invitees, Commissions, Withdrawals ─────────

/// GET /api/referral/invitees
pub async fn invitees(user: crate::auth::CurrentUser) -> Result<Json<Value>, ApiError> {
    let user_id = user.id;
    let items = db::referral_invitees(user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"items": items})))
}

/// GET /api/referral/commissions
pub async fn commissions(
    user: crate::auth::CurrentUser,
    Query(q): Query<CommissionsQuery>,
) -> Result<Json<Value>, ApiError> {
    let user_id = user.id;
    let page = q.page.unwrap_or(1).max(1);
    let size = q.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * size;
    let (items, total) =
        db::referral_commissions_list(user_id, q.level, q.status.as_deref(), size, offset)
            .await
            .map_err(ApiError::internal)?;
    Ok(Json(json!({"items": items, "total": total})))
}

/// GET /api/referral/withdrawals
pub async fn withdrawals(user: crate::auth::CurrentUser) -> Result<Json<Value>, ApiError> {
    let user_id = user.id;
    let items = db::referral_withdrawals_list(user_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"items": items})))
}

/// POST /api/referral/withdrawals
pub async fn create_withdrawal(
    user: crate::auth::CurrentUser,
    Json(req): Json<WithdrawalRequest>,
) -> Result<Json<Value>, ApiError> {
    let user_id = user.id;
    let amount: f64 = req
        .amount_usdc
        .parse()
        .map_err(|_| ApiError::bad_request("金额格式不正确"))?;
    if amount < MIN_WITHDRAWAL {
        return Err(ApiError::bad_request(&format!(
            "最小提现 {MIN_WITHDRAWAL} USDC"
        )));
    }
    let addr = req.payout_address.trim();
    if !addr.starts_with("0x") {
        return Err(ApiError::bad_request("请输入合法提现地址"));
    }
    let stats = db::referral_commission_stats(user_id)
        .await
        .map_err(ApiError::internal)?;
    if amount > stats.available {
        return Err(ApiError::bad_request("提现金额超过可用余额"));
    }
    let chain = req.chain.unwrap_or_else(|| "polygon".to_owned());
    db::create_referral_withdrawal(user_id, amount, addr, &chain)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"ok": true, "message": "提现申请已提交"})))
}

// ───────── Admin API ─────────

pub async fn admin_withdrawals(user: crate::auth::CurrentUser) -> Result<Json<Value>, ApiError> {
    if !user.is_admin {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    let items = db::referral_all_withdrawals()
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"items": items})))
}

pub async fn admin_approve(
    user: crate::auth::CurrentUser,
    Path(id): Path<u64>,
) -> Result<Json<Value>, ApiError> {
    if !user.is_admin {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    db::referral_update_withdrawal_status(id, "approved", None, None)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"ok": true})))
}

pub async fn admin_complete(
    user: crate::auth::CurrentUser,
    Path(id): Path<u64>,
    Json(req): Json<AdminCompleteReq>,
) -> Result<Json<Value>, ApiError> {
    if !user.is_admin {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    db::referral_update_withdrawal_status(id, "completed", Some(&req.tx_hash), None)
        .await
        .map_err(ApiError::internal)?;
    db::referral_mark_commissions_withdrawn(id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"ok": true})))
}

pub async fn admin_reject(
    user: crate::auth::CurrentUser,
    Path(id): Path<u64>,
    Json(req): Json<AdminRejectReq>,
) -> Result<Json<Value>, ApiError> {
    if !user.is_admin {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    db::referral_unfreeze_commissions(id)
        .await
        .map_err(ApiError::internal)?;
    db::referral_update_withdrawal_status(id, "rejected", None, Some(&req.reason))
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({"ok": true})))
}

// ───────── 返佣计算引擎 ─────────

/// 每笔成功跟单后调用
pub async fn generate_referral_commissions(source_trade_id: u64) -> Result<(), anyhow::Error> {
    let trade = match db::follow_trade_by_id(source_trade_id).await? {
        Some(t) => t,
        None => return Ok(()),
    };
    if trade.status != "success" || trade.order_status.as_deref() != Some("Matched") {
        return Ok(());
    }
    let trade_value: f64 = trade
        .trade_value_usdc
        .as_deref()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    if trade_value <= 0.0 {
        return Ok(());
    }

    let user = match db::referral_user_by_id(trade.user_id).await? {
        Some(u) => u,
        None => return Ok(()),
    };

    let platform_fee = trade_value * PLATFORM_FEE_RATE;
    db::insert_platform_fee(
        user.id,
        source_trade_id,
        trade_value,
        PLATFORM_FEE_RATE,
        platform_fee,
    )
    .await?;
    let rates = [LEVEL1_RATE, LEVEL2_RATE, LEVEL3_RATE];
    let mut current_user_id = user.id;

    for level in 1..=3usize {
        let cu = match db::referral_user_by_id(current_user_id).await? {
            Some(u) => u,
            None => break,
        };
        let inviter_id = match cu.referred_by {
            Some(id) => id,
            None => break,
        };
        let commission = platform_fee * rates[level - 1];
        let _ = db::insert_referral_commission(
            inviter_id,
            user.id,
            source_trade_id,
            level as u32,
            trade_value,
            platform_fee,
            rates[level - 1],
            commission,
        )
        .await;
        current_user_id = inviter_id;
    }
    Ok(())
}

async fn check_circular(new_user_id: u64, inviter_id: u64) -> bool {
    let mut current = inviter_id;
    for _ in 0..10 {
        if current == new_user_id {
            return true;
        }
        match db::referral_user_by_id(current).await {
            Ok(Some(u)) => match u.referred_by {
                Some(p) => current = p,
                None => return false,
            },
            _ => return false,
        }
    }
    false
}
