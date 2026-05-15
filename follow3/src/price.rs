//! 价格计算与手续费估算模块
//!
//! 包含跟单价格计算（含滑点、缓冲）、跟单数量计算、
//! BTC 5m 市场 taker fee 估算、以及价格精度对齐等核心定价逻辑。

use anyhow::{Result, bail, ensure};
use polymarket_client_sdk_v2::clob::types::Side;
use polymarket_client_sdk_v2::types::Decimal;

use crate::types::{Config, FeeUnit, LeaderOrder, TakerFeeEstimate};
use crate::{BUY_TAKER_SIZE_DECIMALS, ORDER_SIZE_DECIMALS, ORDER_USDC_DECIMALS};

/// 返回固定的跟单份额，这里约定每次都跟 5 shares。
pub fn fixed_follow_size() -> Decimal {
    Decimal::new(5, 0)
}

/// 根据 leader 价格和滑点算出限价。
///
/// 滑点在这里表示可接受的最差成交价：BUY 是最高买入价，SELL 是最低卖出价。
/// 这不是预期成交价，真实成交仍由盘口最优价格决定。
pub fn compute_follow_price(
    side: Side,
    leader_price: Decimal,
    price_buffer: Decimal,
    slippage_pct: Option<Decimal>,
) -> Result<Decimal> {
    ensure!(
        price_buffer >= Decimal::ZERO,
        "FOLLOW_PRICE_BUFFER 不能为负数"
    );

    let leader_price = normalize_probability_price(leader_price)?;
    let adjusted_price = if let Some(slippage_pct) = slippage_pct {
        ensure!(slippage_pct >= Decimal::ZERO, "滑点不能为负数");
        let ratio = slippage_pct / Decimal::new(100, 0);
        match side {
            Side::Buy => leader_price * (Decimal::ONE + ratio),
            Side::Sell => leader_price * (Decimal::ONE - ratio),
            other => bail!("当前只支持 Buy/Sell，收到: {other:?}"),
        }
    } else {
        match side {
            Side::Buy => leader_price + price_buffer,
            Side::Sell => {
                ensure!(
                    leader_price >= price_buffer,
                    "SELL 的 FOLLOW_PRICE_BUFFER 不能超过 leader_price"
                );
                leader_price - price_buffer
            }
            other => bail!("当前只支持 Buy/Sell，收到: {other:?}"),
        }
    };

    let bounded = bound_tradeable_probability_price(adjusted_price);
    let aligned = align_price_to_hundredth(side, bounded);
    ensure!(
        aligned >= Decimal::ZERO && aligned <= Decimal::ONE,
        "跟单价格超出范围: {aligned}"
    );
    Ok(aligned)
}

/// 把可能超过 1 的原始价格标准化到 [0, 1] 概率范围。
fn normalize_probability_price(price: Decimal) -> Result<Decimal> {
    ensure!(price > Decimal::ZERO, "跟单价格必须大于 0");
    if price <= Decimal::ONE {
        return Ok(price);
    }

    let inverted = Decimal::ONE / price;
    ensure!(
        inverted > Decimal::ZERO && inverted <= Decimal::ONE,
        "跟单价格超出范围: {price}"
    );
    Ok(inverted)
}

/// 把价格限制在交易所允许的 [0.01, 0.99] 范围内。
fn bound_tradeable_probability_price(price: Decimal) -> Decimal {
    let min_price = Decimal::new(1, 2);
    let max_price = Decimal::new(99, 2);
    if price < min_price {
        min_price
    } else if price > max_price {
        max_price
    } else {
        price
    }
}

/// 按百位精度对价格做交易所可接受的方向性对齐。
///
/// BUY 向上取整（更激进），SELL 向下取整（更保守）。
pub fn align_price_to_hundredth(side: Side, price: Decimal) -> Decimal {
    let scaled = price * Decimal::new(100, 0);
    let rounded = match side {
        Side::Buy => scaled.ceil(),
        Side::Sell => scaled.floor(),
        _ => scaled.round_dp(0),
    };
    (rounded / Decimal::new(100, 0)).round_dp(2)
}

