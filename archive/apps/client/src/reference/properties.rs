//! Narrow, read-only subset of the isolated stock server's properties file.
//! Never normalize ambiguous input or include file contents in diagnostics.
use super::Issue;
use std::collections::BTreeMap;

pub(super) const MAX_BYTES: usize = 64 * 1024;
const REQUIRED: [(&str, &str); 8] = [
    ("server-ip", "127.0.0.1"),
    ("server-port", "25565"),
    ("online-mode", "true"),
    ("enable-rcon", "false"),
    ("enable-query", "false"),
    ("snooper-enabled", "false"),
    ("level-name", "kestrel-reference"),
    ("resource-pack", ""),
];

pub(super) fn validate(input: &[u8]) -> Result<(), Issue> {
    if input.len() > MAX_BYTES {
        return Err(Issue::Properties);
    }
    let text = std::str::from_utf8(input).map_err(|_| Issue::Properties)?;
    let mut values = BTreeMap::new();
    for line in text.lines() {
        // Only LF and CRLF terminate records. A stray CR or form feed could
        // otherwise hide a second property from the check.
        if !line.bytes().all(|b| b == b' ' || b.is_ascii_graphic()) {
            return Err(Issue::Properties);
        }
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with(['#', '!']) {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(Issue::Properties)?;
        if key.is_empty()
            || !key.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
            })
            || value.trim() != value
            || value.contains('\\')
            || value.starts_with('=')
            || values.insert(key, value).is_some()
        {
            return Err(Issue::Properties);
        }
        let canonical = match key {
            "online-mode" | "enable-rcon" | "enable-query" | "snooper-enabled" => {
                matches!(value, "true" | "false")
            }
            "server-port" => {
                value.parse::<u16>().is_ok()
                    && !value.starts_with('+')
                    && (value.len() == 1 || !value.starts_with('0'))
            }
            "server-ip"
                if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit() || b == b'.') =>
            {
                value.parse::<std::net::Ipv4Addr>().is_ok()
            }
            _ => true,
        };
        if !canonical {
            return Err(Issue::Properties);
        }
    }
    if REQUIRED
        .iter()
        .any(|(key, expected)| values.get(key) != Some(expected))
    {
        return Err(Issue::Configuration);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAFE: &str = "server-ip=127.0.0.1\nserver-port=25565\nonline-mode=true\n\
        enable-query=false\nenable-rcon=false\nsnooper-enabled=false\n\
        level-name=kestrel-reference\nresource-pack=\n";

    #[test]
    fn accepts_stock_comments_and_unrelated_settings() {
        let input = format!(
            "#Minecraft server properties\n#Thu Dec 17 11:15:00 CST 2026\n\
             !online-mode=false\n\n{SAFE}motd=Kestrel local reference\n\
             level-type=FLAT\nquery.port=25565\nresource-pack-hash="
        );
        assert!(validate(input.as_bytes()).is_ok());
        assert!(validate(input.replace('\n', "\r\n").as_bytes()).is_ok());
    }

    #[test]
    fn rejects_ambiguous_pack_settings_after_an_empty_pack() {
        for extra in [
            "resource-pack=local.zip",
            r"resource\u002dpack=local.zip",
            r"resource\-pack=local.zip",
            "resource-pack =local.zip",
            "resource-pack\tlocal.zip",
            "resource-pack-hash= ",
            r"resource-pack\u002dhash=abc",
        ] {
            let input = format!("{SAFE}{extra}");
            assert_eq!(validate(input.as_bytes()), Err(Issue::Properties));
        }
    }

    #[test]
    fn missing_or_unsafe_isolation_fails() {
        for (line, alternative) in [
            ("server-ip=127.0.0.1", "server-ip=0.0.0.0"),
            ("server-ip=127.0.0.1", "server-ip="),
            ("server-port=25565", "server-port=25566"),
            ("online-mode=true", "online-mode=false"),
            ("enable-query=false", "enable-query=true"),
            ("enable-rcon=false", "enable-rcon=true"),
            ("snooper-enabled=false", "snooper-enabled=true"),
            ("level-name=kestrel-reference", "level-name=../other"),
            (
                "resource-pack=",
                "resource-pack=https://example.invalid/pack.zip",
            ),
        ] {
            for replacement in ["", alternative] {
                let input = SAFE.replace(line, replacement);
                assert!(matches!(
                    validate(input.as_bytes()),
                    Err(Issue::Configuration)
                ));
            }
        }
    }

    #[test]
    fn rejects_ambiguous_records_even_when_the_expected_lines_are_present() {
        for extra in [
            "online-mode=true",
            "online-mode=false",
            "motd=x\nmotd=y",
            "online-mode:false",
            "online-mode false",
            "online-mode : false",
            " online-mode=false",
            "ONLINE-MODE=false",
            r"online\u002dmode=false",
            "motd=first\\\nsecond=value",
            "motd=a\ronline-mode=false",
            "motd=a\r",
            "motd=a\u{c}online-mode=false",
            "motd=\ttext",
            "motd=text ",
            "motd==text",
            "motd=\0",
            "motd=café",
            "=value",
        ] {
            let input = format!("{SAFE}{extra}");
            assert!(matches!(validate(input.as_bytes()), Err(Issue::Properties)));
        }
        for (line, alternative) in [
            ("online-mode=true", "online-mode=TRUE"),
            ("enable-query=false", "enable-query=0"),
            ("server-ip=127.0.0.1", "server-ip=127.000.000.001"),
            ("server-port=25565", "server-port=025565"),
            ("server-port=25565", "server-port=+25565"),
            ("server-port=25565", "server-port=65536"),
            ("resource-pack=", "resource-pack= "),
        ] {
            let input = SAFE.replace(line, alternative);
            assert!(matches!(validate(input.as_bytes()), Err(Issue::Properties)));
        }
    }

    #[test]
    fn byte_limit_includes_comments() {
        let mut input = format!("{SAFE}#").into_bytes();
        input.resize(MAX_BYTES, b'x');
        assert!(validate(&input).is_ok());
        input.push(b'x');
        assert!(matches!(validate(&input), Err(Issue::Properties)));
    }
}
