//! HTTP API 路由处理模块

use alloy_primitives::hex;
use alloy_signer_local::PrivateKeySigner;
use anyhow::anyhow;
use axum::Json;
use axum::extract::{Path, Query, State};
use polymarket_client_sdk_v2::auth::Signer;
use polymarket_client_sdk_v2::types::{Address, Decimal};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::str::FromStr as _;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::db;
use crate::follow;
use crate::market_data;
use crate::types::*;
use crate::util::*;
use crate::wallet::*;

static SMART_MONEY_CACHE: OnceLock<Mutex<HashMap<String, (Instant, Value)>>> = OnceLock::new();
const SMART_MONEY_CACHE_TTL: Duration = Duration::from_secs(30);
const SMART_MONEY_API: &str = "https://data-api.polymarket.com/v1/leaderboard";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartMoneyQuery {
    category: Option<String>,
    time_period: Option<String>,
    order_by: Option<String>,
    limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUsersQuery {
    search: Option<String>,
    status: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminLimitQuery {
    limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminUserStatusPayload {
    status: String,
}

fn require_admin(user: &crate::auth::CurrentUser) -> Result<(), ApiError> {
    if !user.is_admin {
        return Err(ApiError::unauthorized("需要管理员权限"));
    }
    Ok(())
}

pub async fn admin_users(
    user: crate::auth::CurrentUser,
    Query(q): Query<AdminUsersQuery>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(50).clamp(1, 500);
    let offset = page.saturating_sub(1).saturating_mul(page_size);
    let users = db::admin_list_users(q.search.as_deref(), q.status.as_deref(), page_size, offset)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({
        "users": users,
        "page": page,
        "pageSize": page_size
    })))
}

pub async fn admin_user_detail(
    user: crate::auth::CurrentUser,
    Path(id): Path<u64>,
    Query(q): Query<AdminLimitQuery>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let detail = db::admin_user_detail(id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("用户不存在"))?;
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let trades = db::admin_list_user_trades(id, limit)
        .await
        .map_err(ApiError::internal)?;
    let wallets = db::admin_list_user_wallets(id)
        .await
        .map_err(ApiError::internal)?;
    let tasks = db::admin_list_user_tasks(id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({
        "user": detail,
        "trades": trades,
        "wallets": wallets,
        "tasks": tasks
    })))
}

pub async fn admin_set_user_status(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Path(id): Path<u64>,
    Json(payload): Json<AdminUserStatusPayload>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&user)?;
    let status = payload.status.trim().to_ascii_lowercase();
    if !matches!(status.as_str(), "active" | "banned") {
        return Err(ApiError::bad_request("状态只能是 active 或 banned"));
    }
    let affected = db::admin_set_user_status(id, &status)
        .await
        .map_err(ApiError::internal)?;
    if affected == 0 {
        return Err(ApiError::bad_request("用户不存在"));
    }
    let mut stopped = false;
    if status == "banned" {
        stopped = state.stop_running(id);
        db::stop_user_follow_tasks(id)
            .await
            .map_err(ApiError::internal)?;
    }
    Ok(Json(json!({
        "ok": true,
        "status": status,
        "stopped": stopped
    })))
}

/// 解析目标地址
pub fn parse_target_address(raw: &str) -> Result<Address, ApiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ApiError::bad_request("请输入要跟单的钱包地址"));
    }
    Address::from_str(trimmed).map_err(|_| ApiError::bad_request("目标地址不是合法 0x 地址"))
}

/// 从配置 JSON 中提取目标地址
fn target_from_config_value(value: &Value) -> Option<String> {
    ["targetWallet", "targetUser"].iter().find_map(|key| {
        value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToOwned::to_owned)
    })
}

/// 从字段构建运行时覆盖参数
fn overrides_from_fields(
    amount_mode: &str,
    fixed_amount: &str,
    copy_ratio: &str,
    slippage_pct: &str,
) -> Result<RuntimeOverrides, ApiError> {
    let mut o = RuntimeOverrides {
        slippage_pct: parse_optional_decimal(slippage_pct, "滑点")?,
        ..Default::default()
    };
    match amount_mode {
        "fixed" | "fixedAmount" => {
            o.follow_fixed_usd = parse_optional_decimal(fixed_amount, "固定金额")?
        }
        "ratio" | "ratioMode" => {
            o.follow_ratio_pct = parse_optional_decimal(copy_ratio, "跟单比例")?
        }
        _ => {}
    }
    Ok(o)
}

fn parse_optional_decimal(value: &str, label: &str) -> Result<Option<Decimal>, ApiError> {
    let raw = value.trim();
    if raw.is_empty() || raw == "-" {
        return Ok(None);
    }
    let d =
        Decimal::from_str(raw).map_err(|_| ApiError::bad_request(format!("{label}必须是数字")))?;
    if d < Decimal::ZERO {
        return Err(ApiError::bad_request(format!("{label}不能小于 0")));
    }
    Ok(Some(d))
}

fn parse_optional_u32(value: Option<&str>, label: &str) -> Result<Option<u32>, ApiError> {
    let Some(raw) = value.map(str::trim).filter(|v| !v.is_empty() && *v != "-") else {
        return Ok(None);
    };
    let parsed = raw
        .parse::<u32>()
        .map_err(|_| ApiError::bad_request(format!("{label}必须是整数")))?;
    if parsed == 0 {
        return Err(ApiError::bad_request(format!("{label}必须大于 0")));
    }
    Ok(Some(parsed))
}

fn parse_optional_usize(value: Option<&str>, label: &str) -> Result<Option<usize>, ApiError> {
    Ok(parse_optional_u32(value, label)?.map(|v| v as usize))
}

fn overrides_from_config_value(value: &Value) -> Result<RuntimeOverrides, ApiError> {
    overrides_from_fields(
        value
            .get("amountMode")
            .and_then(Value::as_str)
            .unwrap_or("ratio"),
        value
            .get("fixedAmount")
            .and_then(Value::as_str)
            .unwrap_or(""),
        value.get("copyRatio").and_then(Value::as_str).unwrap_or(""),
        value
            .get("maxSlippagePct")
            .and_then(Value::as_str)
            .unwrap_or(""),
    )
}

/// 将配置中心的“系统参数配置”转成 runtime 参数。
fn system_overrides_from_config_value(value: &Value) -> Result<RuntimeOverrides, ApiError> {
    Ok(RuntimeOverrides {
        price_buffer: parse_optional_decimal(
            value
                .get("priceBuffer")
                .and_then(Value::as_str)
                .unwrap_or(""),
            "价格缓冲",
        )?,
        max_copy_price: parse_optional_decimal(
            value
                .get("maxCopyPrice")
                .and_then(Value::as_str)
                .unwrap_or(""),
            "最大跟单价格",
        )?,
        fee_rate_bps: parse_optional_u32(
            value.get("feeRateBps").and_then(Value::as_str),
            "手续费率",
        )?,
        follow_workers: parse_optional_usize(
            value.get("followWorkers").and_then(Value::as_str),
            "并发 worker 数",
        )?,
        ping_secs: parse_optional_u32(value.get("pingSecs").and_then(Value::as_str), "心跳间隔")?
            .map(u64::from),
        ..Default::default()
    })
}