/// 根据配置计算跟单数量。
///
/// 支持三种模式：
/// 1. 固定 USD 金额模式：按金额除以价格得到份额
/// 2. 按比例模式：按 leader 数量乘以百分比
/// 3. 固定份额模式（默认 5 shares）
pub fn compute_follow_size(
    leader: &LeaderOrder,
    follow_price: Decimal,
    config: &Config,
) -> Result<Decimal> {
    let size = if let Some(fixed_usd) = config.follow_fixed_usd {
        ensure!(follow_price > Decimal::ZERO, "固定金额跟单需要有效价格");
        fixed_usd / follow_price
    } else if let Some(ratio_pct) = config.follow_ratio_pct {
        leader.size * ratio_pct / Decimal::new(100, 0)
    } else {
        fixed_follow_size()
    };

    let decimals = if leader.side == Side::Buy {
        BUY_TAKER_SIZE_DECIMALS
    } else {
        ORDER_SIZE_DECIMALS
    };
    let size = floor_decimal_places(size, decimals);
    ensure!(size > Decimal::ZERO, "跟单 size 结果为 0");
    Ok(size)
}

/// 计算 BUY 订单的 USDC 金额。
pub fn compute_buy_order_usdc(
    follow_size: Decimal,
    follow_price: Decimal,
    config: &Config,
) -> Result<Decimal> {
    let amount = if let Some(fixed_usd) = config.follow_fixed_usd {
        fixed_usd
    } else {
        follow_size * follow_price
    };
    let amount = floor_decimal_places(amount, ORDER_USDC_DECIMALS);
    ensure!(amount > Decimal::ZERO, "BUY 跟单金额小于最小精度");
    Ok(amount)
}

/// 向下截断到指定小数位。
pub fn floor_decimal_places(value: Decimal, decimals: u32) -> Decimal {
    let scale = Decimal::new(10_i64.pow(decimals), 0);
    ((value * scale).floor() / scale).round_dp(decimals)
}

/// 估算 BTC 5m 市场的 taker fee，方便日志里同时看到实际费率。
pub fn estimate_btc_5m_taker_fee(
    side: Side,
    price: Decimal,
    shares: Decimal,
) -> Result<TakerFeeEstimate> {
    ensure!(shares >= Decimal::ZERO, "shares 不能为负数");
    ensure!(
        price >= Decimal::ZERO && price <= Decimal::ONE,
        "price 必须在 0 和 1 之间"
    );

    let trade_value_usdc = (shares * price).round_dp(6);
    let fee_rate = btc_5m_fee_rate() * price * (Decimal::ONE - price);
    let fee_usdc = rounded_fee_usdc(trade_value_usdc * fee_rate);

    let (charged_amount, charged_in) = match side {
        Side::Buy => {
            let charged_amount = if fee_usdc.is_zero() || price.is_zero() {
                Decimal::ZERO
            } else {
                (fee_usdc / price).round_dp(6)
            };
            (charged_amount, FeeUnit::Shares)
        }
        Side::Sell => (fee_usdc, FeeUnit::Usdc),
        other => bail!("当前只支持 Buy/Sell，收到: {other:?}"),
    };

    Ok(TakerFeeEstimate {
        trade_value_usdc,
        fee_usdc,
        charged_amount,
        charged_in,
    })
}

/// 返回 BTC 5m 市场当前使用的基础手续费率。
fn btc_5m_fee_rate() -> Decimal {
    Decimal::new(72, 3)
}

/// 按市场最小精度把手续费舍入到最终计费金额。
fn rounded_fee_usdc(raw_fee: Decimal) -> Decimal {
    let rounded = raw_fee.round_dp(4);
    if rounded < Decimal::new(1, 4) {
        Decimal::ZERO
    } else {
        rounded
    }
}
