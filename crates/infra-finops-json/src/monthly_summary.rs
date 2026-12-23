//! Narrow owner-only view of an independently verified personal monthly summary.
//! Never mix it with the legacy detail totals, or serialize provider rows here.
use crate::adapter::Date;
use crate::wire::GitHubContext;
use serde::{Deserialize, de::IgnoredAny};
use serde_json::value::RawValue;
use serde_json::{Number, Value, json};
use std::collections::BTreeMap;

const MAX_GROUPS: usize = 256;
const SCALE: u128 = 1_000_000_000_000_000_000;
const MAX_UNITS: u128 = 9_007_199_254_740_991 * SCALE;

// Typed fields reject duplicate identity, period and monetary keys instead
// of accepting the last occurrence (the legacy diagnostic is not a proof).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceSummary<'a> {
    user: String,
    time_period: SourcePeriod,
    organization: Option<IgnoredAny>,
    enterprise: Option<IgnoredAny>,
    repository: Option<IgnoredAny>,
    repository_name: Option<IgnoredAny>,
    #[serde(borrow)]
    usage_items: Vec<SourceRow<'a>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourcePeriod {
    year: u16,
    month: u8,
    day: Option<IgnoredAny>,
    hour: Option<IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceRow<'a> {
    product: String,
    sku: String,
    unit_type: String,
    #[serde(borrow)]
    gross_quantity: &'a RawValue,
    #[serde(borrow)]
    gross_amount: &'a RawValue,
    #[serde(borrow)]
    discount_amount: &'a RawValue,
    #[serde(borrow)]
    net_amount: &'a RawValue,
}

// Sum the provider's decimal quantities and amounts on a bounded scale, not
// with the eight-place display rounding of the legacy report. Unsupported or
// non-representable numbers invalidate the view; they do not become zero.
#[derive(Clone, Copy, Default)]
struct Units(u128);

impl Units {
    fn read(s: &str) -> Option<Self> {
        let (mantissa, exponent) = match s.split_once(['e', 'E']) {
            Some((m, e)) => (m, e.parse::<i32>().ok()?),
            None => (s, 0),
        };
        let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = format!("{integer}{fraction}");
        if !digits.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let significant = digits.trim_end_matches('0');
        if significant.is_empty() {
            return Some(Self(0));
        }
        let places = 18_i32
            .checked_add(exponent)?
            .checked_sub(i32::try_from(fraction.len()).ok()?)?
            .checked_add(i32::try_from(digits.len() - significant.len()).ok()?)?;
        let value = significant
            .parse::<u128>()
            .ok()?
            .checked_mul(10_u128.checked_pow(u32::try_from(places).ok()?)?)?;
        (value <= MAX_UNITS).then_some(Self(value))
    }

    fn add(&mut self, value: Self) -> Option<()> {
        self.0 = self.0.checked_add(value.0)?;
        (self.0 <= MAX_UNITS).then_some(())
    }

    fn json(self) -> Option<Value> {
        let text = format!("{}.{:018}", self.0 / SCALE, self.0 % SCALE);
        let value = text.parse::<f64>().ok()?;
        let n = Number::from_f64(value)?;
        // JS consumers use binary64; a decimal that cannot round-trip must
        // not be silently altered on the boundary.
        (Self::read(&n.to_string())?.0 == self.0).then_some(Value::Number(n))
    }
}

fn safe_label(raw: &str) -> bool {
    !raw.is_empty()
        && raw.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}') == raw
        && raw.encode_utf16().count() <= 200
        && !raw.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 24
        || !b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            23 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
    {
        return false;
    }
    let date = Date::new(
        s[..4].parse().unwrap_or(0),
        s[5..7].parse().unwrap_or(0),
        s[8..10].parse().unwrap_or(0),
    );
    date.is_ok() && &s[11..13] < "24" && &s[14..16] < "60" && &s[17..19] < "60"
}

pub(super) fn project(
    c: &GitHubContext<'_>,
    endpoint: &Value,
    body: &[u8],
    link: Option<&str>,
) -> Option<Value> {
    let account = c.username;
    let period = format!("{:04}-{:02}", c.year, c.month);
    // This is the existing row-wise check, not arithmetic on rounded group totals.
    // A disagreement is evidence about the source; never derive one amount from another.
    let amounts_reconcile = endpoint["data"]["amounts_reconcile"].as_bool()?;
    if endpoint["status"] != "ok"
        // A fixed single GET cannot prove completeness even if only a
        // previous/last page is linked. The v1 preview remains unchanged.
        || link.is_some_and(|value| !value.trim().is_empty())
        || !timestamp(c.collected_at)
        || c.collected_at.get(..7)? < period.as_str()
        || !crate::adapter::valid_login(account)
        || (!c.secret.is_empty() && account.contains(c.secret))
    {
        return None;
    }
    // Read numeric lexemes, not f64 projections: a subnormal decimal must
    // not underflow to an apparently genuine zero. RawValue affects only this
    // DTO; all other JSON consumers keep their original number semantics.
    let source: SourceSummary<'_> = serde_json::from_slice(body).ok()?;
    if !source.user.eq_ignore_ascii_case(account)
        || source.time_period.year != c.year
        || source.time_period.month != c.month
        || source.time_period.day.is_some()
        || source.time_period.hour.is_some()
        || source.organization.is_some()
        || source.enterprise.is_some()
        || source.repository.is_some()
        || source.repository_name.is_some()
        || source.usage_items.is_empty()
        || source.usage_items.len() > super::MAX_ROWS
    {
        return None;
    }
    let mut groups = BTreeMap::<[String; 3], [Units; 4]>::new();
    let mut totals = [Units::default(); 3];
    for row in source.usage_items {
        let labels = [row.product, row.sku, row.unit_type];
        if labels
            .iter()
            .any(|label| !safe_label(label) || (!c.secret.is_empty() && label.contains(c.secret)))
        {
            return None;
        }
        let group = groups.entry(labels).or_default();
        group[0].add(Units::read(row.gross_quantity.get())?)?;
        let amounts = [
            Units::read(row.gross_amount.get())?,
            Units::read(row.discount_amount.get())?,
            Units::read(row.net_amount.get())?,
        ];
        for (i, value) in amounts.into_iter().enumerate() {
            group[i + 1].add(value)?;
            totals[i].add(value)?;
        }
        if groups.len() > MAX_GROUPS {
            return None;
        }
    }
    let groups = groups
        .into_iter()
        .map(|([product, sku, unit_type], v)| {
            Some(
                json!({"product":product,"sku":sku,"unit_type":unit_type,"quantity":v[0].json()?,
            "gross_amount":v[1].json()?,"discount_amount":v[2].json()?,"net_amount":v[3].json()?}),
            )
        })
        .collect::<Option<Vec<_>>>()?;
    Some(json!({
        "schema_version":1,"source":"github_usage_summary","scope":"personal_account",
        "account":account,"period":period,"collected_at":c.collected_at,"groups":groups,
        "gross_amount":totals[0].json()?,"discount_amount":totals[1].json()?,"net_amount":totals[2].json()?,
        "currency":null,"amounts_reconcile":amounts_reconcile
    }))
}
