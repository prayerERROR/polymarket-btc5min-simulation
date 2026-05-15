//! 订单解析模块
//!
//! 负责从链上 calldata 中解析出目标用户参与的订单。
//! 支持 V1/V2 两个版本的 ABI decode，以及当 ABI decode 失败时的启发式兜底解析。

use std::collections::HashSet;

use alloy_primitives::hex;
use alloy_sol_types::SolCall as _;
use anyhow::{Context, Result, anyhow, bail};
use polymarket_client_sdk_v2::clob::types::Side;
use polymarket_client_sdk_v2::types::{Decimal, U256};

use std::str::FromStr as _;

use crate::abi;
use crate::types::{CandidateOrder, LeaderOrder};
use crate::util::*;
use crate::{TOKEN_SCALE_E6, USDC_SCALE_E6};

/// 把链上 side_code 映射成 BUY/SELL 文本。
pub fn side_text_from_code(side_code: u8) -> Result<&'static str> {
    match side_code {
        0 => Ok("BUY"),
        1 => Ok("SELL"),
        other => bail!("未知 side_code: {other}"),
    }
}

/// 把解析出来的原始订单转换成便于跟单的 leader 订单视图。
pub fn leader_from_candidate(order: CandidateOrder) -> Result<LeaderOrder> {
    let side_text = side_text_from_code(order.side_code)?;
    let side = if side_text == "BUY" {
        Side::Buy
    } else {
        Side::Sell
    };

    let token_id = U256::from_str(&order.token_id)
        .with_context(|| format!("token_id 非法: {}", order.token_id))?;

    let (size, usdc_size) = if side == Side::Buy {
        (
            decimal_scaled(&order.taker_amount, TOKEN_SCALE_E6)?,
            decimal_scaled(&order.maker_amount, USDC_SCALE_E6)?,
        )
    } else {
        (
            decimal_scaled(&order.maker_amount, TOKEN_SCALE_E6)?,
            decimal_scaled(&order.taker_amount, USDC_SCALE_E6)?,
        )
    };

    let price = if size.is_zero() {
        Decimal::ZERO
    } else {
        usdc_size / size
    };

    Ok(LeaderOrder {
        side,
        side_text,
        price,
        size,
        token_id,
        token_id_text: order.token_id,
        salt: order.salt,
        order_position: order.order_position,
    })
}

/// 优先走 ABI decode，失败时再用启发式兜底解析目标地址订单。
pub fn parse_orders_for_target(input: &str, target_address: &str) -> Result<Vec<CandidateOrder>> {
    if let Some(orders) = parse_match_orders_calldata(input, target_address)? {
        return Ok(orders);
    }
    parse_orders_for_target_heuristic(input, target_address)
}

/// 按 matchOrders ABI 解析 calldata，并筛出目标地址参与的订单。
fn parse_match_orders_calldata(
    input: &str,
    target_address: &str,
) -> Result<Option<Vec<CandidateOrder>>> {
    let payload = input.trim_start_matches("0x");
    if payload.len() < 8 {
        return Ok(None);
    }

    if payload.starts_with(match_orders_v2_selector_hex()) {
        return parse_match_orders_v2_calldata(payload, target_address).map(Some);
    }

    if payload.starts_with(match_orders_v1_selector_hex()) {
        return parse_match_orders_v1_calldata(payload, target_address).map(Some);
    }

    Ok(None)
}

/// 按 V1 ABI 解码 calldata，并筛出目标地址相关订单。
fn parse_match_orders_v1_calldata(
    payload: &str,
    target_address: &str,
) -> Result<Vec<CandidateOrder>> {
    let calldata = hex::decode(payload).map_err(|err| anyhow!("解析 calldata hex 失败: {err}"))?;
    let decoded = abi::v1::matchOrdersCall::abi_decode_validate(&calldata)
        .context("按 V1 matchOrders ABI 解码 calldata 失败")?;

    let mut seen = HashSet::new();
    let mut orders = Vec::new();

    push_decoded_order_v1(
        &mut orders,
        &mut seen,
        decoded.takerOrder,
        target_address,
        "taker_order",
    )?;

    for order in decoded.makerOrders {
        push_decoded_order_v1(&mut orders, &mut seen, order, target_address, "maker_order")?;
    }

    Ok(orders)
}

