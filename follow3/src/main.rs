//! follow3 — Polymarket 跟单机器人
//!
//! 监听链上 pending 交易，识别目标地址的订单后自动跟单。
//! 支持 CLI 直接跟单模式和 HTTP API 服务模式。
//!
//! ## 模块结构
//! - `abi`     — V1/V2 合约 ABI 定义
//! - `api`     — HTTP API 路由处理
//! - `config`  — 运行配置（环境变量 + CLI 参数）
//! - `db`      — MySQL 数据库操作
//! - `follow`  — 跟单核心引擎（WebSocket 监听、解析、下单）
//! - `market_data` — 市场数据与持仓查询
//! - `order`   — 订单解析（ABI decode + 启发式）
//! - `price`   — 价格计算与手续费估算
//! - `types`   — 所有数据结构定义
//! - `util`    — 通用工具函数
//! - `wallet`  — 钱包管理与 CLOB 认证

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::{Context, Result};
use axum::Router;
use axum::routing::{delete, get, post, put};
use dotenvy::dotenv;
use serde_json::json;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};

// ───── 子模块声明 ─────

mod abi; // 合约 ABI 定义
mod api; // HTTP API 路由处理
mod auth;
mod config; // 运行配置
mod db; // 数据库操作
mod follow; // 跟单核心引擎
mod market_data; // 市场数据查询
mod order; // 订单解析
mod price; // 价格/手续费计算
mod referral; // 返佣系统
mod types; // 数据类型定义
mod user_ws; // User WS 数据流
mod util; // 工具函数
mod wallet; // 钱包管理 // 认证模块

// ───── 全局常量 ─────

const CLOB_HOST: &str = "https://clob.polymarket.com";
const DEFAULT_SOURCE_WS_URL: &str = "ws://84.32.176.11:8546";
const DEFAULT_RELAYER_TO: &str = "0xe3f18acc55091e2c48d883fc8c8413319d4ab7b0";
const DEFAULT_V1_EXCHANGE: &str = "0x4bfb41d5b3570defd03c39a9a4d8de6bd8b8982e";
const DEFAULT_V1_NEG_RISK_EXCHANGE: &str = "0xc5d563a36ae78145c45a50134d48a1215220f80a";
const DEFAULT_V2_EXCHANGE: &str = "0xe111180000d2663c0091e4f400237545b87b996b";
const DEFAULT_V2_NEG_RISK_EXCHANGE: &str = "0xe2222d279d744050d28e00520010520000310f59";
const DEFAULT_CONDITIONAL_TOKENS: &str = "0x4d97dcd97ec945f40cf65f87097ace5ea0476045";
const DEFAULT_NEG_RISK_ADAPTER: &str = "0xd91e80cf2e7be2e162c6513ced06f1dd0da35296";
const DEFAULT_PUSD: &str = "0xc011a7e12a19f7b1f670d46f03b03f3342e82dfb";
const DEFAULT_USDC: &str = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174";
const DEFAULT_POLYGON_RPC_URL: &str = "https://polygon-rpc.com";
const DEPOSIT_WALLET_FACTORY: &str = "0x00000000000Fb5C9ADea0298D729A0CB3823Cc07";
const DEFAULT_CTF_COLLATERAL_ADAPTER: &str = "0xada100874d00e3331d00f2007a9c336a65009718";
const DEFAULT_NEG_RISK_CTF_COLLATERAL_ADAPTER: &str = "0xada200001000ef00d07553cee7006808f895c6f1";
const DEFAULT_PING_SECS: u64 = 20;
const RECENT_EMIT_TTL_MS: u64 = 30_000;
const PARSE_QUEUE_CAPACITY: usize = 2048;
const FOLLOW_QUEUE_CAPACITY: usize = 1024;
const DEFAULT_FOLLOW_WORKERS: usize = 2;
const DEFAULT_FEE_RATE_BPS: u32 = 100;
const DEFAULT_PRICE_BUFFER: &str = "0";
const FIXED_FOLLOW_SIZE_SHARES: &str = "5";
const ORDER_SIZE_DECIMALS: u32 = 2;
const BUY_TAKER_SIZE_DECIMALS: u32 = 4;
const ORDER_USDC_DECIMALS: u32 = 2;
const TOKEN_SCALE_E6: i64 = 1_000_000;
const USDC_SCALE_E6: i64 = 1_000_000;
const DEFAULT_HTTP_ADDR: &str = "0.0.0.0:8090";

