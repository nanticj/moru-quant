//! Reading reference-vector files (`docs/design/architecture.md#verification`).

use std::error::Error as StdError;

/// The tolerance a vector file states on its header line
/// `# tolerance: <kind> <value> on <output>`, for that `kind` (`absolute` or
/// `relative`) and `output`.
pub(crate) fn tolerance(text: &str, kind: &str, output: &str) -> Result<f64, Box<dyn StdError>> {
    let prefix = format!("# tolerance: {kind} ");
    let suffix = format!(" on {output}");
    let value = text
        .lines()
        .filter_map(|l| l.strip_prefix(prefix.as_str()))
        .find_map(|l| l.strip_suffix(suffix.as_str()))
        .ok_or(format!("no `{kind}` tolerance line on `{output}`"))?;
    Ok(value.parse()?)
}
