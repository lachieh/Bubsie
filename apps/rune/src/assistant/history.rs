//! Private, read-only journal operations. The model never supplies dates, identities or results.
use super::{Details, Event, Feed, Instant, Kind, Log, TimeDelta, Tz, Uuid, boundary, duration};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Source {
    Latest(Kind, usize),
    Period(Instant, Instant),
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Operation {
    Latest,
    Previous,
    Next,
    Count,
    Duration,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Subject {
    Soiled,
    Wet,
    Diaper,
    Feed,
    Bottle,
    Nursing,
    Sleep,
    Pump,
}

impl Subject {
    fn kind(self) -> Kind {
        match self {
            Self::Soiled | Self::Wet | Self::Diaper => Kind::Diaper,
            Self::Feed | Self::Bottle | Self::Nursing => Kind::Feed,
            Self::Sleep => Kind::Sleep,
            Self::Pump => Kind::Pump,
        }
    }

    fn matches(self, event: &Event) -> bool {
        match (self, &event.details) {
            (Self::Soiled, Details::Diaper { soiled, .. }) => *soiled,
            (Self::Wet, Details::Diaper { wet, .. }) => *wet,
            (Self::Bottle, Details::Feed { feed, .. }) => {
                matches!(feed, Feed::Bottle { .. } | Feed::Formula { .. })
            }
            (Self::Nursing, Details::Feed { feed, .. }) => matches!(feed, Feed::Breast { .. }),
            (Self::Diaper | Self::Feed | Self::Sleep | Self::Pump, _) => {
                event.kind() == self.kind()
            }
            _ => false,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Soiled => "dirty diaper",
            Self::Wet => "wet diaper",
            Self::Diaper => "diaper change",
            Self::Feed => "feed",
            Self::Bottle => "bottle",
            Self::Nursing => "nursing session",
            Self::Sleep => "sleep",
            Self::Pump => "pumping session",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    subject: Subject,
    id: Uuid,
    at: Instant,
    end: Option<Instant>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Query {
    operation: Operation,
    subject: Subject,
    period: String,
    zone: String,
    anchor: Option<Anchor>,
    as_of: Option<Instant>,
}

pub(crate) struct Lookup {
    query: Query,
    now: Instant,
    zone: Tz,
    pub source: Source,
    label: String,
}

const OUTDATED: &str = "The earlier entry changed. Ask again to check the latest logs.";
const INVALID: &str = "I couldn’t verify that lookup. Try one care question.";
const TOO_MANY: &str = "I couldn’t check the whole history. Try a shorter time period.";

impl Lookup {
    pub fn parse(value: &str, clock: Instant) -> Result<Self, &'static str> {
        let query: Query = serde_json::from_str(value).map_err(|_| INVALID)?;
        let now = query.as_of.unwrap_or(clock);
        if now > clock || clock - now > TimeDelta::seconds(90) {
            return Err(OUTDATED);
        }
        let zone: Tz = query.zone.parse().map_err(|_| INVALID)?;
        let today = now.with_timezone(&zone).date_naive();
        let midnight = |date| boundary(zone, date, 0).map_err(|_| INVALID);
        let end = now + TimeDelta::milliseconds(1);
        let (source, label) = match (query.operation, query.period.as_str(), &query.anchor) {
            (Operation::Previous, "all", Some(a)) if a.subject == query.subject && a.at <= now => {
                (Source::Latest(query.subject.kind(), 64), String::new())
            }
            (Operation::Next, "all", Some(a))
                if a.at <= now && now - a.at <= TimeDelta::days(90) =>
            {
                (
                    Source::Period(a.at - TimeDelta::milliseconds(1), end),
                    String::new(),
                )
            }
            (Operation::Next | Operation::Previous, _, _) | (_, _, Some(_)) => return Err(INVALID),
            (Operation::Duration, _, _) if query.subject != Subject::Sleep => return Err(INVALID),
            (Operation::Duration, "all", _) => return Err(INVALID),
            (_, "all", _) => (Source::Latest(query.subject.kind(), 64), String::new()),
            (_, "today", _) => (Source::Period(midnight(today)?, end), " today".into()),
            (_, "yesterday", _) => (
                Source::Period(
                    midnight(today.pred_opt().ok_or(INVALID)?)?,
                    midnight(today)?,
                ),
                " yesterday".into(),
            ),
            (_, period, _) => {
                let (n, unit) = period
                    .split_at_checked(period.len().saturating_sub(1))
                    .ok_or(INVALID)?;
                let n: i64 = n.parse().map_err(|_| INVALID)?;
                let (span, noun) = match (n, unit) {
                    (1..=31, "d") => (TimeDelta::days(n), "day"),
                    (1..=168, "h") => (TimeDelta::hours(n), "hour"),
                    _ => return Err(INVALID),
                };
                (
                    Source::Period(now - span, end),
                    format!(" in the last {}", super::count(n as usize, noun)),
                )
            }
        };
        Ok(Self {
            query,
            now,
            zone,
            source,
            label,
        })
    }

    /// A full page cannot establish absence, or whether an older pending edit is the latest.
    /// Expand the filtered search until it covers the answer. Never report a partial count.
    pub fn expand(&mut self, page: &[Event], visible: &[Event]) -> Result<bool, &'static str> {
        let Source::Latest(kind, limit) = self.source else {
            return Ok(false);
        };
        if page.len() < limit {
            return Ok(false);
        }
        let cutoff = page.iter().map(|e| e.started_at).min().ok_or(INVALID)?;
        if self.query.operation != Operation::Count
            && visible
                .iter()
                .any(|e| e.started_at > cutoff && self.matches(e))
        {
            return Ok(false);
        }
        if limit >= 16_384 {
            return Err(TOO_MANY);
        }
        self.source = Source::Latest(kind, limit * 4);
        Ok(true)
    }

    fn matches(&self, e: &Event) -> bool {
        if e.started_at > self.now || !self.query.subject.matches(e) {
            return false;
        }
        if let Some(a) = &self.query.anchor {
            return match self.query.operation {
                Operation::Previous => e.started_at < a.at,
                Operation::Next => e.started_at > a.at && e.started_at >= a.end.unwrap_or(a.at),
                _ => false,
            };
        }
        match self.source {
            Source::Period(start, end) => e.started_at >= start && e.started_at < end,
            Source::Latest(..) => true,
        }
    }

    pub fn answer(
        &self,
        baby: &super::Baby,
        entries: &[Event],
        caller: Uuid,
        ounces: bool,
    ) -> Result<Value, &'static str> {
        let log = Log {
            babies: std::slice::from_ref(baby),
            caller,
            entries,
            now: self.now,
            zone: self.zone,
            ounces,
        };
        let mut rows: Vec<_> = entries
            .iter()
            .filter(|e| e.baby_id == baby.id && e.started_at <= self.now)
            .collect();
        rows.sort_unstable_by_key(|e| (e.started_at, e.created_at, e.id));
        if let Some(a) = &self.query.anchor
            && !rows.iter().any(|e| {
                e.id == a.id
                    && a.subject.matches(e)
                    && e.started_at == a.at
                    && e.effective_end() == a.end
            })
        {
            return Err(OUTDATED);
        }
        let name = &baby.name;
        let subject = self.query.subject;
        let noun = subject.label();
        let period = &self.label;
        let when = |t: Instant| {
            let local = t.with_timezone(&self.zone);
            let pattern = if local.date_naive() == self.now.with_timezone(&self.zone).date_naive() {
                "at %-I:%M %p"
            } else {
                "on %b %-d, %Y at %-I:%M %p"
            };
            local.format(pattern).to_string()
        };
        let mut result = json!({"asOf": self.now});
        let mut matches = rows.iter().copied().filter(|e| self.matches(e));
        let spoken = match self.query.operation {
            Operation::Count => {
                let n = matches.count();
                result["metric"] = json!(n);
                format!("{} recorded for {name}{period}.", super::count(n, noun))
            }
            Operation::Duration => {
                let Source::Period(start, end) = self.source else {
                    return Err(INVALID);
                };
                let seconds = log.summary(&rows, start, end, None, false).sleep_seconds;
                result["metric"] = json!(seconds);
                format!("{name} slept for {}{period}.", duration(seconds))
            }
            op => {
                let event = if op == Operation::Next {
                    matches.next()
                } else {
                    matches.next_back()
                };
                let adjective = if op == Operation::Previous {
                    "previous"
                } else {
                    "last"
                };
                if let Some(e) = event {
                    result["anchor"] = json!(Anchor {
                        subject,
                        id: e.id,
                        at: e.started_at,
                        end: e.effective_end()
                    });
                    let at = when(e.started_at);
                    if let Some(a) = &self.query.anchor
                        && op == Operation::Next
                    {
                        let elapsed =
                            duration((e.started_at - a.end.unwrap_or(a.at)).num_seconds());
                        let boundary = if a.end.is_some_and(|end| end > a.at) {
                            "ended"
                        } else {
                            "started"
                        };
                        format!(
                            "{name}’s next {noun} started {at}, {elapsed} after the {} {boundary}.",
                            a.subject.label()
                        )
                    } else {
                        let amount = e
                            .details
                            .amount()
                            .and_then(|v| u64::try_from(v).ok())
                            .map(|v| format!(", {}", log.volume(v)))
                            .unwrap_or_default();
                        format!("{name}’s {adjective} {noun}{period} was {at}{amount}.")
                    }
                } else if let Some(a) = &self.query.anchor {
                    let relation = if op == Operation::Next {
                        "after"
                    } else {
                        "before"
                    };
                    format!(
                        "No {noun} recorded for {name} {relation} the {} {}.",
                        a.subject.label(),
                        when(a.at)
                    )
                } else {
                    format!("No {noun} recorded for {name}{period}.")
                }
            }
        };
        result["spoken"] = json!(spoken);
        Ok(result)
    }
}