// ───── 程序入口 ─────

#[tokio::main]
async fn main() -> Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    dotenv().ok();

    let args = env::args().skip(1).collect::<Vec<_>>();

    // 显示帮助信息
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "--help" | "-h"))
    {
        print_help();
        return Ok(());
    }

    // 根据参数决定运行模式
    if should_run_http_server(&args) {
        run_http_server().await
    } else {
        // CLI 直接跟单模式
        let config = types::Config::from_env_and_args()?;
        let prepared = wallet::prepare_follow(config).await?;
        wallet::log_follow_start(
            &prepared.config,
            prepared.signature_type,
            prepared.funder,
            prepared.client_setup_latency_ms,
        );
        follow::run_forever(prepared.config, prepared.client, prepared.signer, 0).await
    }
}

/// 判断是否应该启动 HTTP 服务模式。
fn should_run_http_server(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--serve")
        || (args.is_empty() && env::var("FOLLOW_TARGET_USER").is_err())
}

/// 启动 HTTP 服务（Axum + 静态文件）。
async fn run_http_server() -> Result<()> {
    db::pool().await.context("初始化 MySQL 失败")?;
    let app_state = types::AppState::default();
    tokio::spawn(async {
        referral::install_bot_commands().await;
    });
    let addr = http_bind_addr()?;
    let dist_dir = limebot_dist_dir();
    let index_file = dist_dir.join("index.html");
    let static_files = ServeDir::new(&dist_dir).not_found_service(ServeFile::new(index_file));

    // 启动 User WS 监听以获取 PnL 数据
    if let (Ok(key), Ok(secret), Ok(passphrase)) = (
        env::var("CLOB_API_KEY"),
        env::var("CLOB_SECRET"),
        env::var("CLOB_PASS_PHRASE"),
    ) {
        user_ws::start_user_ws_listener(key, secret, passphrase).await;
    }

    let app = Router::new()
        .route("/health", get(api::health))
        .route("/api/follow/status", get(api::follow_status))
        .route("/api/follow/start", post(api::start_follow))
        .route("/api/follow/stop", post(api::stop_follow))
        .route("/api/follow/trades", get(api::follow_trades))
        .route(
            "/api/config/simple",
            get(api::get_simple_config).post(api::save_simple_config),
        )
        .route("/api/config/simple/start", post(api::start_simple_config))
        .route(
            "/api/config/pro",
            get(api::get_pro_config).post(api::save_pro_config),
        )
        .route("/api/config/pro/start", post(api::start_pro_config))
        .route(
            "/api/tasks",
            get(api::list_follow_tasks).post(api::create_follow_task),
        )
        .route("/api/tasks/start-all", post(api::start_all_follow_tasks))
        .route("/api/tasks/stop-all", post(api::stop_all_follow_tasks))
        .route(
            "/api/tasks/{id}",
            put(api::update_follow_task).delete(api::delete_follow_task),
        )
        .route("/api/tasks/{id}/copy", post(api::copy_follow_task))
        .route("/api/tasks/{id}/start", post(api::start_follow_task))
        .route("/api/tasks/{id}/stop", post(api::stop_follow_task))
        .route("/api/dashboard", get(api::dashboard))
        .route("/api/positions", get(api::positions))
        .route(
            "/api/smart-money/leaderboard",
            get(api::smart_money_leaderboard),
        )
        .route("/api/wallets", get(api::list_wallets))
        .route("/api/wallet/create", post(api::create_wallet))
        .route("/api/wallet/import", post(api::import_wallet))
        .route(
            "/api/wallet/{id}/follow/start",
            post(api::start_wallet_follow),
        )
        .route(
            "/api/wallet/{id}/follow/stop",
            post(api::stop_wallet_follow),
        )
        .route("/api/auth/telegram-login/start", post(auth::start))
        .route("/api/auth/telegram-login/complete", post(auth::complete))
        .route("/api/auth/email/request-code", post(auth::request_email_code))
        .route("/api/auth/email/verify", post(auth::verify_email_code))
        .route("/api/auth/wallet/nonce", post(auth::request_wallet_nonce))
        .route(
            "/api/auth/wallet/verify",
            post(auth::verify_wallet_signature_login),
        )
        .route("/api/admin/login", post(auth::admin_login))
        .route("/api/admin/users", get(api::admin_users))
        .route("/api/admin/users/{id}", get(api::admin_user_detail))
        .route(
            "/api/admin/users/{id}/status",
            post(api::admin_set_user_status),
        )
        .route("/api/profile/me", get(api::profile_me))
        .route(
            "/api/saved-addresses",
            get(api::list_saved_addresses).post(api::save_saved_address),
        )
        .route("/api/saved-addresses/{id}", delete(api::delete_saved_address))
        .route("/api/wallet/{id}", delete(api::delete_wallet))
        .route("/api/wallet/{id}/name", post(api::update_wallet_name))
        .route(
            "/api/wallet/{id}/export",
            get(api::export_wallet_private_key),
        )
        .route(
            "/api/wallet/{id}/bridge/deposit",
            post(api::create_wallet_bridge_deposit),
        )
        .route(
            "/api/bridge/supported-assets",
            get(api::get_bridge_supported_assets),
        )
        .route(
            "/api/bridge/status/{address}",
            get(api::get_bridge_deposit_status),
        )
        .route(
            "/api/configs/named",
            get(api::list_named_configs).post(api::save_named_config),
        )
        .route("/api/configs/named/{id}", delete(api::delete_named_config))
        // ── 返佣系统 ──
        .route(
            "/api/referral/auth/telegram/webhook",
            post(referral::telegram_webhook),
        )
        .route("/api/referral/bind", post(referral::bind))
        .route("/api/referral/summary", get(referral::summary))
        .route("/api/referral/invitees", get(referral::invitees))
        .route("/api/referral/commissions", get(referral::commissions))
        .route(
            "/api/referral/withdrawals",
            get(referral::withdrawals).post(referral::create_withdrawal),
        )
        .route(
            "/api/admin/referral/withdrawals",
            get(referral::admin_withdrawals),
        )
        .route(
            "/api/admin/referral/withdrawals/{id}/approve",
            post(referral::admin_approve),
        )
        .route(
            "/api/admin/referral/withdrawals/{id}/complete",
            post(referral::admin_complete),
        )
        .route(
            "/api/admin/referral/withdrawals/{id}/reject",
            post(referral::admin_reject),
        )
        .layer(CorsLayer::permissive())
        .with_state(app_state)
        .fallback_service(static_files);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("绑定 HTTP 服务失败: {addr}"))?;

    println!(
        "{}",
        json!({
            "type": "follow_http_start",
            "listen_addr": addr.to_string(),
            "static_dir": dist_dir.display().to_string(),
            "started_at_local": util::now_local(),
        })
    );

    axum::serve(listener, app)
        .await
        .context("Axum HTTP 服务退出")
}

