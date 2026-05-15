//! 通用工具函数模块
//!
//! 包含时间戳获取、十六进制字符串处理、地址格式化、环境变量解析等
//! 在项目各处都会用到的基础辅助函数。

use std::env;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use alloy_primitives::hex;
use alloy_sol_types::SolCall;

use anyhow::{Context, Result, anyhow};
use chrono::Local;
use polymarket_client_sdk_v2::types::{Decimal, U256};

use crate::abi;

// ───── 时间工具 ─────

/// 生成当前本地时间的可读字符串（格式: YYYY-MM-DD HH:MM:SS）。
pub fn now_local() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 读取当前系统时间的 Unix 毫秒时间戳。
pub fn now_unix_millis() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("读取本机毫秒时间失败")?
        .as_millis() as u64)
}

// ───── ID 生成 ─────

/// 生成唯一钱包 ID（基于毫秒时间戳）。
pub fn wallet_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default();
    format!("wallet-{millis}")
}

/// 生成唯一任务 ID（基于毫秒时间戳）。
pub fn task_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default();
    format!("task-{millis}")
}

// ───── 十六进制与地址处理 ─────

/// 统一做十六进制字符串的小写规范化。
pub fn normalize_hex(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

/// 判断字符串是否是合法的 0x 开头以太坊地址。
pub fn is_address(value: &str) -> bool {
    let raw = value.trim();
    let Some(stripped) = raw.strip_prefix("0x") else {
        return false;
    };
    stripped.len() == 40 && stripped.chars().all(|item| item.is_ascii_hexdigit())
}

/// 把地址截成 "0x1234...abcd" 格式，方便日志阅读。
pub fn short_address(value: &str) -> String {
    let raw = value.trim();
    if raw.len() <= 12 {
        return raw.to_owned();
    }
    format!("{}...{}", &raw[..6], &raw[raw.len() - 4..])
}

/// 把地址补成 32 字节 ABI word 的形式，方便启发式匹配。
pub fn padded_word_for_address(address: &str) -> String {
    format!("{:0>64}", normalize_hex(address).trim_start_matches("0x"))
}

/// 粗略判断一个 32 字节 word 是否长得像 ABI 里的地址（前 24 位全 0）。
pub fn looks_like_address_word(word: &str) -> bool {
    word.len() == 64 && word[..24].chars().all(|ch| ch == '0')
}

/// 把 U256 格式化成固定宽度的十六进制字符串，便于日志排查。
pub fn format_u256_word(value: &U256) -> String {
    format!("0x{value:064x}")
}

// ───── 数值解析 ─────

/// 把 32 字节 word 解析成 U256。
pub fn decode_u256_word(word: &str) -> Result<U256> {
    U256::from_str_radix(word.trim_start_matches("0x"), 16)
        .map_err(|err| anyhow!("解析 U256 失败: {err}"))
}

/// 把小整数 word 解析成 u8。
pub fn parse_small_u8(word: &str) -> Result<u8> {
    let value = decode_u256_word(word)?;
    let out: u8 = value.try_into().map_err(|err| anyhow!("u8 溢出: {err}"))?;
    Ok(out)
}

/// 把小整数 word 解析成 u64。
pub fn parse_small_u64(word: &str) -> Result<u64> {
    let value = decode_u256_word(word)?;
    let out: u64 = value.try_into().map_err(|err| anyhow!("u64 溢出: {err}"))?;
    Ok(out)
}

/// 按给定精度把链上整数金额转换成 Decimal。
pub fn decimal_scaled(value: &U256, scale: i64) -> Result<Decimal> {
    let raw = Decimal::from_str_exact(&value.to_string())
        .with_context(|| format!("U256 转 Decimal 失败: {value}"))?;
    Ok(raw / Decimal::from(scale))
}

// ───── Token 余额格式化 ─────

/// 对 RPC 返回的 ERC20 balanceOf 调用进行 calldata 编码。
pub fn encode_balance_of(wallet: &str) -> Result<String> {
    let address = wallet.trim().trim_start_matches("0x");
    anyhow::ensure!(address.len() == 40, "钱包地址不是合法 0x 地址");
    anyhow::ensure!(
        address.chars().all(|value| value.is_ascii_hexdigit()),
        "钱包地址不是合法 0x 地址"
    );
    Ok(format!("0x70a08231000000000000000000000000{address}"))
}

/// 把十六进制余额格式化成小数字符串（如 "12.34"）。
pub fn format_token_units(hex_value: &str, decimals: usize) -> Result<String> {
    let raw = hex_value.trim().trim_start_matches("0x");
    if raw.is_empty() {
        return Ok("0.00".to_owned());
    }

    let value = u128::from_str_radix(raw, 16).context("余额数值过大或格式不正确")?;
    let divisor = 10u128.pow(decimals as u32);
    let whole = value / divisor;
    let fraction = value % divisor;

    if fraction == 0 {
        return Ok(format!("{whole}.00"));
    }

    let mut fraction_text = format!("{fraction:0decimals$}");
    while fraction_text.ends_with('0') {
        fraction_text.pop();
    }
    Ok(format!("{whole}.{fraction_text}"))
}

/// 格式化 CLOB 余额：如果超过 100,000 则认为是原始 e6 精度，做除法。
pub fn format_collateral_balance(balance: Decimal) -> String {
    let normalized = if balance > Decimal::new(100_000, 0) {
        balance / Decimal::new(crate::USDC_SCALE_E6, 0)
    } else {
        balance
    };
    fixed_two_decimal(normalized)
}

/// 把 Decimal 格式化成保留两位小数的字符串。
pub fn fixed_two_decimal(value: Decimal) -> String {
    let mut text = value.round_dp(2).to_string();
    if let Some((_, fraction)) = text.split_once('.') {
        if fraction.len() == 1 {
            text.push('0');
        }
    } else {
        text.push_str(".00");
    }
    text
}

// ───── 字符串工具 ─────

/// 如果字符串去空格后非空则返回 Some，否则返回 None。
pub fn non_empty_str(value: &str) -> Option<&str> {
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

/// 解析逗号分隔的字符串列表，忽略空项。
pub fn split_csv_values(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// 解析逗号分隔的地址列表，并统一做小写规范化。
pub fn parse_csv_addresses(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(normalize_hex)
        .collect()
}

// ───── 环境变量工具 ─────

/// 从环境变量读取基础数值配置，失败时回退到默认值。
pub fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    env::var(key)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// 支持新旧环境变量回退关系的 Decimal 配置读取。
pub fn env_parse_decimal_fallback(primary: &str, fallback: &str, default: &str) -> Result<Decimal> {
    let raw = env::var(primary)
        .ok()
        .or_else(|| env::var(fallback).ok())
        .unwrap_or_else(|| default.to_string());
    Decimal::from_str_exact(&raw)
        .with_context(|| format!("{primary}/{fallback} 不是合法小数: {raw}"))
}

/// 读取可选 Decimal 配置，变量为空时返回 None。
pub fn env_parse_decimal_opt(key: &str) -> Result<Option<Decimal>> {
    let Some(raw) = env::var(key).ok() else {
        return Ok(None);
    };
    if raw.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(
        Decimal::from_str_exact(&raw).with_context(|| format!("{key} 不是合法小数: {raw}"))?,
    ))
}

/// 读取某个命令行 flag 的下一个参数值。
pub fn next_arg(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String> {
    args.next().with_context(|| format!("{flag} 缺少参数值"))
}

// ───── ABI Selector 缓存 ─────

/// 缓存 V1 matchOrders selector 的裸十六进制字符串形式。
pub fn match_orders_v1_selector_hex() -> &'static str {
    static SELECTOR_HEX: OnceLock<String> = OnceLock::new();
    SELECTOR_HEX
        .get_or_init(|| hex::encode(abi::v1::matchOrdersCall::SELECTOR))
        .as_str()
}

/// 缓存 V2 matchOrders selector 的裸十六进制字符串形式。
pub fn match_orders_v2_selector_hex() -> &'static str {
    static SELECTOR_HEX: OnceLock<String> = OnceLock::new();
    SELECTOR_HEX
        .get_or_init(|| hex::encode(abi::v2::matchOrdersCall::SELECTOR))
        .as_str()
}

/// 给日志生成稳定易读的节点标签（host:port 格式）。
pub fn source_label_from_url(url: &reqwest::Url) -> String {
    match (url.host_str(), url.port_or_known_default()) {
        (Some(host), Some(port)) => format!("{host}:{port}"),
        _ => url.as_str().to_string(),
    }
}

/// 私钥格式规范化：去空格、统一加 0x 前缀。
pub fn normalize_private_key(raw: &str) -> Result<String, crate::types::ApiError> {
    let key = raw.trim();
    let stripped = key.strip_prefix("0x").unwrap_or(key);
    if stripped.len() != 64 || !stripped.chars().all(|value| value.is_ascii_hexdigit()) {
        return Err(crate::types::ApiError::bad_request("私钥格式不正确"));
    }
    Ok(format!("0x{stripped}"))
}
