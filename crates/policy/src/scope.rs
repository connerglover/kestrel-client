use crate::Error;

/// Exact remote data contract. There is no arbitrary payload or account token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Data {
    Empty,
    /// Version of the activated package only. Supplied by the supervisor.
    PackageVersion,
}

/// Policy v1 supports only fixed HTTPS port 443 and a bounded ASCII path.
/// No query, user info, IP literal, escaped text, or ambient browser context.
/// Syntax is not proof of public routability. Any future transport must
/// separately verify resolved addresses, TLS names, limits and redirects.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Endpoint {
    host: String,
    path: String,
}

impl Endpoint {
    pub fn new(host: &str, path: &str) -> Result<Self, Error> {
        if host.len() > 253 || path.len() > 256 {
            return Err(Error::InvalidScope);
        }
        let host = host.to_ascii_lowercase();
        let (_, tld) = host.rsplit_once('.').ok_or(Error::InvalidScope)?;
        if tld.len() < 2
            || !tld.bytes().all(|b| b.is_ascii_alphabetic())
            || matches!(
                tld,
                "local"
                    | "localhost"
                    | "internal"
                    | "home"
                    | "lan"
                    | "arpa"
                    | "onion"
                    | "invalid"
                    | "test"
            )
            || host.split('.').any(|part| {
                part.is_empty()
                    || part.len() > 63
                    || part.starts_with('-')
                    || part.ends_with('-')
                    || part.starts_with("xn--")
                    || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return Err(Error::InvalidScope);
        }
        let path_body = path.strip_prefix('/').ok_or(Error::InvalidScope)?;
        if !path_body.is_empty()
            && path_body.split('/').any(|part| {
                part.is_empty()
                    || part == "."
                    || part == ".."
                    || !part.bytes().all(|b| {
                        b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~')
                    })
            })
        {
            return Err(Error::InvalidScope);
        }
        Ok(Self {
            host,
            path: path.to_owned(),
        })
    }

    pub fn host(&self) -> &str {
        &self.host
    }
    pub fn path(&self) -> &str {
        &self.path
    }
}

/// File IDs are trusted, never-reused resource tokens for a user selection.
/// No paths, shell commands, secrets, or raw system handles enter the guest.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Operation {
    Https { destination: Endpoint, data: Data },
    ReadSelectedFile { resource: u64 },
    ReadLocalMediaTitle,
}