/// 将“普通配置”页面/TG Bot 保存的 JSON 转成跟单 runtime 参数。
pub(crate) fn overrides_from_simple_config_value(
    value: &Value,
) -> Result<RuntimeOverrides, ApiError> {
    let amount_mode = value
        .get("amountMode")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| {
            let ratio_mode = value
                .get("ratioMode")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            if ratio_mode { "ratio" } else { "fixed" }.to_owned()
        });
    let fixed_amount = value
        .get("fixedAmount")
        .or_else(|| value.get("minBuyAmount"))
        .or_else(|| value.get("minOrderAmount"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let copy_ratio = value.get("copyRatio").and_then(Value::as_str).unwrap_or("");
    let slippage_pct = value
        .get("slippagePct")
        .or_else(|| value.get("maxSlippagePct"))
        .and_then(Value::as_str)
        .unwrap_or("");

    overrides_from_fields(&amount_mode, fixed_amount, copy_ratio, slippage_pct)
}

fn overrides_from_named_config(config: &NamedConfig) -> Result<RuntimeOverrides, ApiError> {
    match config.config_type.as_str() {
        "pro" => overrides_from_config_value(&config.config_json),
        "system" => system_overrides_from_config_value(&config.config_json),
        _ => overrides_from_simple_config_value(&config.config_json),
    }
}

fn merge_json_object(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                if value.is_null() {
                    continue;
                }
                match (base_map.get_mut(key), value) {
                    (Some(base_value @ Value::Object(_)), Value::Object(_)) => {
                        merge_json_object(base_value, value);
                    }
                    _ => {
                        base_map.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (base_value, patch_value) => {
            *base_value = patch_value.clone();
        }
    }
}

struct EffectiveRuntimeConfig {
    system: RuntimeOverrides,
    scoped: Option<RuntimeOverrides>,
}

impl EffectiveRuntimeConfig {
    fn apply_to(&self, config: &mut Config) {
        self.system.apply_system(config);
        if let Some(scoped) = &self.scoped {
            scoped.apply(config);
        }
    }
}

/// 读取配置中心的有效配置：系统参数 -> 用户默认配置 -> 特定地址配置。
async fn effective_runtime_config(
    user_id: u64,
    target_user: &str,
) -> Result<EffectiveRuntimeConfig, ApiError> {
    let system = db::load_scoped_named_config(user_id, "system", None, Some("system"))
        .await
        .map_err(ApiError::internal)?
        .map(|config| overrides_from_named_config(&config))
        .transpose()?
        .unwrap_or_default();

    let default_config = db::load_scoped_named_config(user_id, "user_default", None, None)
        .await
        .map_err(ApiError::internal)?;
    let default_config = if default_config.is_none() {
        db::load_simple_config(&format!("{user_id}_default"))
            .await
            .map_err(ApiError::internal)?
            .map(|config_json| NamedConfig {
                id: 0,
                user_id,
                name: "默认普通配置".to_owned(),
                config_type: "simple".to_owned(),
                scope: "user_default".to_owned(),
                target_user: None,
                config_json,
                created_at: String::new(),
                updated_at: String::new(),
            })
    } else {
        default_config
    };
    let address_config = db::load_scoped_named_config(user_id, "address", Some(target_user), None)
        .await
        .map_err(ApiError::internal)?;

    let scoped = match (default_config, address_config) {
        (Some(default_config), Some(address_config)) => {
            let mut merged = default_config.config_json.clone();
            merge_json_object(&mut merged, &address_config.config_json);
            let config_type = if address_config.config_type.trim().is_empty() {
                default_config.config_type
            } else {
                address_config.config_type.clone()
            };
            let merged_config = NamedConfig {
                config_json: merged,
                config_type,
                ..address_config
            };
            Some(overrides_from_named_config(&merged_config)?)
        }
        (Some(default_config), None) => Some(overrides_from_named_config(&default_config)?),
        (None, Some(address_config)) => Some(overrides_from_named_config(&address_config)?),
        (None, None) => None,
    };

    Ok(EffectiveRuntimeConfig { system, scoped })
}

fn overrides_from_task(task: &db::FollowTaskRecord) -> Result<RuntimeOverrides, ApiError> {
    overrides_from_fields(
        &task.amount_mode,
        &task.fixed_amount,
        &task.copy_ratio,
        &task.slippage_pct,
    )
}

fn overrides_from_wallet_follow(p: &WalletFollowRequest) -> Result<RuntimeOverrides, ApiError> {
    overrides_from_fields(
        &p.amount_mode,
        &p.fixed_amount,
        &p.copy_ratio,
        &p.slippage_pct,
    )
}

fn task_runtime_key(task_id: &str) -> String {
    format!("follow-task:{task_id}")
}

fn task_draft_from_payload(
    tid: String,
    p: FollowTaskPayload,
    existing_status: Option<String>,
) -> Result<db::FollowTaskDraft, ApiError> {
    let target_user = p.target_user.trim().to_owned();
    if target_user.is_empty() {
        return Err(ApiError::bad_request("请输入目标钱包地址"));
    }
    parse_target_address(&target_user)?;
    let task_type = match p.task_type.as_deref().map(str::trim).unwrap_or("normal") {
        "pro" | "PRO" => "pro",
        _ => "normal",
    }
    .to_owned();
    let amount_mode = match p.amount_mode.trim() {
        "fixed" | "fixedAmount" => "fixed",
        _ => "ratio",
    }
    .to_owned();
    let fixed_amount = p
        .fixed_amount
        .unwrap_or_else(|| "10".to_owned())
        .trim()
        .to_owned();
    let copy_ratio = p
        .copy_ratio
        .unwrap_or_else(|| "50".to_owned())
        .trim()
        .to_owned();
    let slippage_pct = p
        .slippage_pct
        .unwrap_or_else(|| "10".to_owned())
        .trim()
        .to_owned();
    overrides_from_fields(&amount_mode, &fixed_amount, &copy_ratio, &slippage_pct)?;
    let name = p
        .name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("{} 任务", if task_type == "pro" { "PRO" } else { "普通" }));
    let config_json = json!({"name":name.clone(),"taskType":task_type.clone(),"targetUser":target_user.clone(),
        "amountMode":amount_mode.clone(),"fixedAmount":fixed_amount.clone(),"copyRatio":copy_ratio.clone(),
        "slippagePct":slippage_pct.clone(),"config":p.config.clone().unwrap_or_default()});
    Ok(db::FollowTaskDraft {
        task_id: tid,
        name,
        task_type,
        target_user,
        amount_mode,
        fixed_amount,
        copy_ratio,
        slippage_pct,
        wallet_id: p.wallet_id.filter(|s| !s.trim().is_empty()),
        config_json,
        status: existing_status.unwrap_or_else(|| "stopped".to_owned()),
    })
}

async fn task_response(
    user_id: u64,
    tid: &str,
) -> Result<Json<FollowTaskMutationResponse>, ApiError> {
    let task = db::follow_task_by_id(user_id, tid)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::internal(anyhow!("任务保存后读取失败")))?;
    Ok(Json(FollowTaskMutationResponse { task }))
}

