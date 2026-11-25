//! The active alerts of NWS for a place, and how their answer is read into
//! the alert model.
//!
//! One request gives every active alert for the point. Its answer is read
//! leniently, item by item: an item that is not a warning of its own, such
//! as a test message or a withdrawal, is left out, and a field that does
//! not read falls back to another field or to nothing. Only an answer that
//! has no list of items at all is a data error, so that one broken field
//! never hides a warning.

use super::request::{Kind, ORIGIN, Requests};
use crate::cache::MemoryCache;
use crate::http::Transport;
use crate::provider::alerts::{Alert, AlertList, Level};
use crate::provider::{Answer, Place, ProviderError};
use crate::time::{Time, parse_iso};
use serde_json::{Map, Value};

/// The URL of the alert request for a place: the place text as the one
/// query parameter, its comma sent as it is.
pub fn alerts_url(place: &Place) -> String {
    format!("{ORIGIN}/alerts/active?point={}", place.text)
}

/// Gives the alerts of a place at `now`, asking for them unless the kept
/// answer is still fresh. An answer that does not read is not kept, so it
/// cannot replace the last good one.
pub fn fetch(
    transport: &dyn Transport,
    cache: &mut MemoryCache,
    place: &Place,
    now: Time,
) -> Result<AlertList, ProviderError> {
    let mut requests = Requests {
        transport: Some(transport),
        cache,
        now,
    };
    let answer = requests.get(Kind::Alerts, &alerts_url(place))?;
    read(&answer)
}

/// The alert list of the kept answer of a place, fresh or not.
pub fn cached(cache: &MemoryCache, place: &Place) -> Option<AlertList> {
    let kept = cache.get(&alerts_url(place))?;
    read(&kept.answer()).ok()
}

/// Checks that a body reads as an alert answer: a JSON object with a list
/// of items. The items themselves are never a reason to refuse it.
pub fn check(body: &[u8]) -> Result<(), ProviderError> {
    features(body).map(drop)
}

fn features(body: &[u8]) -> Result<Vec<Value>, ProviderError> {
    let data = |what: &str| ProviderError::Data(format!("alerts: {what}"));
    let value: Value = serde_json::from_slice(body).map_err(|_| data("not JSON"))?;
    let Value::Object(mut object) = value else {
        return Err(data("not an object"));
    };
    match object.remove("features") {
        Some(Value::Array(items)) => Ok(items),
        _ => Err(data("no list of features")),
    }
}

/// Reads an alert answer into its alert list, with the times of the answer.
pub fn read(answer: &Answer) -> Result<AlertList, ProviderError> {
    let items = features(&answer.body)?;
    let alerts = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| alert(index + 1, item))
        .collect();
    Ok(AlertList {
        fetched_at: answer.fetched_at,
        fresh_until: answer.fresh_until,
        alerts,
    })
}

/// The message types that are no warning of their own: a withdrawal of an
/// earlier alert, a receipt, and a report of an error in an earlier one.
/// Any other type, or none, is kept, so that no warning is lost to a type
/// that is not known here.
const NOT_A_WARNING: [&str; 3] = ["Cancel", "Ack", "Error"];

static ABSENT: Value = Value::Null;

