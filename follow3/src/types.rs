//! 数据类型定义模块
//!
//! 集中定义所有 HTTP 请求/响应体、内部数据结构、枚举等类型，
//! 供 API、跟单引擎、订单解析等模块共用。

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use polymarket_client_sdk_v2::auth::{Normal, state::Authenticated};
use polymarket_client_sdk_v2::clob::Client as ClobClient;
use polymarket_client_sdk_v2::clob::types::SignatureType;
use polymarket_client_sdk_v2::types::{Address, Decimal, U256};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

use tokio::task::JoinHandle;

use crate::db;
use crate::market_data;

// ───────────── 核心运行时类型 ─────────────

/// WebSocket 数据源（一个节点连接）。
#[derive(Debug, Clone)]
pub struct WsSource {
    pub ws_url: reqwest::Url,
    pub label: String,
}

impl WsSource {
    pub fn new(ws_url: reqwest::Url) -> Self {
        let label = crate::util::source_label_from_url(&ws_url);
        Self { ws_url, label }
    }
}

/// 全局运行配置。
#[derive(Debug, Clone)]
pub struct Config {
    /// 要跟单的目标钱包地址
    pub target_user: Address,
    /// WebSocket 数据源列表
    pub ws_sources: Vec<WsSource>,
    /// 交易合约 to 地址白名单
    pub to_filters: Vec<String>,
    /// 心跳间隔秒数
    pub ping_secs: u64,
    /// 跟单价格缓冲
    pub price_buffer: Decimal,
    /// 最大跟单价格上限
    pub max_copy_price: Option<Decimal>,
    /// 手续费率（基点）
    pub fee_rate_bps: u32,
    /// 并发 worker 数量
    pub follow_workers: usize,
    /// 固定 USD 金额跟单模式
    pub follow_fixed_usd: Option<Decimal>,
    /// 按比例跟单模式（百分比）
    pub follow_ratio_pct: Option<Decimal>,
    /// 滑点百分比
    pub slippage_pct: Option<Decimal>,
    /// 本次运行实际使用的应用内钱包 ID，用于下单历史审计。
    pub execution_wallet_id: Option<String>,
    /// 本次运行实际签名 owner 地址。
    pub execution_owner_address: Option<String>,
    /// 本次运行实际扣款/下单的 Polymarket 钱包地址。
    pub execution_polymarket_wallet: Option<String>,
}

/// Axum 共享状态。
#[derive(Clone, Default)]
pub struct AppState {
    pub runtime: Arc<Mutex<FollowRuntime>>,
}

/// 跟单运行时管理器，跟踪所有正在运行的跟单任务。
#[derive(Default)]
pub struct FollowRuntime {
    pub current: HashMap<String, RunningFollow>,
    pub next_task_id: u64,
}

/// 一个正在运行的跟单实例。
pub struct RunningFollow {
    pub task_id: u64,
    pub target_user: String,
    pub started_at_local: String,
    pub handle: JoinHandle<()>,
    pub user_id: u64,
}

/// 准备好的跟单上下文（含已认证客户端和签名器）。
pub struct PreparedFollow<S> {
    pub config: Config,
    pub signer: S,
    pub client: ClobClient<Authenticated<Normal>>,
    pub signature_type: SignatureType,
    pub funder: Option<Address>,
    pub client_setup_latency_ms: u64,
}

/// 运行时参数覆盖（来自 API 请求或任务配置）。
#[derive(Debug, Clone, Default)]
pub struct RuntimeOverrides {
    pub follow_fixed_usd: Option<Decimal>,
    pub follow_ratio_pct: Option<Decimal>,
    pub slippage_pct: Option<Decimal>,
    pub price_buffer: Option<Decimal>,
    pub max_copy_price: Option<Decimal>,
    pub fee_rate_bps: Option<u32>,
    pub follow_workers: Option<usize>,
    pub ping_secs: Option<u64>,
}