fn format_trade_feed(trade: db::FollowTradeRecord) -> String {
    let status = match trade.status.as_str() {
        "success" => "下单成功",
        "failed" => "下单失败",
        "skipped" => "已跳过",
        o => o,
    };
    let side = trade.side.unwrap_or_else(|| "-".to_owned());
    let price = trade.follow_price.unwrap_or_else(|| "-".to_owned());
    let size = trade.follow_size.unwrap_or_else(|| "-".to_owned());
    let target = short_address(&trade.target_user);
    let detail = trade
        .reason
        .or(trade.error_msg)
        .unwrap_or_else(|| format!("{side} {size} @ {price}"));
    format!("{target} {status}: {detail}")
}

// ───── 启动跟单核心 ─────

async fn start_follow_for_target(
    state: AppState,
    target_user: String,
    user_id: u64,
) -> Result<StartFollowResponse, ApiError> {
    start_follow_for_target_with_overrides(
        state,
        target_user,
        RuntimeOverrides::default(),
        None,
        user_id,
    )
    .await
}

pub(crate) async fn start_follow_for_target_with_overrides(
    state: AppState,
    target_user: String,
    overrides: RuntimeOverrides,
    wallet: Option<StoredWallet>,
    user_id: u64,
) -> Result<StartFollowResponse, ApiError> {
    start_follow_for_target_with_runtime_key(state, None, target_user, overrides, wallet, user_id)
        .await
}

async fn start_follow_for_target_with_runtime_key(
    state: AppState,
    runtime_key: Option<String>,
    target_user: String,
    overrides: RuntimeOverrides,
    wallet: Option<StoredWallet>,
    user_id: u64,
) -> Result<StartFollowResponse, ApiError> {
    let target_user = parse_target_address(&target_user)?;
    let mut config = Config::from_env_for_target(target_user).map_err(ApiError::internal)?;
    let target_text = target_user.to_string();
    effective_runtime_config(user_id, &target_text)
        .await?
        .apply_to(&mut config);
    if overrides.has_execution_fields() {
        overrides.apply(&mut config);
    } else {
        overrides.apply_system(&mut config);
    }
    let wallet = match wallet {
        Some(wallet) => wallet,
        None => default_signing_wallet(user_id).await?,
    };
    config.execution_wallet_id = Some(wallet.id.clone());
    config.execution_owner_address = Some(wallet.owner_address.clone());
    config.execution_polymarket_wallet = wallet.polymarket_wallet.clone();
    let prepared = prepare_follow_for_wallet(config, &wallet)
        .await
        .map_err(ApiError::internal)?;
    start_prepared_follow(state, prepared, runtime_key, user_id).await
}

async fn default_signing_wallet(user_id: u64) -> Result<StoredWallet, ApiError> {
    db::list_wallets(user_id)
        .await
        .map_err(ApiError::internal)?
        .into_iter()
        .find(|wallet| wallet.private_key.is_some())
        .ok_or_else(|| ApiError::bad_request("请先在钱包页创建或导入带私钥的钱包，再启动跟单"))
}

async fn task_wallet_or_default(
    user_id: u64,
    wallet_id: Option<&str>,
) -> Result<StoredWallet, ApiError> {
    if let Some(wid) = wallet_id.map(str::trim).filter(|v| !v.is_empty()) {
        let wallet = db::wallet_by_id(user_id, wid)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| ApiError::bad_request("任务绑定的钱包不存在或已删除"))?;
        if wallet.private_key.is_none() {
            return Err(ApiError::bad_request("任务绑定的钱包没有私钥，不能用于真实跟单"));
        }
        return Ok(wallet);
    }

    default_signing_wallet(user_id).await
}

async fn start_prepared_follow<S>(
    state: AppState,
    prepared: PreparedFollow<S>,
    runtime_key: Option<String>,
    user_id: u64,
) -> Result<StartFollowResponse, ApiError>
where
    S: Signer + Clone + Send + Sync + 'static,
{
    log_follow_start(
        &prepared.config,
        prepared.signature_type,
        prepared.funder,
        prepared.client_setup_latency_ms,
    );
    let target_user = prepared.config.target_user.to_string();
    let started_at_local = now_local();
    let run_config = prepared.config;
    let handle = tokio::spawn(async move {
        if let Err(err) =
            follow::run_forever(run_config, prepared.client, prepared.signer, user_id).await
        {
            eprintln!(
                "{}",
                json!({"type":"follow_runtime_exit","error":err.to_string(),"local_time":now_local()})
            );
        }
    });
    let (task_id, replaced) = state.replace_running(
        runtime_key,
        target_user.clone(),
        started_at_local.clone(),
        handle,
        user_id,
    );
    Ok(StartFollowResponse {
        ok: true,
        running: true,
        replaced,
        target_user,
        started_at_local,
        task_id,
    })
}

// ───── HTTP Handlers ─────