/// The alert of one item, counted from 1 in the answer, or nothing when
/// the item is left out: when it is not an object, has no object of
/// properties, is not an actual alert (a test, an exercise, a system
/// message or a draft), or is one of the message types above.
fn alert(count: usize, item: &Value) -> Option<Alert> {
    let item = item.as_object()?;
    let properties = item.get("properties")?.as_object()?;
    let field = |name: &str| properties.get(name).unwrap_or(&ABSENT);
    if field("status").as_str() != Some("Actual") {
        return None;
    }
    if field("messageType")
        .as_str()
        .is_some_and(|kind| NOT_A_WARNING.contains(&kind))
    {
        return None;
    }
    Some(Alert {
        id: one_line(field("id"))
            .or_else(|| one_line(member(item, "id")))
            .unwrap_or_else(|| format!("alert-{count}")),
        title: one_line(field("event"))
            .or_else(|| one_line(field("headline")))
            .unwrap_or_else(|| "Weather alert".to_owned()),
        level: level(field("severity")),
        start: alert_time(field("onset")).or_else(|| alert_time(field("effective"))),
        // NWS gives the end of the event in `ends` and the end of the
        // message in `expires`; only the first is the end of the event.
        end: alert_time(field("ends")),
        expires: alert_time(field("expires")),
        sent: alert_time(field("sent")),
        headline: one_line(field("headline")),
        description: paragraphs(field("description")),
        instruction: paragraphs(field("instruction")),
        area: one_line(field("areaDesc")),
        sender: one_line(field("senderName")),
    })
}

fn member<'a>(object: &'a Map<String, Value>, name: &str) -> &'a Value {
    object.get(name).unwrap_or(&ABSENT)
}

/// A string with spaces, tabs, carriage returns and line feeds removed at
/// both ends; an empty result, or a value that is not a string, gives
/// nothing.
fn one_line(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim_matches([' ', '\t', '\r', '\n']);
    (!text.is_empty()).then(|| text.to_owned())
}

/// The level of a severity: one of the four named levels in any letter
/// case, else `Unknown`, which also covers a severity outside the scale.
fn level(value: &Value) -> Level {
    one_line(value)
        .and_then(|text| Level::from_name(&text.to_ascii_lowercase()))
        .unwrap_or(Level::Unknown)
}

/// The paragraphs of a text. NWS wraps its lines by hand at about 70
/// characters and puts an empty line between paragraphs, so the lines of a
/// paragraph are joined with a space and the popup can wrap them to its own
/// width. Lines are trimmed of spaces and tabs, and a line that is empty
/// after the trim ends a paragraph. A value that is not a string gives no
/// paragraph.
fn paragraphs(value: &Value) -> Vec<String> {
    let Some(text) = value.as_str() else {
        return Vec::new();
    };
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut paragraphs = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_matches([' ', '\t']);
        if line.is_empty() {
            if !lines.is_empty() {
                paragraphs.push(lines.join(" "));
                lines.clear();
            }
        } else {
            lines.push(line);
        }
    }
    if !lines.is_empty() {
        paragraphs.push(lines.join(" "));
    }
    paragraphs
}

/// Reads a time of an alert: `YYYY-MM-DDTHH:MM:SS`, an optional fraction
/// of a second, and `Z` or an offset written `+HH:MM` or `-HH:MM`, naming a
/// real date and time with no leap second. Any other form gives nothing:
/// a time without an offset would name a different instant in every time
/// zone, so it is not guessed at. The fraction is dropped.
fn alert_time(value: &Value) -> Option<Time> {
    const LAYOUT: &[u8; 19] = b"0000-00-00T00:00:00";
    let text = value.as_str()?;
    let bytes = text.as_bytes();
    if bytes.len() < LAYOUT.len()
        || !LAYOUT.iter().zip(bytes).all(|(&want, &got)| match want {
            b'0' => got.is_ascii_digit(),
            _ => got == want,
        })
    {
        return None;
    }
    // The first 19 bytes are ASCII, so the text can be cut after them.
    let (clock, mut rest) = text.split_at(LAYOUT.len());
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        rest = &fraction[digits..];
    }
    let zone = rest.as_bytes();
    let zone_reads = zone == b"Z"
        || (zone.len() == 6
            && matches!(zone[0], b'+' | b'-')
            && zone[1..3].iter().all(u8::is_ascii_digit)
            && zone[3] == b':'
            && zone[4..].iter().all(u8::is_ascii_digit));
    if !zone_reads {
        return None;
    }
    // The checks of the date, the clock and the offset's range are those
    // of every other time the applet reads.
    parse_iso(&format!("{clock}{rest}")).map(|t| t.time)
}

#[cfg(test)]
mod tests;
