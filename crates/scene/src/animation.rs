//! Bounded texture schedules. The caller supplies ticks since atlas activation.
use serde::{
    Deserialize, Deserializer,
    de::{Error as _, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use std::{
    collections::HashSet,
    fmt,
    io::{self, Error, ErrorKind::InvalidData},
    num::NonZeroU16,
};

const MAX_STEPS: usize = 4096;

// Unlike Option<T> alone, default + this helper rejects explicit null.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(de: D) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

// Untagged struct variants accept JSON objects only, unlike a derived struct
// which also accepts an array of positional fields.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Frame {
    Index(u8),
    Timed {
        index: u8,
        #[serde(default, deserialize_with = "present")]
        time: Option<NonZeroU16>,
    },
}

struct Frames;
impl<'de> Visitor<'de> for Frames {
    type Value = Vec<Frame>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a nonempty animation frame list")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut frames = Vec::new();
        while let Some(frame) = seq.next_element()? {
            if frames.len() == MAX_STEPS {
                return Err(A::Error::custom("too many animation frames"));
            }
            frames.push(frame);
        }
        if frames.is_empty() {
            return Err(A::Error::custom("empty animation"));
        }
        Ok(frames)
    }
}

fn read_frames<'de, D: Deserializer<'de>>(de: D) -> Result<Vec<Frame>, D::Error> {
    de.deserialize_seq(Frames)
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Animation {
    Schedule {
        #[serde(default, deserialize_with = "present")]
        frametime: Option<NonZeroU16>,
        #[serde(default)]
        interpolate: bool,
        #[serde(default, deserialize_with = "read_frames")]
        frames: Vec<Frame>,
    },
}

struct Metadata;
impl<'de> Visitor<'de> for Metadata {
    type Value = Option<Animation>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a texture metadata object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut keys = HashSet::new();
        let mut animation = None;
        while let Some(key) = map.next_key::<String>()? {
            if key == "animation" {
                animation = Some(map.next_value()?);
            } else {
                map.next_value::<IgnoredAny>()?;
            }
            if !keys.insert(key) {
                return Err(A::Error::custom("duplicate metadata field"));
            }
        }
        Ok(animation)
    }
}

#[derive(Debug)]
struct Step {
    index: u32,
    end: u32,
}

#[derive(Debug)]
pub(crate) struct Timeline {
    steps: Vec<Step>,
    period: u32,
    interpolate: bool,
}

impl Timeline {
    pub(crate) fn parse(metadata: &[u8], frame_count: u32) -> io::Result<Self> {
        if metadata.len() > 64 << 10 || !(1..=255).contains(&frame_count) {
            return Err(Error::new(InvalidData, "invalid animation size"));
        }
        // IgnoredAny skips the contents of unrelated strings without checking UTF-8.
        let text = str::from_utf8(metadata)
            .map_err(|_| Error::new(InvalidData, "invalid texture metadata encoding"))?;
        let mut de = serde_json::Deserializer::from_str(text);
        let animation = de
            .deserialize_map(Metadata)
            .and_then(|value| de.end().map(|_| value))
            .map_err(|_| Error::new(InvalidData, "invalid texture metadata"))?;
        let (frametime, interpolate, mut frames) = match animation {
            Some(Animation::Schedule {
                frametime,
                interpolate,
                frames,
            }) => (frametime.unwrap_or(NonZeroU16::MIN), interpolate, frames),
            None if frame_count == 1 => (NonZeroU16::MIN, false, Vec::new()),
            None => return Err(Error::new(InvalidData, "missing strip animation")),
        };
        if frames.is_empty() {
            frames.extend((0..frame_count as u8).map(Frame::Index));
        }

        let mut steps = Vec::with_capacity(frames.len());
        let mut period = 0;
        for frame in frames {
            let (index, time) = match frame {
                Frame::Index(index) => (index, frametime),
                Frame::Timed { index, time } => (index, time.unwrap_or(frametime)),
            };
            let index = u32::from(index);
            if index >= frame_count {
                return Err(Error::new(InvalidData, "animation index outside strip"));
            }
            // At most 4096 * 65535 ticks per period.
            period += u32::from(time.get());
            steps.push(Step { index, end: period });
        }
        Ok(Self {
            steps,
            period,
            interpolate,
        })
    }