pub async fn health(State(state): State<AppState>) -> Json<FollowStatusResponse> {
    Json(state.snapshot(0)) // dummy user id for health
}
pub async fn follow_status(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Json<FollowStatusResponse> {
    Json(state.snapshot(user.id))
}

pub async fn start_follow(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Json(p): Json<StartFollowRequest>,
) -> Result<Json<StartFollowResponse>, ApiError> {
    start_follow_for_target(state, p.target_user, user.id)
        .await
        .map(Json)
}

pub async fn stop_follow(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Json<StopFollowResponse> {
    Json(StopFollowResponse {
        ok: true,
        stopped: state.stop_running(user.id),
    })
}

pub async fn get_simple_config(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Result<Json<SimpleConfigResponse>, ApiError> {
    let key = format!("{}_default", user.id);
    let config = db::load_scoped_named_config(user.id, "user_default", None, Some("simple"))
        .await
        .map_err(ApiError::internal)?
        .map(|config| config.config_json)
        .or(db::load_simple_config(&key)
            .await
            .map_err(ApiError::internal)?);
    Ok(Json(SimpleConfigResponse {
        config,
        follow: state.snapshot(user.id),
    }))
}

pub async fn save_simple_config(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Json(config): Json<Value>,
) -> Result<Json<SimpleConfigResponse>, ApiError> {
    let tu = target_from_config_value(&config).unwrap_or_default();
    if !tu.is_empty() {
        parse_target_address(&tu)?;
    }
    let key = format!("{}_default", user.id);
    db::save_simple_config(&key, non_empty_str(&tu), &config, "saved")
        .await
        .map_err(ApiError::internal)?;
    db::save_named_config(
        user.id,
        None,
        "默认普通配置",
        "simple",
        &config,
        "user_default",
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(SimpleConfigResponse {
        config: Some(config),
        follow: state.snapshot(user.id),
    }))
}

/// 保存普通配置并立即按该配置启动真实跟单。
pub async fn start_simple_config(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Json(config): Json<Value>,
) -> Result<Json<StartFollowResponse>, ApiError> {
    let tu = target_from_config_value(&config)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request("请输入要跟单的钱包地址"))?;
    parse_target_address(&tu)?;
    let overrides = overrides_from_simple_config_value(&config)?;
    let key = format!("{}_default", user.id);
    db::save_simple_config(&key, Some(tu.as_str()), &config, "running")
        .await
        .map_err(ApiError::internal)?;
    db::save_named_config(
        user.id,
        None,
        "默认普通配置",
        "simple",
        &config,
        "user_default",
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    start_follow_for_target_with_overrides(state, tu, overrides, None, user.id)
        .await
        .map(Json)
}

pub async fn get_pro_config(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Result<Json<ProConfigResponse>, ApiError> {
    let key = format!("{}_default", user.id);
    let config = db::load_scoped_named_config(user.id, "user_default", None, Some("pro"))
        .await
        .map_err(ApiError::internal)?
        .map(|config| config.config_json)
        .or(db::load_pro_config(&key)
            .await
            .map_err(ApiError::internal)?);
    Ok(Json(ProConfigResponse {
        config,
        follow: state.snapshot(user.id),
    }))
}

pub async fn save_pro_config(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Json(p): Json<Value>,
) -> Result<Json<ProConfigResponse>, ApiError> {
    let tu = target_from_config_value(&p).unwrap_or_default();
    if !tu.is_empty() {
        parse_target_address(&tu)?;
    }
    let key = format!("{}_default", user.id);
    db::save_pro_config(&key, non_empty_str(&tu), &p, "saved")
        .await
        .map_err(ApiError::internal)?;
    db::save_named_config(
        user.id,
        None,
        "默认 PRO 配置",
        "pro",
        &p,
        "user_default",
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(ProConfigResponse {
        config: Some(p),
        follow: state.snapshot(user.id),
    }))
}

pub async fn start_pro_config(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Json(p): Json<Value>,
) -> Result<Json<StartFollowResponse>, ApiError> {
    let tu = target_from_config_value(&p)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request("请输入 PRO 目标钱包地址"))?;
    parse_target_address(&tu)?;
    let overrides = overrides_from_config_value(&p)?;
    let key = format!("{}_default", user.id);
    db::save_pro_config(&key, Some(tu.as_str()), &p, "running")
        .await
        .map_err(ApiError::internal)?;
    db::save_named_config(
        user.id,
        None,
        "默认 PRO 配置",
        "pro",
        &p,
        "user_default",
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    start_follow_for_target_with_overrides(state, tu, overrides, None, user.id)
        .await
        .map(Json)
}

pub async fn dashboard(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Result<Json<market_data::DashboardResponse>, ApiError> {
    let wallets = db::list_wallets(user.id)
        .await
        .map_err(ApiError::internal)?;
    let (mut p_usd_total, mut usdc_total, mut position_total) = (0.0, 0.0, 0.0);
    let mut positions = Vec::new();
    for w in wallets.iter() {
        let da = w
            .polymarket_wallet
            .as_deref()
            .unwrap_or(w.owner_address.as_str());
        let p = query_wallet_cash_balance(w, da)
            .await
            .unwrap_or_else(|_| "0.00".to_owned());
        let u = query_erc20_balance(da, crate::DEFAULT_USDC)
            .await
            .unwrap_or_else(|_| "0.00".to_owned());
        let wp = market_data::positions(da).await.unwrap_or_else(|e| {
            eprintln!("Error fetching positions for {da}: {e}");
            Vec::new()
        });
        p_usd_total += p.parse::<f64>().unwrap_or_default();
        usdc_total += u.parse::<f64>().unwrap_or_default();
        position_total += wp
            .iter()
            .map(|i| i.value.parse::<f64>().unwrap_or_default())
            .sum::<f64>();
        positions.extend(wp);
    }
    positions.truncate(8);
    let snapshot = state.snapshot(user.id);
    let mut feed = db::list_follow_trades(user.id, 5)
        .await
        .map(|items| items.into_iter().map(format_trade_feed).collect::<Vec<_>>())
        .unwrap_or_default();
    if feed.is_empty() {
        feed = if let Some(target) = &snapshot.target_user {
            vec![format!("正在跟单 {target}")]
        } else {
            vec!["当前没有运行中的跟单任务".to_owned()]
        };
    }
    let history_pnl = if let Some(first_wallet) = wallets.first() {
        let da = first_wallet
            .polymarket_wallet
            .as_deref()
            .unwrap_or(first_wallet.owner_address.as_str());
        calculate_history_pnl(da, user.id).await.ok()
    } else {
        None
    };

    Ok(Json(market_data::DashboardResponse {
        total_value: format!("{:.2}", p_usd_total + usdc_total + position_total),
        p_usd_balance: format!("{p_usd_total:.2}"),
        usdc_balance: format!("{usdc_total:.2}"),
        wallet_count: wallets.len(),
        active_follow: snapshot.running,
        running_target: snapshot.target_user,
        positions,
        feed,
        history_pnl,
    }))
}

/// 返回当前登录用户的个人主页数据，包含用户信息、资产概览、最近跟单和收藏地址。
pub async fn profile_me(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Result<Json<ProfileResponse>, ApiError> {
    let auth_user = db::auth_user_by_id(user.id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::unauthorized("用户不存在"))?;
    let wallets = db::list_wallets(user.id)
        .await
        .map_err(ApiError::internal)?;
    let saved_addresses = db::list_saved_addresses(user.id)
        .await
        .map_err(ApiError::internal)?;
    let recent_trades = db::list_follow_trades(user.id, 20)
        .await
        .map_err(ApiError::internal)?;
    let follow_state = state.snapshot(user.id);

    let (mut total_cash, mut total_positions) = (0.0_f64, 0.0_f64);
    for wallet in &wallets {
        let wallet_address = wallet
            .polymarket_wallet
            .as_deref()
            .unwrap_or(wallet.owner_address.as_str());
        total_cash += query_wallet_cash_balance(wallet, wallet_address)
            .await
            .unwrap_or_else(|_| "0.00".to_owned())
            .parse::<f64>()
            .unwrap_or_default();
        total_positions += market_data::positions(wallet_address)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|item| item.value.parse::<f64>().unwrap_or_default())
            .sum::<f64>();
    }

    Ok(Json(ProfileResponse {
        user: json!({
            "id": auth_user.id,
            "displayName": auth_user.display_name,
            "email": auth_user.email,
            "telegramUsername": auth_user.telegram_username,
            "avatarUrl": auth_user.photo_url,
            "referralCode": auth_user.referral_code,
            "createdAt": auth_user.created_at,
            "lastLoginAt": auth_user.last_login_at,
        }),
        stats: json!({
            "walletCount": wallets.len(),
            "savedAddressCount": saved_addresses.len(),
            "tradeCount": recent_trades.len(),
            "runningFollow": follow_state.running,
            "runningTarget": follow_state.target_user,
            "cashBalance": format!("{total_cash:.2}"),
            "positionValue": format!("{total_positions:.2}"),
            "portfolioValue": format!("{:.2}", total_cash + total_positions),
        }),
        recent_trades,
        saved_addresses,
    }))
}

#[derive(Default)]
struct TokenStats {
    buy_size: f64,
    buy_cost: f64,
    sell_size: f64,
    sell_value: f64,
    fees: f64,
}

async fn calculate_history_pnl(
    wallet_address: &str,
    user_id: u64,
) -> Result<market_data::HistoryPnlResponse, ApiError> {
    let trades = db::list_follow_trades(user_id, 10000)
        .await
        .map_err(ApiError::internal)?;

    let activities = market_data::activity(wallet_address)
        .await
        .unwrap_or_default();
    let positions = market_data::positions(wallet_address)
        .await
        .unwrap_or_default();

    let mut realized_pnl = 0.0;
    let mut unrealized_pnl = 0.0;
    let mut settlement_pnl = 0.0;
    let mut total_fees = 0.0;
    let mut total_volume = 0.0;
    let mut token_results = std::collections::HashMap::new();

    let mut tokens: std::collections::HashMap<String, TokenStats> =
        std::collections::HashMap::new();

    for t in trades {
        if t.status != "success" {
            continue;
        }
        if let Some(os) = t.order_status.as_deref() {
            if os != "Matched" && !os.is_empty() {
                continue;
            }
        }

        let token_id = t.token_id.unwrap_or_default();
        if token_id.is_empty() {
            continue;
        }
        let stats = tokens.entry(token_id).or_insert_with(TokenStats::default);

        let size = t
            .follow_size
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let usdc = t
            .trade_value_usdc
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let fee = t
            .fee_usdc
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);

        total_fees += fee;
        total_volume += usdc;

        if t.side.as_deref() == Some("BUY") {
            stats.buy_size += size;
            stats.buy_cost += usdc;
            stats.fees += fee;
        } else if t.side.as_deref() == Some("SELL") {
            stats.sell_size += size;
            stats.sell_value += usdc;
            stats.fees += fee;
        }
    }

    for (token_id, stats) in tokens {
        let mut remaining_size = stats.buy_size;
        let mut remaining_cost = stats.buy_cost;
        let mut cost_for_sold_total = 0.0;

        if stats.sell_size > 0.0 && stats.buy_size > 0.0 {
            let realized_ratio = (stats.sell_size / stats.buy_size).min(1.0);
            let cost_for_sold = stats.buy_cost * realized_ratio;
            cost_for_sold_total = cost_for_sold;
            let pnl = stats.sell_value - cost_for_sold;
            realized_pnl += pnl;

            remaining_size -= stats.sell_size;
            remaining_cost -= cost_for_sold;
        } else if stats.sell_size > 0.0 && stats.buy_size == 0.0 {
            realized_pnl += stats.sell_value;
        }

        let text: String;
        let partially_sold = stats.sell_size > 0.0 && remaining_size > 0.000001;
        let mut settled = false;
        let mut settlement_val = 0.0;

        if remaining_size > 0.000001 {
            for act in &activities {
                if act.asset == token_id {
                    let act_type = act.activity_type.to_uppercase();
                    if act_type == "REDEEM" {
                        settlement_val = act.usdc_size;
                        settlement_pnl += settlement_val - remaining_cost;
                        settled = true;
                        break;
                    } else if act_type == "LOSS" {
                        settlement_pnl += 0.0 - remaining_cost;
                        settled = true;
                        break;
                    }
                }
            }

            if !settled {
                let mut found_pos = false;
                for pos in &positions {
                    // Match outcome as token_id, fallback to market or condition_id
                    if pos.outcome == token_id
                        || pos.market == token_id
                        || pos.condition_id.as_deref() == Some(&token_id)
                    {
                        let current_price = pos.current_price.parse::<f64>().unwrap_or(0.0);
                        let unrealized = current_price * remaining_size - remaining_cost;
                        unrealized_pnl += unrealized;
                        found_pos = true;
                        break;
                    }
                }

                // 如果既没有 Redeem/Loss 记录，又不在当前持仓里，说明它是已经结算的 Loss（输光归零，被系统移除）
                if !found_pos {
                    settled = true;
                    settlement_val = 0.0;
                    settlement_pnl += 0.0 - remaining_cost;
                }
            }
        }

        // Generate Result Text
        if remaining_size <= 0.000001 {
            if stats.buy_size > 0.0 {
                let pnl = stats.sell_value - stats.buy_cost;
                text = format!("已卖出 {:+.4}", pnl);
            } else {
                text = "已卖出".to_owned();
            }
        } else {
            if settled {
                if settlement_val > 0.0 {
                    let pnl = settlement_val - remaining_cost;
                    if partially_sold {
                        let total_token_pnl = (stats.sell_value - cost_for_sold_total) + pnl;
                        text = format!("部分卖出 / 已结算：赢 {:+.4}", total_token_pnl);
                    } else {
                        text = format!("已结算：赢 {:+.4}", pnl);
                    }
                } else {
                    if partially_sold {
                        let total_token_pnl =
                            (stats.sell_value - cost_for_sold_total) - remaining_cost;
                        text = format!("部分卖出 / 已结算：输 {:+.4}", total_token_pnl);
                    } else {
                        text = "已结算：输".to_owned();
                    }
                }
            } else {
                if partially_sold {
                    text = "部分卖出 / 持仓中".to_owned();
                } else {
                    text = "持仓中".to_owned();
                }
            }
        }
        token_results.insert(token_id.clone(), text);
    }

    // Deduct fees from realized pnl (user's logic: realized_pnl = sell_value - buy_cost - fees)
    realized_pnl -= total_fees;

    let total_pnl = realized_pnl + settlement_pnl + unrealized_pnl;

    Ok(market_data::HistoryPnlResponse {
        total_pnl: format!("{total_pnl:+.4} USDC"),
        realized_pnl: format!("{realized_pnl:+.4} USDC"),
        settlement_pnl: format!("{settlement_pnl:+.4} USDC"),
        unrealized_pnl: format!("{unrealized_pnl:+.4} USDC"),
        total_fees: format!("{total_fees:.4} USDC"),
        total_volume: format!("{total_volume:.4} USDC"),
        token_results,
    })
}

pub async fn positions(
    user: crate::auth::CurrentUser,
) -> Result<Json<PositionsResponse>, ApiError> {
    let wallets = db::list_wallets(user.id)
        .await
        .map_err(ApiError::internal)?;
    let mut positions = Vec::new();
    for w in wallets.iter() {
        let da = w
            .polymarket_wallet
            .as_deref()
            .unwrap_or(w.owner_address.as_str());
        positions.extend(market_data::positions(da).await.unwrap_or_else(|e| {
            eprintln!("Error fetching positions for {da}: {e}");
            Vec::new()
        }));
    }
    Ok(Json(PositionsResponse { positions }))
}

pub async fn smart_money_leaderboard(
    Query(q): Query<SmartMoneyQuery>,
) -> Result<Json<Value>, ApiError> {
    let category = normalize_leaderboard_param(q.category.as_deref(), "OVERALL");
    let time_period = normalize_leaderboard_param(q.time_period.as_deref(), "DAY");
    let order_by = normalize_leaderboard_param(q.order_by.as_deref(), "PNL");
    let limit = q.limit.unwrap_or(50).clamp(10, 100);
    let cache_key = format!("{category}:{time_period}:{order_by}:{limit}");
    let cache = SMART_MONEY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    if let Some(value) = cache
        .lock()
        .ok()
        .and_then(|cache| cache.get(&cache_key).cloned())
        .filter(|(stored_at, _)| stored_at.elapsed() < SMART_MONEY_CACHE_TTL)
        .map(|(_, value)| value)
    {
        return Ok(Json(value));
    }

    let value = reqwest::Client::new()
        .get(SMART_MONEY_API)
        .query(&[
            ("category", category.as_str()),
            ("timePeriod", time_period.as_str()),
            ("orderBy", order_by.as_str()),
            ("limit", &limit.to_string()),
        ])
        .send()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?
        .error_for_status()
        .map_err(|e| ApiError::internal(anyhow!(e)))?
        .json::<Value>()
        .await
        .map_err(|e| ApiError::internal(anyhow!(e)))?;

    if let Ok(mut cache) = cache.lock() {
        cache.insert(cache_key, (Instant::now(), value.clone()));
        cache.retain(|_, (stored_at, _)| stored_at.elapsed() < Duration::from_secs(300));
    }

    Ok(Json(value))
}

fn normalize_leaderboard_param(value: Option<&str>, fallback: &str) -> String {
    value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| {
            v.chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>()
                .to_ascii_uppercase()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

/// 返回收藏地址列表。
pub async fn list_saved_addresses(
    user: crate::auth::CurrentUser,
) -> Result<Json<SavedAddressListResponse>, ApiError> {
    let items = db::list_saved_addresses(user.id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(SavedAddressListResponse { items }))
}

/// 新增一条收藏地址；同地址会做 upsert，便于从聪明钱页直接重复点击收藏。
pub async fn save_saved_address(
    user: crate::auth::CurrentUser,
    Json(payload): Json<SaveAddressRequest>,
) -> Result<Json<Value>, ApiError> {
    let address = payload.address.trim();
    if address.is_empty() {
        return Err(ApiError::bad_request("请输入要收藏的钱包地址"));
    }
    parse_target_address(address)?;
    let label = payload
        .label
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(address);
    let id = db::save_saved_address(
        user.id,
        address,
        label,
        payload.notes.as_deref().map(str::trim).filter(|v| !v.is_empty()),
        payload
            .source
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

/// 软删除收藏地址。
pub async fn delete_saved_address(
    user: crate::auth::CurrentUser,
    Path(id): Path<u64>,
) -> Result<Json<Value>, ApiError> {
    let ok = db::delete_saved_address(user.id, id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({ "ok": ok })))
}

pub async fn follow_trades(
    user: crate::auth::CurrentUser,
) -> Result<Json<FollowTradesResponse>, ApiError> {
    let trades = db::list_follow_trades(user.id, 100)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(FollowTradesResponse { trades }))
}

pub async fn list_follow_tasks(
    user: crate::auth::CurrentUser,
) -> Result<Json<FollowTaskListResponse>, ApiError> {
    Ok(Json(FollowTaskListResponse {
        tasks: db::list_follow_tasks(user.id)
            .await
            .map_err(ApiError::internal)?,
    }))
}

pub async fn create_follow_task(
    user: crate::auth::CurrentUser,
    Json(p): Json<FollowTaskPayload>,
) -> Result<Json<FollowTaskMutationResponse>, ApiError> {
    let task = task_draft_from_payload(task_id(), p, None)?;
    db::insert_follow_task(user.id, &task)
        .await
        .map_err(ApiError::internal)?;
    task_response(user.id, &task.task_id).await
}

pub async fn update_follow_task(
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
    Json(p): Json<FollowTaskPayload>,
) -> Result<Json<FollowTaskMutationResponse>, ApiError> {
    let existing = db::follow_task_by_id(user.id, &id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("任务不存在或已删除"))?;
    let task = task_draft_from_payload(id.clone(), p, Some(existing.status))?;
    if !db::update_follow_task(user.id, &id, &task)
        .await
        .map_err(ApiError::internal)?
    {
        return Err(ApiError::bad_request("任务不存在或已删除"));
    }
    task_response(user.id, &id).await
}

pub async fn delete_follow_task(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
) -> Result<Json<DeleteWalletResponse>, ApiError> {
    state.stop_running_key(&task_runtime_key(&id));
    Ok(Json(DeleteWalletResponse {
        ok: db::delete_follow_task(user.id, &id)
            .await
            .map_err(ApiError::internal)?,
    }))
}

pub async fn copy_follow_task(
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
) -> Result<Json<FollowTaskMutationResponse>, ApiError> {
    let s = db::follow_task_by_id(user.id, &id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("任务不存在或已删除"))?;
    let new_id = task_id();
    let draft = db::FollowTaskDraft {
        task_id: new_id.clone(),
        name: format!("{} 副本", s.name),
        task_type: s.task_type,
        target_user: s.target_user,
        amount_mode: s.amount_mode,
        fixed_amount: s.fixed_amount,
        copy_ratio: s.copy_ratio,
        slippage_pct: s.slippage_pct,
        wallet_id: s.wallet_id,
        config_json: s.config_json,
        status: "stopped".to_owned(),
    };
    db::insert_follow_task(user.id, &draft)
        .await
        .map_err(ApiError::internal)?;
    task_response(user.id, &new_id).await
}

pub async fn start_follow_task(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
) -> Result<Json<FollowTaskActionResponse>, ApiError> {
    let task = db::follow_task_by_id(user.id, &id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("任务不存在或已删除"))?;
    let wallet = task_wallet_or_default(user.id, task.wallet_id.as_deref()).await?;
    let f = start_follow_for_target_with_runtime_key(
        state.clone(),
        Some(task_runtime_key(&id)),
        task.target_user.clone(),
        overrides_from_task(&task)?,
        Some(wallet),
        user.id,
    )
    .await?;
    db::set_follow_task_status(
        user.id,
        &id,
        "running",
        Some(f.started_at_local.as_str()),
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(FollowTaskActionResponse {
        task: db::follow_task_by_id(user.id, &id)
            .await
            .map_err(ApiError::internal)?,
        follow: state.snapshot(user.id),
    }))
}

pub async fn stop_follow_task(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
) -> Result<Json<FollowTaskActionResponse>, ApiError> {
    state.stop_running_key(&task_runtime_key(&id));
    db::set_follow_task_status(user.id, &id, "stopped", None, Some(now_local().as_str()))
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(FollowTaskActionResponse {
        task: db::follow_task_by_id(user.id, &id)
            .await
            .map_err(ApiError::internal)?,
        follow: state.snapshot(user.id),
    }))
}

pub async fn start_all_follow_tasks(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Result<Json<FollowTaskBulkResponse>, ApiError> {
    let tasks = db::list_follow_tasks(user.id)
        .await
        .map_err(ApiError::internal)?;
    let mut affected = 0;
    for task in tasks {
        if task.status == "running" {
            continue;
        }
        let wallet = task_wallet_or_default(user.id, task.wallet_id.as_deref()).await?;
        let f = start_follow_for_target_with_runtime_key(
            state.clone(),
            Some(task_runtime_key(&task.task_id)),
            task.target_user.clone(),
            overrides_from_task(&task)?,
            Some(wallet),
            user.id,
        )
        .await?;
        db::set_follow_task_status(
            user.id,
            &task.task_id,
            "running",
            Some(f.started_at_local.as_str()),
            None,
        )
        .await
        .map_err(ApiError::internal)?;
        affected += 1;
    }
    Ok(Json(FollowTaskBulkResponse {
        ok: true,
        affected,
        follow: state.snapshot(user.id),
    }))
}

pub async fn stop_all_follow_tasks(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
) -> Result<Json<FollowTaskBulkResponse>, ApiError> {
    let stopped = state.stop_running(user.id);
    let affected = db::stop_all_follow_tasks(user.id, now_local().as_str())
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(FollowTaskBulkResponse {
        ok: stopped || affected > 0,
        affected,
        follow: state.snapshot(user.id),
    }))
}

pub async fn list_wallets(
    user: crate::auth::CurrentUser,
) -> Result<Json<WalletListResponse>, ApiError> {
    let stored = db::list_wallets(user.id)
        .await
        .map_err(ApiError::internal)?;
    let mut wallets = Vec::with_capacity(stored.len());
    for mut w in stored {
        if w.private_key.is_some() && (w.polymarket_wallet.is_none() || w.signature_type.is_none())
        {
            if w.polymarket_wallet.is_some() && w.signature_type.is_none() {
                if let Ok(st) =
                    classify_signature_type(&w.owner_address, w.polymarket_wallet.as_deref())
                {
                    let _ = db::update_wallet_polymarket_wallet(
                        user.id,
                        &w.id,
                        w.polymarket_wallet
                            .as_deref()
                            .unwrap_or(w.owner_address.as_str()),
                        st,
                        "IMPORTED_SIGNATURE_CLASSIFIED",
                    )
                    .await;
                    w.signature_type = Some(st);
                    w.deploy_state = Some("IMPORTED_SIGNATURE_CLASSIFIED".to_owned());
                }
            } else if let Ok(inferred) = infer_polymarket_wallet(&w.owner_address).await {
                let inferred_address = inferred.address.unwrap_or_else(|| w.owner_address.clone());
                let _ = db::update_wallet_polymarket_wallet(
                    user.id,
                    &w.id,
                    &inferred_address,
                    inferred.signature_type,
                    &inferred.deploy_state,
                )
                .await;
                w.polymarket_wallet = Some(inferred_address);
                w.signature_type = Some(inferred.signature_type);
                w.deploy_state = Some(inferred.deploy_state);
            }
        }
        wallets.push(wallet_response(w).await.map_err(ApiError::internal)?);
    }
    Ok(Json(WalletListResponse { wallets }))
}

pub async fn create_wallet(
    user: crate::auth::CurrentUser,
    Json(p): Json<CreateWalletRequest>,
) -> Result<Json<WalletMutationResponse>, ApiError> {
    let signer = PrivateKeySigner::random();
    let private_key = format!("0x{}", hex::encode(signer.to_bytes()));
    let owner_address = signer.address().to_string();
    let name = p
        .name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "Polymarket Wallet".to_owned());
    let deploy = p.deploy_polymarket_wallet.unwrap_or(true);
    let inferred_deposit_wallet = derive_deposit_wallet(signer.address())
        .map(|v| v.to_string())
        .ok();
    let deploy_result = if deploy {
        submit_deposit_wallet_create(&owner_address).await?
    } else {
        None
    };
    let (deploy_state, relayer_transaction_id, warning) = match deploy_result {
        Some(r) => (r.state.or_else(|| Some("STATE_SUBMITTED".to_owned())), r.transaction_id.or(r.transaction_id_legacy),
            Some("已生成真实 Polygon owner 私钥；Deposit Wallet 已提交 relayer，等待链上确认后把 deposit wallet 地址填入 POLY_FUNDER。".to_owned())),
        None => (Some("OWNER_ONLY".to_owned()), None, Some("已生成真实 Polygon owner 钱包。当前服务器未配置 RELAYER_API_KEY，尚未部署 Polymarket Deposit Wallet。".to_owned())),
    };
    let w = StoredWallet {
        id: wallet_id(),
        name,
        owner_address,
        polymarket_wallet: if deploy {
            inferred_deposit_wallet
        } else {
            None
        },
        private_key: Some(private_key.clone()),
        signature_type: Some(if deploy { 3 } else { 0 }),
        wallet_type: "owner".to_owned(),
        source: "创建".to_owned(),
        deploy_state,
        relayer_transaction_id,
        created_at_local: now_local(),
    };
    db::insert_wallet(user.id, &w)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(WalletMutationResponse {
        wallet: wallet_response(w).await.map_err(ApiError::internal)?,
        private_key: Some(private_key),
        warning,
    }))
}

pub async fn import_wallet(
    user: crate::auth::CurrentUser,
    Json(p): Json<ImportWalletRequest>,
) -> Result<Json<WalletMutationResponse>, ApiError> {
    let secret = p.secret.trim();
    if secret.is_empty() {
        return Err(ApiError::bad_request("请输入私钥或 Polymarket 钱包地址"));
    }
    let name = p
        .name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "Imported Wallet".to_owned());
    let (owner_address, private_key, wallet_type) = if is_address(secret) {
        (secret.to_owned(), None, "watch".to_owned())
    } else {
        let s = PrivateKeySigner::from_str(secret)
            .map_err(|_| ApiError::bad_request("私钥格式不正确"))?;
        (
            s.address().to_string(),
            Some(normalize_private_key(secret)?),
            "owner".to_owned(),
        )
    };
    let mut polymarket_wallet = p
        .polymarket_wallet
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| {
            if is_address(v) {
                Ok(v.to_owned())
            } else {
                Err(ApiError::bad_request("Polymarket 钱包地址不是合法 0x 地址"))
            }
        })
        .transpose()?;
    let manual_signature_type = p.signature_type.filter(|v| *v <= 3);
    let mut signature_type = if private_key.is_none() {
        manual_signature_type
    } else {
        manual_signature_type.or(polymarket_wallet
            .as_deref()
            .and_then(|wallet| classify_signature_type(&owner_address, Some(wallet)).ok())
            .or(Some(0)))
    };
    let mut warning = None;
    if private_key.is_some() {
        match infer_polymarket_wallet(&owner_address).await {
            Ok(inferred) => {
                if polymarket_wallet.is_none() {
                    polymarket_wallet = inferred.address.clone();
                }
                if p.polymarket_wallet
                    .as_deref()
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .is_none()
                    && (signature_type.is_none() || manual_signature_type.is_none())
                {
                    signature_type = Some(inferred.signature_type);
                }
                let display = polymarket_wallet
                    .as_deref()
                    .unwrap_or(owner_address.as_str());
                warning = Some(format!(
                    "已根据私钥识别 signature_type={}，使用钱包地址: {}",
                    signature_type.unwrap_or(inferred.signature_type),
                    display
                ));
            }
            Err(err) => {
                warning = Some(format!("私钥已导入，但自动推导 Polymarket 钱包失败: {err}"));
            }
        }
    }
    let w = StoredWallet {
        id: wallet_id(),
        name,
        owner_address,
        polymarket_wallet: polymarket_wallet.clone(),
        private_key,
        signature_type,
        wallet_type,
        source: "导入".to_owned(),
        deploy_state: Some(
            if let Some(st) = signature_type {
                match st {
                    0 => "IMPORTED_EOA",
                    1 => "IMPORTED_PROXY_INFERRED",
                    2 => "IMPORTED_SAFE_INFERRED",
                    3 => "IMPORTED_DEPOSIT_INFERRED",
                    _ => "IMPORTED",
                }
            } else {
                "IMPORTED"
            }
            .to_owned(),
        ),
        relayer_transaction_id: None,
        created_at_local: now_local(),
    };
    db::insert_wallet(user.id, &w)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(WalletMutationResponse {
        wallet: wallet_response(w).await.map_err(ApiError::internal)?,
        private_key: None,
        warning,
    }))
}

