//! Advisory comparisons only. RawProf supplies every coordinate; the header
//! is neither a calibration nor evidence for how a stored profile was made.
use super::{Item, item};
use roxmltree::Node;

fn unique<'a, 'b>(n: Node<'a, 'b>, key: &str) -> Option<Node<'a, 'b>> {
    let mut fields = n.children().filter(|c| c.has_tag_name(key));
    let first = fields.next()?;
    fields.next().is_none().then_some(first)
}

fn text<'a>(n: Node<'a, '_>, key: &str) -> Option<&'a str> {
    let leaf = unique(n, key)?;
    let mut parts = leaf.children();
    let value = parts.next()?;
    if !value.is_text() || parts.next().is_some() {
        return None;
    }
    value.text().map(str::trim)
}

// Unit in the last displayed decimal place, including scientific notation.
// Only used on tokens already parsed as finite numbers.
fn resolution(s: &str) -> Option<f64> {
    if s.len() > 64 {
        return None;
    }
    let (mantissa, exponent) = match s.split_once(['e', 'E']) {
        Some((m, e)) => (m, e.parse::<i32>().ok()?),
        None => (s, 0),
    };
    let decimals = mantissa.split_once('.').map_or(0, |(_, d)| d.len() as i32);
    let places = exponent.checked_sub(decimals)?;
    (-307..=2).contains(&places).then(|| 10f64.powi(places))
}

fn nominal(n: Node<'_, '_>, key: &str) -> Option<(f64, f64)> {
    let s = text(n, key)?;
    let v = s.parse::<f64>().ok()?;
    (0. ..=180.)
        .contains(&v)
        .then_some((v, resolution(s)? / 2.))
}

fn median(values: &mut [f64]) -> f64 {
    *values
        .select_nth_unstable_by(values.len() / 2, f64::total_cmp)
        .1
}

pub(super) fn warnings(node: Node<'_, '_>, x: &[f64]) -> Vec<Item> {
    let mut notes = Vec::new();
    let Some(scan) = unique(node, "DataHeader").and_then(|h| unique(h, "ScanInformation")) else {
        return notes;
    };
    let unit = text(scan, "PositionUnit")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(unit.as_str(), "deg" | "degree" | "degrees" | "°")
        || x.len() < 2
        || x.iter().any(|v| !(0. ..180.).contains(v))
        || x.windows(2).any(|p| p[0] >= p[1])
    {
        return notes;
    }
    let range = nominal(scan, "Start")
        .zip(nominal(scan, "Stop"))
        .filter(|((a, _), (b, _))| a < b);
    // The misspelling is the actual versioned archive tag.
    let fixed =
        text(scan, "UnequalySpaced").is_some_and(|s| s.eq_ignore_ascii_case("false") || s == "0");
    let step = nominal(scan, "Step").filter(|(v, _)| fixed && *v > 0.);
    if range.is_none() && step.is_none() {
        return notes;
    }

    let Some(points) = unique(node, "RawProf")
        .and_then(|r| unique(r, "Profile"))
        .and_then(|p| text(p, "Points"))
    else {
        return notes;
    };
    // Adjacent differences can differ by one displayed unit on a rounded grid.
    // Use typical precision so isolated integers / omitted trailing zeros do not
    // define the precision of the entire scan.
    let Some(mut units) = points
        .lines()
        .filter_map(|row| row.split_whitespace().next())
        .map(resolution)
        .collect::<Option<Vec<_>>>()
    else {
        return notes;
    };
    if units.len() != x.len() {
        return notes;
    }
    let first_unit = units[0];
    let last_unit = units[units.len() - 1];
    let grid_unit = median(&mut units);
    let mut dx: Vec<_> = x.windows(2).map(|p| p[1] - p[0]).collect();
    let last_dx = dx[dx.len() - 1];
    let typical = median(&mut dx);
    let last = x[x.len() - 1];
    let eps = 64. * f64::EPSILON * last.max(1.);
    if let Some(((start, start_tol), (stop, stop_tol))) = range {
        // A nominal stop may be just beyond the last reachable sample.
        let allowance = step.map_or(0., |(v, t)| v + t).max(last_dx).max(typical) + grid_unit;
        let end_tol = stop_tol + last_unit / 2. + eps;
        if (start - x[0]).abs() > start_tol + first_unit / 2. + eps
            || last - stop > end_tol
            || stop - last > allowance + end_tol
        {
            notes.push(item(
                "MeasuredProfile/DataHeader/ScanInformation/Range",
                "archive",
                "rmrs.headerRangeInfo",
            ));
        }
    }
    // Require at least 90% of increments near the median. Isolated gaps
    // don't obscure a mismatch; a mixed grid doesn't imply a fixed step.
    let clustered = dx
        .iter()
        .filter(|d| (**d - typical).abs() <= grid_unit + eps)
        .count();
    if let Some((declared, tol)) = step
        && (declared - typical).abs() > tol + grid_unit + eps
        && clustered * 10 >= dx.len() * 9
    {
        notes.push(item(
            "MeasuredProfile/DataHeader/ScanInformation/Step",
            "archive",
            "rmrs.headerStepInfo",
        ));
    }
    notes
}

// Respect the existing 256-entry RmrslnRecord limit without changing any
// previous report entry, including the independent DataCount warning.
pub(super) fn append(report: &mut Vec<Item>, notes: Vec<Item>) {
    report.extend(
        notes
            .into_iter()
            .take(256usize.saturating_sub(report.len())),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_messages_never_displace_existing_reports_at_the_record_limit() {
        for n in 254..=256 {
            let mut rows = (0..n)
                .map(|_| item("existing", "archive", "old"))
                .collect::<Vec<_>>();
            let notes = vec![
                item("range", "archive", "first"),
                item("step", "archive", "second"),
            ];
            append(&mut rows, notes);
            assert_eq!(rows.len(), 256);
            assert!(rows[..n].iter().all(|r| r.path == "existing"));
            if n < 256 {
                assert_eq!(rows[n].path, "range");
            }
        }
    }
}