/// 按 V2 ABI 解码 calldata，并筛出目标地址相关订单。
fn parse_match_orders_v2_calldata(
    payload: &str,
    target_address: &str,
) -> Result<Vec<CandidateOrder>> {
    let calldata = hex::decode(payload).map_err(|err| anyhow!("解析 calldata hex 失败: {err}"))?;
    let decoded = abi::v2::matchOrdersCall::abi_decode_validate(&calldata)
        .context("按 V2 matchOrders ABI 解码 calldata 失败")?;

    let mut seen = HashSet::new();
    let mut orders = Vec::new();

    push_decoded_order_v2(
        &mut orders,
        &mut seen,
        decoded.takerOrder,
        target_address,
        "taker_order",
    )?;

    for order in decoded.makerOrders {
        push_decoded_order_v2(&mut orders, &mut seen, order, target_address, "maker_order")?;
    }

    Ok(orders)
}

/// 对单个 V1 订单做过滤和去重，然后加入候选结果集。
fn push_decoded_order_v1(
    orders: &mut Vec<CandidateOrder>,
    seen: &mut HashSet<String>,
    order: abi::v1::ClobOrder,
    target_address: &str,
    order_position: &str,
) -> Result<()> {
    let Some(order) = candidate_from_v1_decoded_order(order, target_address, order_position)?
    else {
        return Ok(());
    };

    let key = format!(
        "{}:{}:{}:{}:{}",
        order.salt, order.token_id, order.maker_amount, order.taker_amount, order.side_code
    );
    if seen.insert(key) {
        orders.push(order);
    }
    Ok(())
}

/// 对单个 V2 订单做过滤和去重，然后加入候选结果集。
fn push_decoded_order_v2(
    orders: &mut Vec<CandidateOrder>,
    seen: &mut HashSet<String>,
    order: abi::v2::ClobOrder,
    target_address: &str,
    order_position: &str,
) -> Result<()> {
    let Some(order) = candidate_from_v2_decoded_order(order, target_address, order_position)?
    else {
        return Ok(());
    };

    let key = format!(
        "{}:{}:{}:{}:{}",
        order.salt, order.token_id, order.maker_amount, order.taker_amount, order.side_code
    );
    if seen.insert(key) {
        orders.push(order);
    }
    Ok(())
}

/// 从 V1 解码订单里抽取真正需要的字段，供后续跟单使用。
fn candidate_from_v1_decoded_order(
    order: abi::v1::ClobOrder,
    target_address: &str,
    order_position: &str,
) -> Result<Option<CandidateOrder>> {
    let watched_roles = roles_for_target_v1(&order, target_address);
    if watched_roles.is_empty() {
        return Ok(None);
    }

    if order.side > 1 || order.signatureType > 3 {
        return Ok(None);
    }

    let fee_rate_bps: u64 = order
        .feeRateBps
        .try_into()
        .map_err(|err| anyhow!("feeRateBps 溢出: {err}"))?;
    if fee_rate_bps > 10_000 {
        return Ok(None);
    }

    if order.tokenId.is_zero() || order.makerAmount.is_zero() || order.takerAmount.is_zero() {
        return Ok(None);
    }

    Ok(Some(CandidateOrder {
        salt: format_u256_word(&order.salt),
        token_id: order.tokenId.to_string(),
        maker_amount: order.makerAmount,
        taker_amount: order.takerAmount,
        side_code: order.side,
        order_position: Some(order_position.to_string()),
    }))
}