pub async fn delete_wallet(
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
) -> Result<Json<DeleteWalletResponse>, ApiError> {
    Ok(Json(DeleteWalletResponse {
        ok: db::delete_wallet(user.id, &id)
            .await
            .map_err(ApiError::internal)?,
    }))
}

pub async fn start_wallet_follow(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
    Json(p): Json<WalletFollowRequest>,
) -> Result<Json<StartFollowResponse>, ApiError> {
    let wallet = db::wallet_by_id(user.id, &id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("钱包不存在或已删除"))?;
    let tu = p.target_user.trim().to_owned();
    if tu.is_empty() {
        return Err(ApiError::bad_request("请输入目标钱包地址"));
    }
    parse_target_address(&tu)?;
    let pv = serde_json::to_value(&p).map_err(|e| ApiError::internal(anyhow!(e)))?;
    let started_at = now_local();
    db::save_wallet_follow_config(
        user.id,
        &id,
        tu.as_str(),
        &pv,
        "running",
        Some(started_at.as_str()),
        None,
    )
    .await
    .map_err(ApiError::internal)?;
    start_follow_for_target_with_overrides(
        state,
        tu,
        overrides_from_wallet_follow(&p)?,
        Some(wallet),
        user.id,
    )
    .await
    .map(Json)
}

