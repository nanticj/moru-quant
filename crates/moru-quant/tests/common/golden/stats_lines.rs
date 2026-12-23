//! Golden lines of the `stats` return statistics and matrices.

use std::error::Error as StdError;

use moru_quant::stats::{
    self, CovarianceMatrix, ReturnKind, Returns, SharpeEstimate, SharpeFigures, Trials,
};

use super::super::rng::Rng;
use super::{SERIES, SERIES_LENGTH, error_line, line, result_line};

/// Every `stats` function of return series that `golden.rs` does not leave
/// out, over made-up series of both kinds, including one with a total loss.
pub(super) fn stats_lines(rng: &mut Rng) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut out = Vec::new();
    let mut series: Vec<(ReturnKind, Vec<f64>)> = (0..SERIES)
        .map(|i| {
            let kind = if i % 2 == 0 {
                ReturnKind::Simple
            } else {
                ReturnKind::Log
            };
            let drift = rng.uniform(-0.002, 0.004);
            let values = (0..SERIES_LENGTH)
                .map(|_| drift + rng.uniform(-0.05, 0.05))
                .collect();
            (kind, values)
        })
        .collect();
    series.push((ReturnKind::Simple, vec![0.1, -1.0, 0.2, 0.05]));
    series.push((ReturnKind::Log, vec![0.001; 4]));
    for (kind, values) in &series {
        let returns = Returns::new(values, *kind)?;
        let v = values.as_slice();
        out.push(line("stats_mean", v, &[stats::mean(&returns)]));
        out.push(line("stats_std_dev", v, &[stats::std_dev(&returns)]));
        out.push(result_line("stats_skewness", v, stats::skewness(&returns)));
        out.push(result_line(
            "stats_excess_kurtosis",
            v,
            stats::excess_kurtosis(&returns),
        ));
        out.push(result_line(
            "stats_sharpe",
            v,
            stats::sharpe_ratio(&returns),
        ));
        out.push(result_line(
            "stats_psr",
            v,
            stats::probabilistic_sharpe_ratio(&returns, 0.02),
        ));
        out.push(result_line(
            "stats_sortino",
            v,
            stats::sortino_ratio(&returns),
        ));
        let drawdown = stats::drawdown(&returns);
        out.push(format!(
            "{} {}",
            line("stats_drawdown", v, &[drawdown.max]),
            drawdown.max_duration
        ));
        out.push(result_line(
            "stats_calmar",
            v,
            stats::calmar_ratio(&returns, 252.0),
        ));
        out.push(line("stats_hit_rate", v, &[stats::hit_rate(&returns)]));
    }
    for periods in [12.0, 252.0] {
        let x = rng.uniform(-0.5, 0.5);
        let inputs = [x, periods];
        out.push(result_line(
            "stats_annualize_mean",
            &inputs,
            stats::annualize_mean(x, periods),
        ));
        out.push(result_line(
            "stats_annualize_ratio",
            &inputs,
            stats::annualize_ratio(x, periods),
        ));
    }
    for count in [1_usize, 7, 1000, 1 << 40] {
        let variance = rng.log_uniform(1e-5, 1.0);
        let trials = Trials::new(count, variance)?;
        // Sharpe ratios and lengths where the result is not saturated at 0
        // or 1.
        // Field initializers run in the order written, so the draws keep
        // their order.
        let estimate = SharpeEstimate::new(SharpeFigures {
            sharpe: rng.uniform(0.0, 0.3),
            count: 20 + usize::try_from(rng.below(200))?,
            skewness: rng.uniform(-1.0, 1.0),
            excess_kurtosis: rng.uniform(1.0, 10.0),
        })?;
        let inputs = [
            variance,
            estimate.sharpe(),
            estimate.skewness(),
            estimate.excess_kurtosis(),
        ];
        out.push(format!(
            "{} {count} {}",
            result_line(
                "stats_expected_maximum_sharpe",
                &inputs,
                Ok(stats::expected_maximum_sharpe(&trials)),
            ),
            estimate.count()
        ));
        out.push(format!(
            "{} {count} {}",
            result_line(
                "stats_dsr",
                &inputs,
                stats::deflated_sharpe_ratio(&estimate, &trials),
            ),
            estimate.count()
        ));
    }
    out.extend(matrix_lines(&series)?);
    for (kind, values) in &series {
        let returns = Returns::new(values, *kind)?;
        for tail in [0.01, 0.05, 0.6] {
            let risk = stats::historical_tail_risk(&returns, tail)?;
            out.push(line(
                "stats_historical_tail_risk",
                &[tail],
                &[risk.value_at_risk(), risk.expected_shortfall()],
            ));
        }
        for tail in [0.01, 0.05, 0.6] {
            let name = "stats_cornish_fisher_tail_risk";
            out.push(match stats::cornish_fisher_tail_risk(&returns, tail) {
                Ok(risk) => line(
                    name,
                    &[tail],
                    &[risk.value_at_risk(), risk.expected_shortfall()],
                ),
                Err(error) => error_line(name, &[tail], &error),
            });
        }
        let mut leverage = vec![0.0; returns.values().len()];
        let config = stats::VolatilityTarget {
            decay: 0.94,
            target: 0.01,
            max_leverage: 3.0,
        };
        stats::volatility_target_leverage(&returns, &config, &mut leverage)?;
        out.push(line(
            "stats_volatility_target_leverage",
            &[0.94, 0.01, 3.0],
            &leverage,
        ));
    }
    Ok(out)
}

/// The covariance and correlation matrices of the first four random series
/// as one panel; the inputs are those series, already in `stats_mean`'s
/// lines, so each line states only the decay.
fn matrix_lines(series: &[(ReturnKind, Vec<f64>)]) -> Result<Vec<String>, Box<dyn StdError>> {
    let panel = series
        .iter()
        .take(4)
        .map(|(kind, values)| Returns::new(values, *kind))
        .collect::<Result<Vec<_>, _>>()?;
    let mut matrix = vec![0.0; panel.len() * panel.len()];
    let mut out = Vec::new();
    stats::covariance(&panel, &mut matrix)?;
    out.push(line("stats_covariance", &[], &matrix));
    stats::correlation(&panel, &mut matrix)?;
    out.push(line("stats_correlation", &[], &matrix));
    let intensity = stats::ledoit_wolf(&panel, &mut matrix)?;
    out.push(line("stats_ledoit_wolf", &[intensity], &matrix));
    let covariance = CovarianceMatrix::new(&matrix, panel.len())?;
    let mut weights = vec![0.0; panel.len()];
    stats::inverse_volatility(&covariance, &mut weights)?;
    out.push(line("stats_inverse_volatility", &[], &weights));
    stats::equal_risk_contribution(&covariance, stats::DEFAULT_ERC_MAX_SWEEPS, &mut weights)?;
    out.push(line("stats_equal_risk_contribution", &[], &weights));
    stats::hierarchical_risk_parity(&covariance, &mut weights)?;
    out.push(line("stats_hierarchical_risk_parity", &[], &weights));
    for decay in [0.0, 0.94, 1.0] {
        stats::ewma_covariance(&panel, decay, &mut matrix)?;
        out.push(line("stats_ewma_covariance", &[decay], &matrix));
        stats::ewma_correlation(&panel, decay, &mut matrix)?;
        out.push(line("stats_ewma_correlation", &[decay], &matrix));
    }
    Ok(out)
}