impl RuntimeOverrides {
    /// 把覆盖参数应用到 Config 上。
    pub fn apply(&self, config: &mut Config) {
        config.follow_fixed_usd = self.follow_fixed_usd;
        config.follow_ratio_pct = self.follow_ratio_pct;
        config.slippage_pct = self.slippage_pct;
        self.apply_system(config);
    }

    /// 只应用系统级运行参数，不碰具体跟单金额模式。
    pub fn apply_system(&self, config: &mut Config) {
        if let Some(price_buffer) = self.price_buffer {
            config.price_buffer = price_buffer;
        }
        if let Some(max_copy_price) = self.max_copy_price {
            config.max_copy_price = Some(max_copy_price);
        }
        if let Some(fee_rate_bps) = self.fee_rate_bps {
            config.fee_rate_bps = fee_rate_bps;
        }
        if let Some(follow_workers) = self.follow_workers {
            config.follow_workers = follow_workers.max(1);
        }
        if let Some(ping_secs) = self.ping_secs {
            config.ping_secs = ping_secs.max(1);
        }
    }

    /// 判断是否包含会影响下单金额/滑点的字段。
    pub fn has_execution_fields(&self) -> bool {
        self.follow_fixed_usd.is_some()
            || self.follow_ratio_pct.is_some()
            || self.slippage_pct.is_some()
    }
}

// ───────────── 跟单引擎内部类型 ─────────────

/// 从 calldata 解析出的候选订单。
#[derive(Debug, Clone)]
pub struct CandidateOrder {
    pub salt: String,
    pub token_id: String,
    pub maker_amount: U256,
    pub taker_amount: U256,
    /// 0=BUY, 1=SELL
    pub side_code: u8,
    /// 订单在 calldata 中的位置（taker_order / maker_order）
    pub order_position: Option<String>,
}

/// 经过转换后、便于跟单使用的领导者订单视图。
#[derive(Debug, Clone)]
pub struct LeaderOrder {
    pub side: polymarket_client_sdk_v2::clob::types::Side,
    pub side_text: &'static str,
    pub price: Decimal,
    pub size: Decimal,
    pub token_id: U256,
    pub token_id_text: String,
    pub salt: String,
    pub order_position: Option<String>,
}

/// 已解析并准备入队的跟单任务。
#[derive(Debug, Clone)]
pub struct FollowTask {
    pub seen_key: SeenOrderKey,
    pub source_label: String,
    pub leader: LeaderOrder,
    pub follow_price: Decimal,
    pub follow_size: Decimal,
    pub taker_fee: TakerFeeEstimate,
    pub ws_recv_at_ms: u64,
    pub enqueued_at_ms: u64,
}

/// WebSocket 消息在解析队列中的包装。
#[derive(Debug)]
pub struct ParseMessage {
    pub text: String,
    pub received_at_ms: u64,
    pub source_label: String,
}

// ───────────── 去重相关 ─────────────

/// 基于交易哈希 + 订单内容的去重键。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SeenOrderKey {
    pub tx_hash: String,
    pub salt: String,
    pub token_id: String,
    pub side_text: &'static str,
}

impl SeenOrderKey {
    /// 根据交易哈希和订单内容生成稳定的去重键。
    pub fn from_candidate(tx_hash: &str, order: &CandidateOrder) -> anyhow::Result<Self> {
        Ok(Self {
            tx_hash: tx_hash.to_string(),
            salt: order.salt.clone(),
            token_id: order.token_id.clone(),
            side_text: crate::order::side_text_from_code(order.side_code)?,
        })
    }
}

impl fmt::Display for SeenOrderKey {
    /// 把去重键拼成易读字符串，方便打日志排查。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}:{}",
            self.tx_hash, self.salt, self.token_id, self.side_text
        )
    }
}

/// 基于订单内容的近期输出去重键（防止同一笔单被重复排队）。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecentEmitKey {
    pub salt: String,
    pub order_position: Option<String>,
    pub token_id: String,
    pub side_text: &'static str,
    pub price: Decimal,
    pub size: Decimal,
}

