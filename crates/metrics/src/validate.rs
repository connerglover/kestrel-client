use crate::{Batch, Frame, LIMIT, Log, SCHEMA};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};
use std::{fmt, marker::PhantomData};

// Serde structs normally accept positional arrays as well as maps. This
// format requires named fields even inside a callback batch.
struct Object<T>(T);
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Named<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
            type Value = Object<T>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a named object")
            }
            fn visit_map<M: MapAccess<'de>>(self, m: M) -> Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(m)).map(Object)
            }
        }
        d.deserialize_map(Named(PhantomData))
    }
}
pub(super) fn batch<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Batch>, D::Error> {
    Ok(Option::<Object<Batch>>::deserialize(d)?.map(|v| v.0))
}
pub(super) fn frames<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Frame>, D::Error> {
    struct Rows;
    impl<'de> Visitor<'de> for Rows {
        type Value = Vec<Frame>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a bounded frame list")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut rows = Vec::new();
            while let Some(Object(row)) = seq.next_element::<Object<Frame>>()? {
                if rows.len() == LIMIT {
                    return Err(serde::de::Error::custom("too many frames"));
                }
                rows.push(row)
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Rows)
}

fn duration(f: &Frame) -> Option<u64> {
    f.acquire_ns
        .checked_add(f.simulate_ns)?
        .checked_add(f.draw_ns)?
        .checked_add(f.submit_ns)?
        .checked_add(f.finish_ns)
}

fn bounds(batch: Batch, f: &Frame, span: u64) -> Option<(u64, u64)> {
    let first = batch.first_to_submit_ns.checked_add(f.finish_ns)?;
    let last = batch.last_to_submit_ns.checked_add(f.finish_ns)?;
    (batch.count > 0
        && first >= last
        && last >= span
        && (batch.count != 1 || first == last)
        && batch.handlers_ns <= first - span)
        .then_some((first, last))
}

// Ages decrease as time advances. If all starts coincide, only the last
// handler can have a duration. No callback may start inside its interval.
fn interrupted([first, last]: [u128; 2], ns: u64, starts: [u128; 2]) -> bool {
    first == last
        && starts
            .into_iter()
            .any(|at| at < first && first - at < u128::from(ns))
}

// If all dispatches precede another batch, all work must fit before it.
// On a tie, a positive handler forced to start then leaves room only for
// zero-length final callbacks of the preceding batch.
fn precedes(latest: u128, [first, last]: [u128; 2], ns: u64) -> bool {
    latest > first || (latest == first && first == last && ns > 0)
}

// The serial host only dispatches callbacks between frames. Tick batches
// may span successive no-tick frames, but cannot include time spent drawing
// them, or cross a pause, rejected frame or earlier simulation tick.
fn eligible(rows: &[Frame], evicted: u64, batch: Batch, first: u64, last: u64) -> Option<()> {
    let mut offset = 0u128;
    let mut capacity = 0u128;
    let (mut first_seen, mut last_seen) = (false, false);
    for (index, f) in rows.iter().enumerate().rev() {
        if index + 1 < rows.len() && f.ticks != 0 {
            break;
        }
        let end = offset + u128::from(duration(f)?);
        let start = match f.interval_ns {
            Some(n) if index > 0 || evicted == 0 => offset + u128::from(n),
            _ => u128::MAX,
        };
        let first = u128::from(first);
        let last = u128::from(last);
        first_seen |= (end..=start).contains(&first);
        last_seen |= (end..=start).contains(&last);
        let upper = start.min(first);
        if upper >= end.max(last) {
            let mut available = upper - end;
            if let Some(i) = f.immediate {
                let immediate = [i.first_to_submit_ns, i.last_to_submit_ns]
                    .map(|ns| offset + u128::from(f.finish_ns) + u128::from(ns));
                let tick = [first, last];
                if precedes(last, immediate, i.handlers_ns) {
                    available = upper - immediate[0];
                } else if precedes(immediate[1], tick, batch.handlers_ns) {
                    if u128::from(i.handlers_ns) > immediate[0] - first {
                        return None;
                    }
                } else if interrupted(immediate, i.handlers_ns, tick)
                    || interrupted(tick, batch.handlers_ns, immediate)
                {
                    return None;
                } else {
                    let reserved = u128::from(i.handlers_ns)
                        .saturating_sub(immediate[0].saturating_sub(upper));
                    available = available.saturating_sub(reserved);
                }
            }
            capacity += available;
        }
        if f.interval_ns.is_none() || start > first {
            break;
        }
        offset = start;
    }
    (first_seen && last_seen && capacity >= u128::from(batch.handlers_ns)).then_some(())
}

/// Parse a complete timing document. All frame sums and coverage counters
/// are checked before report generation, including data from external files.
pub fn parse(bytes: &[u8]) -> Option<Log> {
    if bytes.len() > 2 * 1024 * 1024 {
        return None;
    }
    let Object(log) = serde_json::from_slice::<Object<Log>>(bytes).ok()?;
    let valid = log.total_frames.checked_sub(log.invalid_frames)?;
    let retained = log.frames.len() as u64;
    if log.schema != SCHEMA
        || retained != valid.min(LIMIT as u64)
        || log.evicted_frames != valid - retained
    {
        return None;
    }
    let mut previous = log.evicted_frames;
    let mut inputs = log.discarded_inputs;
    let (mut minimum, mut maximum) = (0u64, valid);
    for (index, f) in log.frames.iter().enumerate() {
        let span = duration(f)?;
        if f.sequence <= previous || f.sequence > log.total_frames || f.ticks > 10 {
            return None;
        }
        let consecutive = previous != 0 && f.sequence - previous == 1;
        match f.interval_ns {
            Some(n) if n == 0 || n < span || (!consecutive && index > 0) || previous == 0 => {
                return None;
            }
            Some(_) => maximum -= 1,
            None if consecutive => minimum += 1,
            None => {}
        }
        if let Some(b) = f.immediate {
            let (first, _) = bounds(b, f, span)?;
            if f.interval_ns.is_some_and(|n| first > n) {
                return None;
            }
            inputs = inputs.checked_add(b.count)?;
        }
        if let Some(b) = f.tick {
            if f.ticks == 0 {
                return None;
            }
            inputs = inputs.checked_add(b.count)?;
            let (first, last) = bounds(b, f, span)?;
            eligible(&log.frames[..=index], log.evicted_frames, b, first, last)?;
        }
        previous = f.sequence;
    }
    (minimum <= log.pauses && log.pauses <= maximum).then_some(log)
}
