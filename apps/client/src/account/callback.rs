use std::collections::HashSet;
use std::io::{ErrorKind, Read};
use std::str;

use zeroize::Zeroizing;

use super::{Failure, Limit};

pub(super) const PATH: &str = "/kestrel/callback";
pub(super) const MAX_REQUEST: usize = 16 * 1024;
const MAX_CODE: usize = 4 * 1024;
const END_OF_HEADERS: &str = "\r\n\r\n";

/// Read one complete callback header from the accepted loopback connection.
///
/// The caller must verify the peer, enforce finite per-read timeouts on the
/// blocking stream and close it after the callback. HTTP request validation follows
/// separately. This function stops at the first complete header.
pub fn read_callback(stream: &mut impl Read, limit: &Limit) -> Result<Zeroizing<Vec<u8>>, Failure> {
    let mut request = Zeroizing::new(vec![0; MAX_REQUEST]);
    let mut filled: usize = 0;
    while filled < MAX_REQUEST {
        let scan_start = filled.saturating_sub(END_OF_HEADERS.len() - 1);
        limit.check()?;
        let read = stream.read(&mut request[filled..]);
        limit.check()?;
        let count = match read {
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if matches!(error.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                return Err(Failure::Timeout);
            }
            Err(_) => return Err(Failure::InvalidCallback),
        };
        if count == 0 || count > MAX_REQUEST - filled {
            return Err(Failure::InvalidCallback);
        }
        filled += count;
        if let Some(index) = request[scan_start..filled]
            .windows(END_OF_HEADERS.len())
            .position(|window| window == END_OF_HEADERS.as_bytes())
        {
            if scan_start + index + END_OF_HEADERS.len() != filled {
                return Err(Failure::InvalidCallback);
            }
            request.truncate(filled);
            return Ok(request);
        }
    }
    Err(Failure::InvalidCallback)
}

/// Parse exactly one complete loopback browser request. The caller owns the
/// listener, deadline, one-use state and erasure of the received request.
pub(super) fn parse(request: &[u8], port: u16, state: &str) -> Result<Zeroizing<String>, Failure> {
    if port == 0 || state.is_empty() || request.len() > MAX_REQUEST || !request.is_ascii() {
        return Err(Failure::InvalidCallback);
    }
    let request = str::from_utf8(request).map_err(|_| Failure::InvalidCallback)?;
    let head = request
        .strip_suffix(END_OF_HEADERS)
        .ok_or(Failure::InvalidCallback)?;
    let (request_line, headers) = head.split_once("\r\n").ok_or(Failure::InvalidCallback)?;
    let query = request_line
        .strip_prefix("GET ")
        .and_then(|line| line.strip_prefix(PATH))
        .and_then(|line| line.strip_prefix('?'))
        .and_then(|line| line.strip_suffix(" HTTP/1.1"))
        .ok_or(Failure::InvalidCallback)?;

    validate_headers(headers, port)?;
    parse_query(query, state)
}

fn validate_headers(headers: &str, port: u16) -> Result<(), Failure> {
    let expected_host = format!("127.0.0.1:{port}");
    let mut names = HashSet::new();
    for line in headers.split("\r\n") {
        let (name, value) = line.split_once(':').ok_or(Failure::InvalidCallback)?;
        if name.is_empty()
            || !name.bytes().all(header_name_byte)
            || !value.bytes().all(visible_ascii)
        {
            return Err(Failure::InvalidCallback);
        }
        let name = name.to_ascii_lowercase();
        match name.as_str() {
            "host" if value.trim_matches(' ') != expected_host => {
                return Err(Failure::InvalidCallback);
            }
            "content-length" | "transfer-encoding" => return Err(Failure::InvalidCallback),
            _ => {}
        }
        if !names.insert(name) {
            return Err(Failure::InvalidCallback);
        }
    }
    if !names.contains("host") {
        return Err(Failure::InvalidCallback);
    }
    Ok(())
}

