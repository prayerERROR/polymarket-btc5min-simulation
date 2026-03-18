use colored::Colorize;
use rust_decimal::prelude::ToPrimitive;

use crate::polymarket::BookSnapshot;

// Total number of lines the dashboard occupies.
// Must match exactly the number of println!/print! calls in render_dashboard.
const DASHBOARD_LINES: u16 = 20;

static FIRST_RENDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Move cursor up N lines and return to column 1, without clearing.
/// On the very first call we skip this so the dashboard is printed fresh.
fn reposition_cursor() {
    let first = FIRST_RENDER.swap(false, std::sync::atomic::Ordering::Relaxed);
    if !first {
        // Move cursor up DASHBOARD_LINES lines, then to column 1
        print!("\x1B[{}A\r", DASHBOARD_LINES);
    }
}

/// Erase from cursor to end of line, then print the line.
/// Using \x1B[K (EL) avoids leftover characters when a line shrinks.
macro_rules! eline {
    ($($arg:tt)*) => {{
        print!("\x1B[K");
        println!($($arg)*);
    }};
}

// Clears the terminal and prints the full dashboard.
pub fn render_dashboard(
    question: &str,
    spot: f64,
    open: f64,
    secs_to_close: u64,
    fair_up: f64,
    fair_down: f64,
    up_book: &BookSnapshot,
    down_book: &BookSnapshot,
    lag_ms: i64,
    market_phase: &str,
) {
    reposition_cursor();

    eline!(
        "{}",
        "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".dimmed()
    );
    eline!(
        "  {}  {}",
        "BTC 5-MIN UP/DOWN BOT".bold().cyan(),
        format!("[{}]", market_phase).bold()
    );
    eline!(
        "{}",
        "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".dimmed()
    );

    let q_display = if question.len() > 55 {
        format!("{}...", &question[..52])
    } else {
        question.to_string()
    };
    eline!("  {}", q_display.italic());
    eline!();

    // Price row
    let change = spot - open;
    let change_pct = if open > 0.0 {
        change / open * 100.0
    } else {
        0.0
    };
    let spot_colored = if change >= 0.0 {
        format!("${:.2}", spot).green().bold()
    } else {
        format!("${:.2}", spot).red().bold()
    };

    eline!("  {:22} {}", "Live BTC price:".dimmed(), spot_colored);

    if open > 0.0 {
        eline!(
            "  {:22} {}",
            "Candle open:".dimmed(),
            format!("${:.2}", open).yellow().bold()
        );
        let arrow = if change >= 0.0 { "▲" } else { "▼" };
        let delta_str = format!("{} {:+.2} ({:+.3}%)", arrow, change, change_pct);
        let delta_colored = if change >= 0.0 {
            delta_str.green()
        } else {
            delta_str.red()
        };
        eline!("  {:22} {}", "Move so far:".dimmed(), delta_colored);
    } else {
        eline!("  {:22} {}", "Candle open:".dimmed(), "waiting...".dimmed());
        eline!("  {:22} {}", "Move so far:".dimmed(), "—".dimmed());
    }
    eline!();

    // Time remaining
    let mins = secs_to_close / 60;
    let secs = secs_to_close % 60;
    let time_colored = if secs_to_close < 90 {
        format!("{:01}m {:02}s", mins, secs).red().bold()
    } else if secs_to_close < 180 {
        format!("{:01}m {:02}s", mins, secs).yellow().bold()
    } else {
        format!("{:01}m {:02}s", mins, secs).green().bold()
    };
    eline!("  {:22} {}", "Time to close:".dimmed(), time_colored);
    eline!(
        "  {:22} {}ms",
        "Feed lag:".dimmed(),
        if lag_ms < 50 {
            format!("{lag_ms}").green()
        } else if lag_ms < 150 {
            format!("{lag_ms}").yellow()
        } else {
            format!("{lag_ms}").red()
        }
    );
    eline!();

    // Probability table
    eline!("{}", "  PROBABILITY ESTIMATE".bold());
    eline!(
        "  {}",
        "─────────────────────────────────────────────".dimmed()
    );
    eline!(
        "  {:10} {:>12} {:>12} {:>12}",
        "",
        "Fair (model)",
        "Market bid",
        "Market ask"
    );

    eline!(
        "  {:10} {:>12} {:>12} {:>12}  {}",
        "UP".green().bold(),
        format!("{:.1}¢", fair_up * 100.0).green(),
        format!("{:.1}¢", up_book.best_bid.to_f64().unwrap_or(0.0) * 100.0),
        format!("{:.1}¢", up_book.best_ask.to_f64().unwrap_or(1.0) * 100.0),
        edge_label(fair_up - up_book.best_ask.to_f64().unwrap_or(1.0)),
    );
    eline!(
        "  {:10} {:>12} {:>12} {:>12}  {}",
        "DOWN".red().bold(),
        format!("{:.1}¢", fair_down * 100.0).red(),
        format!("{:.1}¢", down_book.best_bid.to_f64().unwrap_or(0.0) * 100.0),
        format!("{:.1}¢", down_book.best_ask.to_f64().unwrap_or(1.0) * 100.0),
        edge_label(fair_down - down_book.best_ask.to_f64().unwrap_or(1.0)),
    );

    eline!();
    eline!(
        "{}",
        "━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━".dimmed()
    );
}

fn edge_label(edge: f64) -> colored::ColoredString {
    if edge > 0.05 {
        format!("STRONG EDGE +{:.1}¢", edge * 100.0).green().bold()
    } else if edge > 0.02 {
        format!("edge +{:.1}¢", edge * 100.0).yellow()
    } else if edge > 0.0 {
        format!("thin +{:.1}¢", edge * 100.0).dimmed()
    } else {
        format!("no edge {:.1}¢", edge * 100.0).dimmed()
    }
}

pub fn print_market_switch(old_question: &str, new_question: &str) {
    // Reset so the next render_dashboard call starts fresh below this output
    FIRST_RENDER.store(true, std::sync::atomic::Ordering::Relaxed);

    println!();
    println!("  {} candle resolved", "✓".green().bold());
    println!("  {} {}", "old:".dimmed(), old_question);
    println!("  {} {}", "new:".dimmed(), new_question);
    println!();
}
