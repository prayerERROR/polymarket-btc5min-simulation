//! 运行配置模块
//!
//! 从环境变量和命令行参数中构建 `Config`，包含目标地址、WebSocket 源、
//! 价格缓冲、手续费率、并发度等所有跟单运行时所需的配置参数。

use std::collections::HashSet;
use std::env;
use std::str::FromStr as _;

use anyhow::{Context, Result, bail, ensure};
use polymarket_client_sdk_v2::types::Address;

use crate::types::{Config, WsSource};
use crate::util::*;
use crate::{
    DEFAULT_CONDITIONAL_TOKENS, DEFAULT_CTF_COLLATERAL_ADAPTER, DEFAULT_FEE_RATE_BPS,
    DEFAULT_FOLLOW_WORKERS, DEFAULT_NEG_RISK_ADAPTER, DEFAULT_NEG_RISK_CTF_COLLATERAL_ADAPTER,
    DEFAULT_PING_SECS, DEFAULT_PRICE_BUFFER, DEFAULT_PUSD, DEFAULT_RELAYER_TO,
    DEFAULT_SOURCE_WS_URL, DEFAULT_V1_EXCHANGE, DEFAULT_V1_NEG_RISK_EXCHANGE, DEFAULT_V2_EXCHANGE,
    DEFAULT_V2_NEG_RISK_EXCHANGE,
};

impl Config {
    /// 从环境变量和命令行参数构建运行配置。
    pub fn from_env_and_args() -> Result<Self> {
        let mut target_user = env::var("FOLLOW_TARGET_USER")
            .ok()
            .or_else(|| env::var("WATCH_PENDING_USER").ok());
        let env_ws_urls = env::var("FOLLOW_WS_URLS").ok();
        let mut cli_ws_urls = Vec::new();
        let ping_secs = env_parse(
            "FOLLOW_PING_SECS",
            env_parse("PENDING_PING_SECS", DEFAULT_PING_SECS),
        );
        let price_buffer = env_parse_decimal_fallback(
            "FOLLOW_PRICE_BUFFER",
            "FOLLOW_MAX_PRICE_DIFF",
            DEFAULT_PRICE_BUFFER,
        )?;
        let max_copy_price = env_parse_decimal_opt("FOLLOW_MAX_COPY_PRICE")?;
        let fee_rate_bps = env_parse("FOLLOW_FEE_RATE_BPS", DEFAULT_FEE_RATE_BPS);
        let follow_workers = env_parse("FOLLOW_WORKERS", DEFAULT_FOLLOW_WORKERS).max(1);
        let mut to_filters = env::var("PENDING_TO_ADDRESSES")
            .ok()
            .map(|value| parse_csv_addresses(&value))
            .unwrap_or_default();

        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--ws-url" => cli_ws_urls.push(next_arg(&mut args, "--ws-url")?),
                "--ws-urls" => {
                    cli_ws_urls.extend(split_csv_values(&next_arg(&mut args, "--ws-urls")?))
                }
                "--help" | "-h" => {
                    crate::print_help();
                    std::process::exit(0);
                }
                "--serve" => {} // HTTP 模式在 main 里已处理
                other if target_user.is_none() => target_user = Some(other.to_string()),
                other => bail!("未知参数: {other}"),
            }
        }

        if to_filters.is_empty() {
            to_filters = default_to_filters()?;
        }

        let target_user = target_user.context("用法: cargo run -- <target_wallet_address>")?;
        let target_user = Address::from_str(&target_user).context("target_wallet_address 非法")?;
        let ws_sources = if !cli_ws_urls.is_empty() {
            parse_ws_sources(cli_ws_urls, "--ws-url/--ws-urls")?
        } else if let Some(raw) = env_ws_urls {
            parse_ws_sources(split_csv_values(&raw), "FOLLOW_WS_URLS")?
        } else {
            default_ws_sources()?
        };

        Ok(Self {
            target_user,
            ws_sources,
            to_filters,
            ping_secs,
            price_buffer,
            max_copy_price,
            fee_rate_bps,
            follow_workers,
            follow_fixed_usd: None,
            follow_ratio_pct: None,
            slippage_pct: None,
            execution_wallet_id: None,
            execution_owner_address: None,
            execution_polymarket_wallet: None,
        })
    }

    /// HTTP API 启动跟单时，目标地址来自请求体，其余参数仍沿用环境变量。
    pub fn from_env_for_target(target_user: Address) -> Result<Self> {
        let ping_secs = env_parse(
            "FOLLOW_PING_SECS",
            env_parse("PENDING_PING_SECS", DEFAULT_PING_SECS),
        );
        let price_buffer = env_parse_decimal_fallback(
            "FOLLOW_PRICE_BUFFER",
            "FOLLOW_MAX_PRICE_DIFF",
            DEFAULT_PRICE_BUFFER,
        )?;
        let max_copy_price = env_parse_decimal_opt("FOLLOW_MAX_COPY_PRICE")?;
        let fee_rate_bps = env_parse("FOLLOW_FEE_RATE_BPS", DEFAULT_FEE_RATE_BPS);
        let follow_workers = env_parse("FOLLOW_WORKERS", DEFAULT_FOLLOW_WORKERS).max(1);
        let mut to_filters = env::var("PENDING_TO_ADDRESSES")
            .ok()
            .map(|value| parse_csv_addresses(&value))
            .unwrap_or_default();

        if to_filters.is_empty() {
            to_filters = default_to_filters()?;
        }

        let ws_sources = env::var("FOLLOW_WS_URLS")
            .ok()
            .map(|raw| parse_ws_sources(split_csv_values(&raw), "FOLLOW_WS_URLS"))
            .transpose()?
            .unwrap_or(default_ws_sources()?);

        Ok(Self {
            target_user,
            ws_sources,
            to_filters,
            ping_secs,
            price_buffer,
            max_copy_price,
            fee_rate_bps,
            follow_workers,
            follow_fixed_usd: None,
            follow_ratio_pct: None,
            slippage_pct: None,
            execution_wallet_id: None,
            execution_owner_address: None,
            execution_polymarket_wallet: None,
        })
    }
}