fn parse_query(query: &str, expected_state: &str) -> Result<Zeroizing<String>, Failure> {
    let mut names = HashSet::new();
    let mut code = None;
    let mut matching_state = false;
    let mut denied = false;
    let mut error_details = false;
    for field in query.split('&') {
        let (name, value) = field.split_once('=').ok_or(Failure::InvalidCallback)?;
        let name = form_decode(name)?;
        let name = str::from_utf8(&name).map_err(|_| Failure::InvalidCallback)?;
        if name.is_empty()
            || !name.bytes().all(parameter_name_byte)
            || !names.insert(name.to_owned())
        {
            return Err(Failure::InvalidCallback);
        }
        let decoded = form_decode(value)?;
        let decoded_text = str::from_utf8(&decoded).map_err(|_| Failure::InvalidCallback)?;
        if decoded_text.chars().any(char::is_control) {
            return Err(Failure::InvalidCallback);
        }
        match name {
            "state" => matching_state = matches_state(&decoded, expected_state.as_bytes()),
            "code"
                if !decoded.is_empty()
                    && decoded.len() <= MAX_CODE
                    && decoded.iter().copied().all(visible_ascii) =>
            {
                code = Some(Zeroizing::new(decoded_text.to_owned()));
            }
            "error" if !decoded.is_empty() => denied = true,
            "error" => return Err(Failure::InvalidCallback),
            "error_description" | "error_uri" => error_details = true,
            // Extensions such as Microsoft's session_state carry no authority.
            _ => {}
        }
    }
    if !matching_state {
        return Err(Failure::InvalidCallback);
    }
    if denied {
        return Err(Failure::Denied);
    }
    if error_details {
        return Err(Failure::InvalidCallback);
    }
    code.ok_or(Failure::InvalidCallback)
}

fn matches_state(received: &[u8], expected: &[u8]) -> bool {
    // Compare all bytes of equal-length candidates without a secret-dependent
    // early return.
    received.len() == expected.len()
        && received
            .iter()
            .zip(expected)
            .fold(0, |difference, (left, right)| difference | (left ^ right))
            == 0
}

fn form_decode(input: &str) -> Result<Zeroizing<Vec<u8>>, Failure> {
    let mut output = Zeroizing::new(Vec::with_capacity(input.len()));
    let mut bytes = input.bytes();
    while let Some(byte) = bytes.next() {
        let byte = match byte {
            b'+' => b' ',
            b'%' => {
                let high = bytes.next().and_then(hex).ok_or(Failure::InvalidCallback)?;
                let low = bytes.next().and_then(hex).ok_or(Failure::InvalidCallback)?;
                high << 4 | low
            }
            b'/' | b'?' | b':' | b'@' | b'!' | b'$' | b'\'' | b'(' | b')' | b'*' | b',' | b';'
            | b'=' | b'~' => byte,
            byte if parameter_name_byte(byte) => byte,
            _ => return Err(Failure::InvalidCallback),
        };
        output.push(byte);
    }
    Ok(output)
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn parameter_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_')
}

fn header_name_byte(byte: u8) -> bool {
    parameter_name_byte(byte) || b"!#$%&'*+^\x60|~".contains(&byte)
}