/// 从 V2 解码订单里抽取真正需要的字段，供后续跟单使用。
fn candidate_from_v2_decoded_order(
    order: abi::v2::ClobOrder,
    target_address: &str,
    order_position: &str,
) -> Result<Option<CandidateOrder>> {
    let watched_roles = roles_for_target_v2(&order, target_address);
    if watched_roles.is_empty() {
        return Ok(None);
    }

    if order.side > 1 || order.signatureType > 3 {
        return Ok(None);
    }

    if order.tokenId.is_zero() || order.makerAmount.is_zero() || order.takerAmount.is_zero() {
        return Ok(None);
    }

    Ok(Some(CandidateOrder {
        salt: format_u256_word(&order.salt),
        token_id: order.tokenId.to_string(),
        maker_amount: order.makerAmount,
        taker_amount: order.takerAmount,
        side_code: order.side,
        order_position: Some(order_position.to_string()),
    }))
}

/// 判断目标地址在 V1 订单里是否扮演 maker/signer/taker 中的任意角色。
fn roles_for_target_v1(order: &abi::v1::ClobOrder, target_address: &str) -> Vec<String> {
    let mut roles = Vec::new();
    let target_address = normalize_hex(target_address);

    if normalize_hex(&order.maker.to_string()) == target_address {
        roles.push("maker".to_string());
    }
    if normalize_hex(&order.signer.to_string()) == target_address {
        roles.push("signer".to_string());
    }
    if normalize_hex(&order.taker.to_string()) == target_address {
        roles.push("taker".to_string());
    }

    roles
}

/// 判断目标地址在 V2 订单里是否扮演 maker/signer 中的任意角色。
fn roles_for_target_v2(order: &abi::v2::ClobOrder, target_address: &str) -> Vec<String> {
    let mut roles = Vec::new();
    let target_address = normalize_hex(target_address);

    if normalize_hex(&order.maker.to_string()) == target_address {
        roles.push("maker".to_string());
    }
    if normalize_hex(&order.signer.to_string()) == target_address {
        roles.push("signer".to_string());
    }

    roles
}

/// 当 ABI decode 失败时，用 calldata 结构特征做一次保守的启发式解析。
fn parse_orders_for_target_heuristic(
    input: &str,
    target_address: &str,
) -> Result<Vec<CandidateOrder>> {
    let target_word = padded_word_for_address(target_address);
    let payload = input.trim_start_matches("0x");
    if payload.len() <= 8 {
        return Ok(Vec::new());
    }
    let payload = &payload[8..];
    let words = payload
        .as_bytes()
        .chunks(64)
        .filter(|chunk| chunk.len() == 64)
        .map(|chunk| String::from_utf8_lossy(chunk).to_string())
        .collect::<Vec<_>>();

    if words.len() < 12 {
        return Ok(Vec::new());
    }

    let mut seen = HashSet::new();
    let mut orders = Vec::new();

    for idx in 1..words.len().saturating_sub(10) {
        if words[idx] != target_word {
            continue;
        }

        if !looks_like_address_word(&words[idx + 1]) || !looks_like_address_word(&words[idx + 2]) {
            continue;
        }

        let side_code = match parse_small_u8(&words[idx + 9]) {
            Ok(value @ 0..=1) => value,
            _ => continue,
        };
        if !matches!(parse_small_u8(&words[idx + 10]), Ok(0..=2)) {
            continue;
        }

        if !matches!(parse_small_u64(&words[idx + 8]), Ok(value) if value <= 10_000) {
            continue;
        }

        let maker_amount = match decode_u256_word(&words[idx + 4]) {
            Ok(value) if !value.is_zero() => value,
            _ => continue,
        };
        let taker_amount = match decode_u256_word(&words[idx + 5]) {
            Ok(value) if !value.is_zero() => value,
            _ => continue,
        };
        let token_id = match decode_u256_word(&words[idx + 3]) {
            Ok(value) if !value.is_zero() => value,
            _ => continue,
        };

        let order = CandidateOrder {
            salt: format!("0x{}", words[idx - 1]),
            token_id: token_id.to_string(),
            maker_amount,
            taker_amount,
            side_code,
            order_position: None,
        };

        let key = format!(
            "{}:{}:{}:{}:{}",
            order.salt, order.token_id, order.maker_amount, order.taker_amount, order.side_code
        );
        if seen.insert(key) {
            orders.push(order);
        }
    }

    Ok(orders)
}