/// 解析 HTTP 监听地址。
fn http_bind_addr() -> Result<SocketAddr> {
    env::var("FOLLOW_HTTP_ADDR")
        .unwrap_or_else(|_| DEFAULT_HTTP_ADDR.to_owned())
        .parse()
        .context("FOLLOW_HTTP_ADDR 不是合法监听地址")
}

/// 获取前端静态文件目录。
fn limebot_dist_dir() -> PathBuf {
    env::var("LIMEBOT_DIST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../limebot/dist"))
}

/// 打印命令行帮助信息。
fn print_help() {
    println!(
        "用法:\n  cargo run --release -- --serve\n  cargo run --release -- <target_wallet_address> [--ws-url <WSS_URL>] [--ws-urls <WS1,WS2,...>]\n\nAxum API:\n  GET  /api/follow/status\n  POST /api/follow/start    JSON: {{\"targetUser\":\"0x...\"}}\n  POST /api/follow/stop\n  GET  /api/wallets\n  POST /api/wallet/create\n  POST /api/wallet/import\n\n默认行为:\n  1. 无参数且未设置 FOLLOW_TARGET_USER 时启动 Axum 服务\n  2. 读取 follow3/.env\n  3. 默认只连接 ws://84.32.176.11:8546\n  4. 订阅 newPendingTransactions（完整交易对象模式）\n  5. 用 PENDING_TO_ADDRESSES 做本地 to 地址过滤\n  6. 按 V2/V1 matchOrders ABI 解析目标地址订单\n  7. 不区分 BUY/SELL，命中后统一固定跟 5 shares\n  8. 不再查询 order book，直接按 leader.price +/- buffer 下单\n  9. 默认 SIGNATURE_TYPE=3，使用 deposit wallet / Poly1271 下单\n  10. 共享去重状态，同一笔单只会入队跟一次\n"
    );
}
