use std::f64::consts::E;

/// Approximation of the error function (Abramowitz & Stegun, error < 1.5e-7)
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.3275911 * x.abs());
    let poly = t
        * (0.254829592
            + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    let sign = if x >= 0.0 { 1.0 } else { -1.0 };
    sign * (1.0 - poly * E.powf(-x * x))
}

/// Standard normal CDF
fn normal_cdf(x: f64) -> f64 {
    0.5 * (1.0 + erf(x / 2.0_f64.sqrt()))
}

/// Fair probability that BTC closes ABOVE the candle-open price.
///
/// This is a zero-drift binary option where:
/// - `spot`        = current BTC price (live from Binance)
/// - `open`        = BTC price at candle open (start of the 5-min window)
/// - `t_secs`      = seconds remaining until candle close
/// - `vol`         = annualised implied volatility (e.g. 0.80)
///
/// P(Up) = P(S_T >= S_open) using Black-Scholes d2 with strike = open price.
/// No drift term — these are extremely short-dated contracts.
pub fn prob_up(spot: f64, open: f64, t_secs: f64, vol: f64) -> f64 {
    if t_secs <= 0.0 {
        return if spot >= open { 1.0 } else { 0.0 };
    }
    if open <= 0.0 {
        // No open price available — market price is best estimate
        return 0.5;
    }

    let t_years = t_secs / (365.0 * 24.0 * 3600.0);
    let d2 = ((spot / open).ln() - 0.5 * vol * vol * t_years) / (vol * t_years.sqrt());

    normal_cdf(d2).clamp(0.0, 1.0)
}

/// Fair probability that BTC closes BELOW the candle-open price.
pub fn prob_down(spot: f64, open: f64, t_secs: f64, vol: f64) -> f64 {
    1.0 - prob_up(spot, open, t_secs, vol)
}