pub async fn stop_wallet_follow(
    State(state): State<AppState>,
    user: crate::auth::CurrentUser,
    Path(id): Path<String>,
) -> Result<Json<StopFollowResponse>, ApiError> {
    let p = json!({"walletId": id});
    db::save_wallet_follow_config(
        user.id,
        &id,
        "",
        &p,
        "stopped",
        None,
        Some(now_local().as_str()),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(StopFollowResponse {
        ok: true,
        stopped: state.stop_running(user.id),
    }))
}
pub async fn update_wallet_name(
    user: crate::auth::CurrentUser,
    Path(wallet_id): Path<String>,
    Json(p): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let name = p["name"]
        .as_str()
        .ok_or_else(|| ApiError::bad_request("缺少 name 参数"))?;
    db::update_wallet_name(user.id, &wallet_id, name)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn export_wallet_private_key(
    user: crate::auth::CurrentUser,
    Path(wallet_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let w = db::get_wallet(user.id, &wallet_id)
        .await
        .map_err(ApiError::internal)?;
    let w = w.ok_or_else(|| ApiError::bad_request("钱包不存在"))?;

    if let Some(pk) = w.private_key {
        Ok(Json(json!({ "ok": true, "privateKey": pk })))
    } else {
        Err(ApiError::bad_request("只读钱包没有私钥"))
    }
}

pub async fn create_wallet_bridge_deposit(
    user: crate::auth::CurrentUser,
    Path(wallet_id): Path<String>,
) -> Result<Json<BridgeDepositResponse>, ApiError> {
    let wallet = db::get_wallet(user.id, &wallet_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::bad_request("钱包不存在或已删除"))?;
    create_bridge_deposit_addresses(&wallet).await.map(Json)
}

pub async fn get_bridge_supported_assets(
    _user: crate::auth::CurrentUser,
) -> Result<Json<Value>, ApiError> {
    bridge_supported_assets().await.map(Json)
}

pub async fn get_bridge_deposit_status(
    _user: crate::auth::CurrentUser,
    Path(address): Path<String>,
) -> Result<Json<Value>, ApiError> {
    bridge_deposit_status(&address).await.map(Json)
}

pub async fn list_named_configs(
    user: crate::auth::CurrentUser,
) -> Result<Json<NamedConfigListResponse>, ApiError> {
    let configs = db::list_named_configs(user.id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(NamedConfigListResponse { configs }))
}

/// 保存配置中心项；scope 区分系统参数、用户默认配置、地址专属配置和命名模板。
pub async fn save_named_config(
    user: crate::auth::CurrentUser,
    Json(p): Json<SaveNamedConfigRequest>,
) -> Result<Json<Value>, ApiError> {
    let scope = p
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("profile");
    let target_user = p
        .target_user
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if scope == "address" && target_user.is_none() {
        return Err(ApiError::bad_request("地址专属配置需要填写目标地址"));
    }
    if let Some(target_user) = target_user {
        parse_target_address(target_user)?;
    }
    let id = db::save_named_config(
        user.id,
        p.id,
        &p.name,
        &p.config_type,
        &p.config_json,
        scope,
        target_user,
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(Json(json!({ "ok": true, "id": id })))
}

pub async fn delete_named_config(
    user: crate::auth::CurrentUser,
    Path(id): Path<u64>,
) -> Result<Json<Value>, ApiError> {
    db::delete_named_config(user.id, id)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(json!({ "ok": true })))
}