    /// [current strip index, next strip index, elapsed ticks, duration].
    pub(crate) fn sample(&self, tick: u64) -> [u32; 4] {
        let phase = (tick % u64::from(self.period)) as u32;
        let i = self.steps.partition_point(|step| step.end <= phase);
        let current = self.steps[i].index;
        let next = self.steps[(i + 1) % self.steps.len()].index;
        if !self.interpolate || current == next {
            return [current, current, 0, 1];
        }
        let start = if i == 0 { 0 } else { self.steps[i - 1].end };
        [current, next, phase - start, self.steps[i].end - start]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(body: &str) -> io::Result<Timeline> {
        let metadata = format!(r#"{{"texture":{{"blur":false}},"animation":{body}}}"#);
        Timeline::parse(metadata.as_bytes(), 4)
    }

    #[test]
    fn order_duration_and_holds() {
        let cycles: &[(&str, &[u32])] = &[
            ("{}", &[0, 1, 2, 3]),
            (
                r#"{"frametime":4}"#,
                &[0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3],
            ),
            (r#"{"frames":[3,2,1,0]}"#, &[3, 2, 1, 0]),
            (r#"{"frames":[0,0,2,2,1,1]}"#, &[0, 0, 2, 2, 1, 1]),
            (r#"{"frametime":2,"frames":[1,3]}"#, &[1, 1, 3, 3]),
            (
                r#"{"frames":[{"index":0,"time":1},{"index":1,"time":2},{"index":2,"time":4},{"index":3,"time":3}]}"#,
                &[0, 1, 1, 2, 2, 2, 2, 3, 3, 3],
            ),
            (r#"{"frames":[2]}"#, &[2]),
        ];
        for &(body, cycle) in cycles {
            let timeline = strip(body).unwrap();
            for tick in (0..=32).chain([u64::MAX]) {
                let index = cycle[(tick % cycle.len() as u64) as usize];
                assert_eq!(
                    timeline.sample(tick),
                    [index, index, 0, 1],
                    "{body} at {tick}"
                );
            }
        }
    }

    #[test]
    fn independent_strips_and_restart() {
        let stone = strip(r#"{"frametime":2}"#).unwrap();
        let dirt = strip(r#"{"frametime":3}"#).unwrap();
        let default = strip("{}").unwrap();
        for tick in 0..=24 {
            assert_eq!(stone.sample(tick)[0], (tick / 2 % 4) as u32);
            assert_eq!(dirt.sample(tick)[0], (tick / 3 % 4) as u32);
        }
        assert_eq!(default.sample(9), [1, 1, 0, 1]);
        assert_eq!(default.sample(0), [0, 0, 0, 1]);
    }

    #[test]
    fn interpolation_tracks_each_interval_and_wraps() {
        let timeline = strip(r#"{"frametime":4,"interpolate":true}"#).unwrap();
        for tick in (0..=24).chain([u64::MAX]) {
            let i = (tick / 4 % 4) as u32;
            assert_eq!(
                timeline.sample(tick),
                [i, (i + 1) % 4, (tick % 4) as u32, 4]
            );
        }
        let mixed = strip(
            r#"{"interpolate":true,"frames":[3,{"index":3},{"index":0,"time":2}],"frametime":3}"#,
        )
        .unwrap();
        assert_eq!(mixed.sample(2), [3, 3, 0, 1]);
        assert_eq!(mixed.sample(3), [3, 0, 0, 3]);
        assert_eq!(mixed.sample(7), [0, 3, 1, 2]);
        assert_eq!(mixed.sample(8), [3, 3, 0, 1]);
        let one = strip(r#"{"frames":[2],"frametime":5,"interpolate":true}"#).unwrap();
        assert_eq!(one.sample(4), [2, 2, 0, 1]);
    }

    #[test]
    fn only_squares_may_omit_animation() {
        let metadata = br#"{"texture":{"blur":false}}"#;
        assert_eq!(
            Timeline::parse(metadata, 1).unwrap().sample(u64::MAX),
            [0, 0, 0, 1]
        );
        assert!(Timeline::parse(metadata, 2).is_err());
        assert!(Timeline::parse(br#"{"animation":{"frames":[1]}}"#, 1).is_err());
    }

    #[test]
    fn rejects_malformed_and_ambiguous_metadata() {
        assert!(Timeline::parse(b"{\"texture\":\"\xff\"}", 1).is_err());
        for metadata in [
            "",
            "null",
            "[]",
            "[{}]",
            "{}{}",
            r#"{"animation":{},"animation":{}}"#,
            r#"{"other":1,"other":2}"#,
        ] {
            assert!(
                Timeline::parse(metadata.as_bytes(), 1).is_err(),
                "{metadata}"
            );
        }
        for body in [
            "null",
            "false",
            "[]",
            "[1,true,[0]]",
            r#"{"frametime":null}"#,
            r#"{"frametime":0}"#,
            r#"{"frametime":65536}"#,
            r#"{"frametime":1.5}"#,
            r#"{"interpolate":1}"#,
            r#"{"frames":null}"#,
            r#"{"frames":[]}"#,
            r#"{"frames":1}"#,
            r#"{"frames":[null]}"#,
            r#"{"frames":[[1,2]]}"#,
            r#"{"frames":[-1]}"#,
            r#"{"frames":[4]}"#,
            r#"{"frames":["1"]}"#,
            r#"{"frames":[{"time":1}]}"#,
            r#"{"frames":[{"index":0,"time":null}]}"#,
            r#"{"frames":[{"index":0,"time":0}]}"#,
            r#"{"frames":[{"index":0,"time":65536}]}"#,
            r#"{"frames":[{"index":0,"index":1}]}"#,
            r#"{"frames":[{"index":0,"time":1,"time":2}]}"#,
            r#"{"interpolate":true,"interpolate":false}"#,
            r#"{"frames":[1],"frames":[1]}"#,
            r#"{"frametime":1,"frametime":1}"#,
            r#"{"width":10}"#,
            r#"{"frames":[{"index":0,"unknown":1}]}"#,
        ] {
            assert_eq!(strip(body).unwrap_err().kind(), InvalidData, "{body}");
        }
    }

    #[test]
    fn byte_layer_and_schedule_limits_are_inclusive() {
        let mut metadata = br#"{"animation":{}}"#.to_vec();
        metadata.resize(64 << 10, b' ');
        assert_eq!(
            Timeline::parse(&metadata, 255).unwrap().sample(254),
            [254, 254, 0, 1]
        );
        for count in [0, 256, u32::MAX] {
            assert!(Timeline::parse(&metadata, count).is_err());
        }
        metadata.push(b' ');
        assert!(Timeline::parse(&metadata, 4).is_err());

        let schedule = |count: usize| {
            format!(
                r#"{{"frametime":65535,"frames":[{}3]}}"#,
                "0,".repeat(count - 1)
            )
        };
        let longest = strip(&schedule(4096)).unwrap();
        let period = 4096 * 65535;
        assert_eq!(longest.sample(period - 1), [3, 3, 0, 1]);
        assert_eq!(longest.sample(period), [0, 0, 0, 1]);
        assert!(strip(&schedule(4097)).is_err());
    }
}