fn visible_ascii(byte: u8) -> bool {
    byte == b' ' || byte.is_ascii_graphic()
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{self, Cursor};
    use std::time::{Duration, Instant};

    fn read_limit() -> Limit {
        Limit::new(Instant::now() + Duration::from_secs(5))
    }

    #[test]
    fn reads_one_callback_across_every_short_read_split() {
        let exact = request("code=synthetic&state=synthetic-state");
        let bytes = exact.as_bytes();
        for split in 1..bytes.len() {
            let mut input = Cursor::new(&bytes[..split]).chain(Cursor::new(&bytes[split..]));
            let read = read_callback(&mut input, &read_limit()).ok();
            assert_eq!(read.as_deref().map(Vec::as_slice), Some(bytes));
        }
    }

    #[test]
    fn rejects_truncation_and_trailing_bytes_in_the_same_read() {
        let exact = request("code=synthetic&state=synthetic-state");
        let trailing = format!("{exact}trailing");
        let repeated = format!("{exact}{exact}");
        for bytes in [
            b"".as_slice(),
            &exact.as_bytes()[..exact.len() - 1],
            trailing.as_bytes(),
            repeated.as_bytes(),
        ] {
            assert!(matches!(
                read_callback(&mut Cursor::new(bytes), &read_limit()),
                Err(Failure::InvalidCallback)
            ));
        }
        let mut failing = Cursor::new(b"partial").chain(ErrorReader);
        assert!(matches!(
            read_callback(&mut failing, &read_limit()),
            Err(Failure::InvalidCallback)
        ));
    }

    struct ErrorReader;

    impl Read for ErrorReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::BrokenPipe.into())
        }
    }

    #[test]
    fn reader_accepts_the_exact_limit_and_stops_at_oversized_headers() {
        let mut header = vec![b'X'; MAX_REQUEST - END_OF_HEADERS.len()];
        header.extend_from_slice(END_OF_HEADERS.as_bytes());
        let mut input = Cursor::new(header.as_slice());
        let read = read_callback(&mut input, &read_limit()).ok();
        assert_eq!(read.as_deref().map(Vec::as_slice), Some(header.as_slice()));

        header.insert(0, b'X');
        let mut too_large = Cursor::new(header.as_slice());
        assert!(matches!(
            read_callback(&mut too_large, &read_limit()),
            Err(Failure::InvalidCallback)
        ));
        assert_eq!(too_large.position(), MAX_REQUEST as u64);
    }

    #[test]
    fn reader_checks_expiry_before_transferring_bytes() {
        let exact = request("code=synthetic&state=synthetic-state");
        let mut input = Cursor::new(exact.as_bytes());
        assert!(matches!(
            read_callback(&mut input, &Limit::new(Instant::now())),
            Err(Failure::Timeout)
        ));
        assert_eq!(input.position(), 0);
    }

    #[test]
    fn reader_resumes_an_interrupted_header_and_distinguishes_socket_timeouts() {
        struct Once(Option<ErrorKind>);
        impl Read for Once {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.0.take().map_or(Ok(0), |kind| Err(kind.into()))
            }
        }

        let exact = request("code=synthetic&state=synthetic-state");
        let (first, rest) = exact.as_bytes().split_at(exact.len() - 2);
        let mut input = first.chain(Once(Some(ErrorKind::Interrupted))).chain(rest);
        assert_eq!(
            read_callback(&mut input, &read_limit()).unwrap().as_slice(),
            exact.as_bytes()
        );
        for kind in [ErrorKind::TimedOut, ErrorKind::WouldBlock] {
            assert!(matches!(
                read_callback(&mut Once(Some(kind)), &read_limit()),
                Err(Failure::Timeout)
            ));
        }
    }

    const PORT: u16 = 49612;
    const STATE: &str = "synthetic-state";

    fn request(query: &str) -> String {
        format!("GET /kestrel/callback?{query} HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n\r\n")
    }

    fn check_invalid(request: &[u8]) {
        assert!(matches!(
            parse(request, PORT, STATE),
            Err(Failure::InvalidCallback)
        ));
    }

    #[test]
    fn accepts_one_form_decode_and_ignores_extension_fields() {
        let valid = format!(
            "GET /kestrel/callback?%63ode=synthetic%2b%3d%252f&session_state=2&scope=a+b&state=synthetic%2Dstate HTTP/1.1\r\nhOsT: 127.0.0.1:{PORT} \r\nAccept: */*\r\n\r\n"
        );
        let code = parse(valid.as_bytes(), PORT, STATE).ok();
        assert_eq!(code.as_deref().map(String::as_str), Some("synthetic+=%2f"));
    }

    #[test]
    fn denies_only_correlated_well_formed_denials() {
        let denied =
            request("error=access_denied&error_description=Not+authorized&state=synthetic-state");
        let conflicting = request("code=synthetic&state=synthetic-state&%65rror=access_denied");
        for candidate in [denied, conflicting] {
            assert!(matches!(
                parse(candidate.as_bytes(), PORT, STATE),
                Err(Failure::Denied)
            ));
        }
        check_invalid(request("error=access_denied&state=wrong").as_bytes());
        check_invalid(
            request("code=synthetic&error_description=denied&state=synthetic-state").as_bytes(),
        );
        check_invalid(request("code=synthetic&error=&state=synthetic-state").as_bytes());
    }

    #[test]
    fn rejects_ambiguous_or_malformed_queries() {
        for query in [
            "code=synthetic",
            "state=synthetic-state",
            "code=synthetic&state=synthetic-statE",
            "code=synthetic&state=synthetic+state",
            "code=one&%63ode=two&state=synthetic-state",
            "code=one&state=synthetic-state&st%61te=synthetic-state",
            "code=one&state=synthetic-state&extra=1&%65xtra=2",
            "code=one&state=synthetic-state&session_state=1&session_state=1",
            "code=&state=synthetic-state",
            "code=%&state=synthetic-state",
            "code=%F&state=synthetic-state",
            "code=%X0&state=synthetic-state",
            "code=%00&state=synthetic-state",
            "code=%0d%0a&state=synthetic-state",
            "code=%ff&state=synthetic-state",
            "code=one&state=synthetic-state&extra=%C2%85",
            "code=one&state=synthetic-state&extra",
            "code=one&state=synthetic-state&",
            "code=one&state=synthetic-state&&extra=2",
            "code=one#two&state=synthetic-state",
        ] {
            check_invalid(request(query).as_bytes());
        }
    }

    #[test]
    fn rejects_ambiguous_request_framing() {
        let exact = request("code=synthetic&state=synthetic-state");
        for invalid in [
            exact.replacen("GET ", "POST ", 1),
            exact.replacen("GET ", "GET  ", 1),
            exact.replace("/kestrel/callback", "//127.0.0.1/kestrel/callback"),
            exact.replace("HTTP/1.1", "HTTP/1.0"),
            exact.replace("\r\n", "\n"),
            exact.trim_end().to_owned(),
            exact.trim_end_matches('\n').to_owned(),
            exact.replace("Host:", "Host :"),
            exact.replace("Host: ", "Host:\t"),
            exact.replace("Host:", " Hold:"),
            exact.replace("Host:", "Other:"),
            exact.replace("127.0.0.1", "localhost"),
            exact.replace("49612", "049612"),
            exact.replace("49612", "49613"),
            exact.replace("49612", "49612,localhost"),
            exact.replace("\r\n\r\n", "\r\nhost: 127.0.0.1:49612\r\n\r\n"),
            exact.replace("\r\n\r\n", "\r\nx-extra: 1\r\nX-Extra: 2\r\n\r\n"),
            exact.replace("\r\n\r\n", "\r\nContent-Length: 0\r\n\r\n"),
            exact.replace("\r\n\r\n", "\r\nTransfer-Encoding: chunked\r\n\r\n"),
            exact.replace("\r\n\r\n", "\r\nX-Test: \u{7f}\r\n\r\n"),
            exact.replace("\r\n\r\n", "\r\nX-Test: \u{e9}\r\n\r\n"),
            format!("{exact}x\r\n\r\n"),
        ] {
            check_invalid(invalid.as_bytes());
        }
    }

    #[test]
    fn bounds_the_decoded_code_and_entire_request_inclusively() {
        let code = "%6B".repeat(MAX_CODE);
        let on_limit = request(&format!("code={code}&state=synthetic-state"));
        let parsed = parse(on_limit.as_bytes(), PORT, STATE).ok();
        assert_eq!(parsed.as_deref().map(String::len), Some(MAX_CODE));
        check_invalid(request(&format!("code={code}k&state=synthetic-state")).as_bytes());

        let exact = request("code=synthetic&state=synthetic-state");
        let prefix = format!("{}\r\nX-Fill: ", exact.trim_end_matches("\r\n"));
        let full = format!(
            "{prefix}{}\r\n\r\n",
            "a".repeat(MAX_REQUEST - prefix.len() - 4)
        );
        assert_eq!(full.len(), MAX_REQUEST);
        assert!(parse(full.as_bytes(), PORT, STATE).is_ok());
        let over = full.replace("X-Fill: ", "X-Fill: aa");
        check_invalid(over.as_bytes());
    }
}