impl RecentEmitKey {
    /// 根据 leader 订单生成最近输出去重键，避免同一笔单被重复排队。
    pub fn from_leader(leader: &LeaderOrder) -> Self {
        Self {
            salt: leader.salt.clone(),
            order_position: leader.order_position.clone(),
            token_id: leader.token_id_text.clone(),
            side_text: leader.side_text,
            price: leader.price,
            size: leader.size,
        }
    }
}

/// 去重状态容器。
#[derive(Debug, Default)]
pub struct DedupeState {
    pub seen: HashSet<SeenOrderKey>,
    pub recent_emits: HashMap<RecentEmitKey, u64>,
}

// ───────────── 手续费估算 ─────────────

/// 手续费计费单位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeeUnit {
    /// 以 shares（份额）计费
    Shares,
    /// 以 USDC 计费
    Usdc,
}

impl FeeUnit {
    /// 把手续费计费单位转成日志里的文本。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shares => "shares",
            Self::Usdc => "usdc",
        }
    }
}

/// Taker 手续费估算结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakerFeeEstimate {
    /// 成交价值（USDC）
    pub trade_value_usdc: Decimal,
    /// 手续费（USDC）
    pub fee_usdc: Decimal,
    /// 实际收取金额
    pub charged_amount: Decimal,
    /// 计费单位
    pub charged_in: FeeUnit,
}

impl TakerFeeEstimate {
    /// 计算这笔 taker fee 对成交金额的实际费率。
    pub fn effective_fee_rate(&self) -> Decimal {
        if self.trade_value_usdc.is_zero() {
            Decimal::ZERO
        } else {
            (self.fee_usdc / self.trade_value_usdc).round_dp(6)
        }
    }

    /// 计算百分比形式的实际费率，方便日志观察。
    pub fn effective_fee_rate_pct(&self) -> Decimal {
        (self.effective_fee_rate() * Decimal::new(100, 0)).round_dp(4)
    }
}

// ───────────── 去重提交结果 ─────────────

/// 待提交的 pending 处理结果。
pub enum PendingOutcome {
    /// 跳过（如价格超限）
    Skip,
    /// 入队跟单
    Queue(FollowTask),
}

/// 提交后的结果。
pub enum CommitResult {
    /// 重复订单，已忽略
    Duplicate,
    /// 已跳过
    Skipped,
    /// 成功入队
    Queued,
    /// 队列已满
    QueueFull(FollowTask),
}

// ───────────── JSON-RPC 信封 ─────────────

/// WebSocket 收到的 JSON-RPC 消息信封。
#[derive(Debug, Deserialize)]
pub struct JsonRpcEnvelope {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub params: Option<SubscriptionParams>,
    #[serde(default)]
    pub error: Option<RpcError>,
}

/// 订阅推送消息的参数体。
#[derive(Debug, Deserialize)]
pub struct SubscriptionParams {
    pub result: Value,
}

/// RPC 返回的错误信息。
#[derive(Debug, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// Pending 交易对象。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTransaction {
    pub hash: String,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub input: String,
}

// ───────────── Relayer 相关 ─────────────

/// Polymarket Relayer 提交结果。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayerSubmitResponse {
    pub transaction_id: Option<String>,
    #[serde(rename = "transactionID")]
    pub transaction_id_legacy: Option<String>,
    pub state: Option<String>,
}

// ───────────── 钱包存储 ─────────────

/// 持久化存储的钱包信息。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StoredWallet {
    pub id: String,
    pub name: String,
    pub owner_address: String,
    pub polymarket_wallet: Option<String>,
    pub private_key: Option<String>,
    pub signature_type: Option<u8>,
    pub wallet_type: String,
    pub source: String,
    pub deploy_state: Option<String>,
    pub relayer_transaction_id: Option<String>,
    pub created_at_local: String,
}

// ───────────── HTTP API 请求/响应体 ─────────────

