use crate::{LIMIT, Log, SCHEMA, parse};
use std::{io::ErrorKind, path::Path};

/// Publish one validated timing log to a new file in a trusted local directory.
/// No destination or log contents are included in errors.
pub fn write_new(path: &Path, log: &Log) -> Result<(), String> {
    const INVALID: &str = "Invalid software timing log.";
    // Bound the public, variable-length fields before allocating JSON. Then
    // apply the same timing and sequence checks that an importer will use.
    if log.schema != SCHEMA || log.frames.len() > LIMIT {
        return Err(INVALID.into());
    }
    let bytes = serde_json::to_vec(log).map_err(|_| INVALID)?;
    if parse(&bytes).is_none() {
        return Err(INVALID.into());
    }
    kestrel_store::write_new_file(path, &bytes).map_err(|err| match err {
        kestrel_store::Error::Io(e) if e.kind() == ErrorKind::AlreadyExists => {
            "Timing destination already exists. Choose a new file.".into()
        }
        _ => "Could not save timings. Choose a new file in a writable local directory.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample() -> Log {
        parse(
            br#"{
            "schema":"kestrel.host.cpu.v1","source":"window","clean_exit":true,
            "total_frames":1,"invalid_frames":0,"evicted_frames":0,
            "discarded_inputs":0,"pauses":0,
            "frames":[{"sequence":1,"interval_ns":null,"acquire_ns":1,
                "simulate_ns":2,"draw_ns":3,"submit_ns":4,"finish_ns":5,
                "ticks":1,"immediate":null,"tick":null}]
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn publishes_readable_json_once_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private-name.json");
        let mut log = sample();
        write_new(&path, &log).unwrap();
        let bytes = fs::read(&path).unwrap();
        let loaded = parse(&bytes).unwrap();
        assert_eq!(loaded.frames[0].finish_ns, 5);
        assert!(loaded.clean_exit);
        log.clean_exit = false;
        assert!(!write_new(&path, &log).unwrap_err().contains("private-name"));
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn refuses_inconsistent_or_oversized_logs_before_publication() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("unused.json");
        let mut log = sample();
        log.frames[0].ticks = 11;
        assert!(write_new(&path, &log).is_err());
        log.frames[0].ticks = 1;
        log.frames.resize(LIMIT + 1, log.frames[0].clone());
        assert!(write_new(&path, &log).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn destination_errors_do_not_disclose_private_components() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private-folder").join("private-name.json");
        let message = write_new(&path, &sample()).unwrap_err();
        assert!(!message.contains("private-"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