/// 生成默认的 Polymarket 相关 to 地址白名单。
pub fn default_to_filters() -> Result<Vec<String>> {
    let mut set = HashSet::new();
    set.insert(normalize_hex(DEFAULT_RELAYER_TO));
    set.insert(normalize_hex(DEFAULT_V1_EXCHANGE));
    set.insert(normalize_hex(DEFAULT_V1_NEG_RISK_EXCHANGE));
    set.insert(normalize_hex(DEFAULT_V2_EXCHANGE));
    set.insert(normalize_hex(DEFAULT_V2_NEG_RISK_EXCHANGE));
    set.insert(normalize_hex(DEFAULT_CONDITIONAL_TOKENS));
    set.insert(normalize_hex(DEFAULT_NEG_RISK_ADAPTER));
    set.insert(normalize_hex(DEFAULT_PUSD));
    set.insert(normalize_hex(DEFAULT_CTF_COLLATERAL_ADAPTER));
    set.insert(normalize_hex(DEFAULT_NEG_RISK_CTF_COLLATERAL_ADAPTER));

    let mut filters = set.into_iter().collect::<Vec<_>>();
    filters.sort();
    Ok(filters)
}

/// 默认只监听 84.32.176.11:8546。
pub fn default_ws_sources() -> Result<Vec<WsSource>> {
    parse_ws_sources(vec![DEFAULT_SOURCE_WS_URL.to_string()], "default ws urls")
}

/// 解析并去重 WebSocket 地址列表。
pub fn parse_ws_sources(raw_urls: Vec<String>, source_name: &str) -> Result<Vec<WsSource>> {
    let mut seen = HashSet::new();
    let mut sources = Vec::new();

    for raw_url in raw_urls {
        let raw_url = raw_url.trim();
        if raw_url.is_empty() {
            continue;
        }

        let ws_url: reqwest::Url = raw_url
            .parse()
            .with_context(|| format!("{source_name} 包含非法 WebSocket URL: {raw_url}"))?;
        ensure!(
            matches!(ws_url.scheme(), "ws" | "wss"),
            "{source_name} 只支持 ws/wss URL: {raw_url}"
        );

        let dedupe_key = ws_url.as_str().trim_end_matches('/').to_ascii_lowercase();
        if seen.insert(dedupe_key) {
            sources.push(WsSource::new(ws_url));
        }
    }

    ensure!(
        !sources.is_empty(),
        "{source_name} 至少需要一个 WebSocket URL"
    );
    Ok(sources)
}