/// 启动跟单请求体。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartFollowRequest {
    pub target_user: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct NamedConfig {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub config_type: String,
    pub scope: String,
    pub target_user: Option<String>,
    pub config_json: Value,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveNamedConfigRequest {
    pub id: Option<u64>,
    pub name: String,
    pub config_type: String,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub target_user: Option<String>,
    pub config_json: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedConfigListResponse {
    pub configs: Vec<NamedConfig>,
}

/// 简单配置响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimpleConfigResponse {
    pub config: Option<Value>,
    pub follow: FollowStatusResponse,
}

/// PRO 配置响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProConfigResponse {
    pub config: Option<Value>,
    pub follow: FollowStatusResponse,
}

/// 跟单运行状态响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowStatusResponse {
    pub running: bool,
    pub target_user: Option<String>,
    pub started_at_local: Option<String>,
    pub task_id: Option<u64>,
}

/// 启动跟单响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartFollowResponse {
    pub ok: bool,
    pub running: bool,
    pub replaced: bool,
    pub target_user: String,
    pub started_at_local: String,
    pub task_id: u64,
}

/// 停止跟单响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StopFollowResponse {
    pub ok: bool,
    pub stopped: bool,
}

/// 钱包跟单请求体。
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletFollowRequest {
    pub target_user: String,
    pub amount_mode: String,
    pub fixed_amount: String,
    pub copy_ratio: String,
    pub slippage_pct: String,
}

/// 跟单任务创建/更新请求体。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowTaskPayload {
    pub name: Option<String>,
    pub task_type: Option<String>,
    pub target_user: String,
    pub amount_mode: String,
    pub fixed_amount: Option<String>,
    pub copy_ratio: Option<String>,
    pub slippage_pct: Option<String>,
    pub wallet_id: Option<String>,
    pub config: Option<Value>,
}

/// 跟单任务列表响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowTaskListResponse {
    pub tasks: Vec<db::FollowTaskRecord>,
}

/// 跟单任务变更响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowTaskMutationResponse {
    pub task: db::FollowTaskRecord,
}

/// 跟单任务操作响应（含运行状态）。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowTaskActionResponse {
    pub task: Option<db::FollowTaskRecord>,
    pub follow: FollowStatusResponse,
}

/// 跟单任务批量操作响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowTaskBulkResponse {
    pub ok: bool,
    pub affected: u64,
    pub follow: FollowStatusResponse,
}

/// 创建钱包请求体。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWalletRequest {
    pub name: Option<String>,
    pub deploy_polymarket_wallet: Option<bool>,
}

/// 导入钱包请求体。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportWalletRequest {
    pub name: Option<String>,
    pub secret: String,
    pub polymarket_wallet: Option<String>,
    #[serde(default)]
    pub signature_type: Option<u8>,
}

/// 钱包列表响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletListResponse {
    pub wallets: Vec<WalletResponse>,
}

/// 钱包变更响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletMutationResponse {
    pub wallet: WalletResponse,
    pub private_key: Option<String>,
    pub warning: Option<String>,
}

/// Polymarket Bridge 充值地址响应。
#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BridgeDepositResponse {
    pub wallet_id: String,
    pub wallet_name: String,
    pub polymarket_wallet: String,
    pub address: BTreeMap<String, String>,
    pub note: Option<String>,
}

/// 删除操作通用响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteWalletResponse {
    pub ok: bool,
}

/// 钱包详情响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletResponse {
    pub id: String,
    pub name: String,
    pub owner_address: String,
    pub polymarket_wallet: Option<String>,
    pub display_address: String,
    pub signature_type: Option<u8>,
    pub wallet_type: String,
    pub chain: String,
    pub p_usd_balance: String,
    pub usdc_balance: String,
    pub position_value: String,
    pub balance: String,
    pub mode: String,
    pub source: String,
    pub deploy_state: Option<String>,
    pub relayer_transaction_id: Option<String>,
    pub created_at_local: String,
    pub has_private_key: bool,
}

/// 持仓列表响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionsResponse {
    pub positions: Vec<market_data::PositionItem>,
}

/// 跟单交易记录列表响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowTradesResponse {
    pub trades: Vec<db::FollowTradeRecord>,
}

/// 已收藏地址。
#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct SavedAddress {
    pub id: u64,
    pub user_id: u64,
    pub address: String,
    pub label: String,
    pub notes: Option<String>,
    pub source: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// 收藏地址列表响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedAddressListResponse {
    pub items: Vec<SavedAddress>,
}

/// 新增收藏地址请求。
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAddressRequest {
    pub address: String,
    pub label: Option<String>,
    pub notes: Option<String>,
    pub source: Option<String>,
}

/// 个人主页概览响应。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileResponse {
    pub user: Value,
    pub stats: Value,
    pub recent_trades: Vec<db::FollowTradeRecord>,
    pub saved_addresses: Vec<SavedAddress>,
}

// ───────────── API 错误处理 ─────────────

/// API 错误响应体。
#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
    pub error: String,
}

/// API 错误（含 HTTP 状态码和错误消息）。
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
}

impl ApiError {
    /// 创建 400 Bad Request 错误。
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: message.into(),
        }
    }

    /// 创建 500 Internal Server Error 错误。
    pub fn internal(error: anyhow::Error) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: error.to_string(),
        }
    }

    /// 创建 401 Unauthorized 错误。
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ApiErrorBody {
                error: self.message,
            }),
        )
            .into_response()
    }
}

// ───────────── AppState 方法 ─────────────

impl AppState {
    /// 替换或插入一个跟单运行实例，返回 (task_id, 是否替换了旧实例)。
    pub fn replace_running(
        &self,
        runtime_key: Option<String>,
        target_user: String,
        started_at_local: String,
        handle: JoinHandle<()>,
        user_id: u64,
    ) -> (u64, bool) {
        let mut runtime = self.runtime.lock().expect("follow runtime mutex poisoned");
        let key = runtime_key.unwrap_or_else(|| target_user.to_ascii_lowercase());
        let replaced = runtime.current.remove(&key).is_some_and(|running| {
            running.handle.abort();
            true
        });
        runtime.next_task_id = runtime.next_task_id.saturating_add(1);
        let task_id = runtime.next_task_id;
        runtime.current.insert(
            key,
            RunningFollow {
                task_id,
                target_user,
                started_at_local,
                handle,
                user_id,
            },
        );
        (task_id, replaced)
    }

    /// 停止所有跟单实例，返回是否确实停了至少一个。
    pub fn stop_running(&self, user_id: u64) -> bool {
        let mut runtime = self.runtime.lock().expect("follow runtime mutex poisoned");
        let mut stopped = false;
        let keys: Vec<_> = runtime
            .current
            .iter()
            .filter(|(_, running)| running.user_id == user_id)
            .map(|(k, _)| k.clone())
            .collect();

        for k in keys {
            if let Some(running) = runtime.current.remove(&k) {
                running.handle.abort();
                stopped = true;
            }
        }
        stopped
    }

    /// 按 runtime_key 停止指定跟单实例。
    pub fn stop_running_key(&self, runtime_key: &str) -> bool {
        let mut runtime = self.runtime.lock().expect("follow runtime mutex poisoned");
        runtime.current.remove(runtime_key).is_some_and(|running| {
            running.handle.abort();
            true
        })
    }

    /// 获取当前跟单状态快照。
    pub fn snapshot(&self, user_id: u64) -> FollowStatusResponse {
        let runtime = self.runtime.lock().expect("follow runtime mutex poisoned");
        let Some(running) = runtime
            .current
            .values()
            .find(|running| running.user_id == user_id && !running.handle.is_finished())
        else {
            return FollowStatusResponse {
                running: false,
                target_user: None,
                started_at_local: None,
                task_id: None,
            };
        };

        let is_running = !running.handle.is_finished();
        FollowStatusResponse {
            running: is_running,
            target_user: Some(running.target_user.clone()),
            started_at_local: Some(running.started_at_local.clone()),
            task_id: Some(running.task_id),
        }
    }
}
