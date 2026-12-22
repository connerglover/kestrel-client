//! One-use account approval for the trusted local host.
mod browser;
mod loopback;
pub use browser::BrowserRequest;
mod callback;
mod dial;
mod microsoft;
mod reference_host;
pub use callback::read_callback;
pub use reference_host::{ReferenceProvider, ReferenceReview, ReferenceService};
mod discovery;
mod pkce;
pub use discovery::{
    Discovery, DiscoveryApproval, DiscoveryAttempt, DiscoveryProvider, PendingProfile,
};
#[cfg(test)]
mod selection_tests;
#[cfg(test)]
mod tests;

use crate::{
    Error,
    online::{Account, Cancellation, LOCAL, LocalStream, Player},
};
use kestrel_protocol::admission::ExpectedProfile;
use std::{net::SocketAddr, time::Instant};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Entropy,
    InvalidCallback,
    Denied,
    Timeout,
    Cancelled,
}

impl From<Failure> for Error {
    fn from(value: Failure) -> Self {
        match value {
            Failure::Timeout => Self::Timeout,
            Failure::Cancelled => Self::Closed,
            _ => Self::Authorization,
        }
    }
}

/// Every trusted operation shares this budget, including browser interaction.
pub struct Limit {
    deadline: Instant,
    cancel: Cancellation,
    selection: Cancellation,
}
impl Limit {
    pub fn new(deadline: Instant) -> Self {
        Self {
            deadline,
            cancel: Cancellation::default(),
            selection: Cancellation::default(),
        }
    }
    pub fn deadline(&self) -> Instant {
        self.deadline
    }
    pub fn check(&self) -> Result<(), Failure> {
        if self.cancel.cancelled() || self.selection.cancelled() {
            Err(Failure::Cancelled)
        } else if Instant::now() >= self.deadline {
            Err(Failure::Timeout)
        } else {
            Ok(())
        }
    }
    fn narrow(&mut self, until: Instant) -> Result<(), Failure> {
        self.deadline = until.min(self.deadline);
        self.check()
    }

    // A late denial must not hide that the host cancelled the login or
    // its budget expired. Discard a late success under the same conditions.
    fn run<T>(&self, operation: impl FnOnce(&Self) -> Result<T, Failure>) -> Result<T, Failure> {
        self.check()?;
        let result = operation(self);
        self.check()?;
        result
    }
}

/// Issued by the trusted supervisor for one attempt. Never deserialize from
/// profiles, plugins, command-line flags or the browser response.
pub struct Approval {
    pub client_id: [u8; 16],
    pub redirect_port: u16,
    pub selected_profile: [u8; 16],
    pub expires: Instant,
    pub service_approved: bool,
    pub account_consent: bool,
    pub isolated_server: bool,
}

pub struct Identity<S> {
    pub session: S,
    pub profile: Player,
    pub expires: Instant,
    pub owns_java: bool,
    pub multiplayer: bool,
}

/// Trusted backend only. No live implementation is installed. Never expose
/// request data or session handles through logs, the UI or plugin APIs.
pub trait Provider {
    type Channel: LocalStream;
    /// Opaque and cleared on drop, including denial and cancellation paths.
    type Session;
    /// Check current owner consent, registered application, approved scope
    /// and redirect, server isolation and selected profile independently.
    fn review(&mut self, limit: &Limit) -> Result<Approval, Failure>;
    /// Use BrowserRequest::receive on the trusted worker with an approved
    /// system browser launcher. Tests supply a synthetic response instead.
    fn browser(&mut self, request: BrowserRequest<'_>) -> Result<Zeroizing<Vec<u8>>, Failure>;
    /// POST only to the pinned token endpoint over verified TLS without
    /// redirects. Verify Java ownership, profile and multiplayer permission
    /// via approved services before returning a session.
    fn redeem(
        &mut self,
        endpoint: &str,
        form: &str,
        limit: &Limit,
    ) -> Result<Identity<Self::Session>, Failure>;
    /// Check for revocation or a shorter grant just before dial and join.
    /// Immutable test grants keep the original deadline. The reference
    /// provider rechecks current approval at both boundaries.
    fn revalidate(&mut self, limit: &Limit) -> Result<Instant, Failure> {
        Ok(limit.deadline())
    }
    fn open(&mut self, endpoint: SocketAddr, limit: &Limit) -> Result<Self::Channel, Failure>;
    /// Return success only for a confirmed join on this challenge.
    fn join(
        &mut self,
        session: Self::Session,
        player: &Player,
        hash: &str,
        limit: &Limit,
    ) -> Result<(), Failure>;
}

const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";

struct Ticket<S> {
    limit: Limit,
    profile: Player,
    session: S,
}

fn valid_application(client_id: [u8; 16], port: u16, approved: bool, consent: bool) -> bool {
    approved && consent && client_id != [0; 16] && loopback::endpoint(port).is_ok()
}

fn review_launch<P: Provider>(provider: &mut P, limit: &mut Limit) -> Result<Approval, Failure> {
    let grant = limit.run(|l| provider.review(l))?;
    limit.narrow(grant.expires)?;
    if !grant.isolated_server
        || grant.selected_profile == [0; 16]
        || !valid_application(
            grant.client_id,
            grant.redirect_port,
            grant.service_approved,
            grant.account_consent,
        )
    {
        return Err(Failure::Denied);
    }
    Ok(grant)
}

fn authenticate<P: Provider>(
    provider: &mut P,
    mut limit: Limit,
    client_id: [u8; 16],
    port: u16,
) -> Result<Ticket<P::Session>, Failure> {
    let hex = format!("{:032x}", u128::from_be_bytes(client_id));
    let id = format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    );
    let identity = {
        let attempt = pkce::Attempt::new()?;
        let url = attempt.authorize_url(&id, port);
        let request =
            limit.run(|limit| provider.browser(BrowserRequest::new(&url, port, limit)))?;
        let code = callback::parse(&request, port, attempt.state())?;
        let form = attempt.token_form(&id, port, &code);
        drop((request, code, url));
        limit.run(|limit| provider.redeem(TOKEN, &form, limit))?
    };
    limit.narrow(identity.expires)?;
    let profile = identity.profile;
    if !identity.owns_java
        || !identity.multiplayer
        || profile.uuid == [0; 16]
        || ExpectedProfile::new(profile.uuid, &profile.name).is_err()
    {
        return Err(Failure::Denied);
    }
    Ok(Ticket {
        limit,
        profile,
        session: identity.session,
    })
}

enum State<S> {
    Fresh(Cancellation),
    Confirmed {
        ticket: Ticket<S>,
        client_id: [u8; 16],
        port: u16,
    },
    Authorized(Ticket<S>),
    Opened(Ticket<S>),
    // Only the final time bound survives the one-use service exchange.
    Joined(Instant),
    Spent,
}

/// One worker, one browser attempt, one local connection, one challenge.
/// A reconnect always requires a fresh approval.
pub struct LocalAccount<P: Provider> {
    provider: P,
    state: State<P::Session>,
}

impl<P: Provider> LocalAccount<P> {
    pub fn new(provider: P) -> Self {
        Self {
            provider,
            state: State::Fresh(Cancellation::default()),
        }
    }

    fn take(&mut self) -> State<P::Session> {
        std::mem::replace(&mut self.state, State::Spent)
    }

    fn revalidate(&mut self, limit: &mut Limit) -> Result<(), Failure> {
        let until = limit.run(|limit| self.provider.revalidate(limit))?;
        limit.narrow(until)
    }
}

impl<P: Provider> Account for LocalAccount<P> {
    type Channel = P::Channel;

    fn set_cancellation(&mut self, cancel: Cancellation) {
        match &mut self.state {
            State::Fresh(token) => *token = cancel,
            State::Confirmed { ticket, .. } => ticket.limit.cancel = cancel,
            _ => {}
        }
    }

    fn selection_cancellation(&self) -> Cancellation {
        match &self.state {
            State::Confirmed { ticket, .. } | State::Authorized(ticket) | State::Opened(ticket) => {
                ticket.limit.selection.clone()
            }
            _ => Cancellation::default(),
        }
    }

    fn abort_login(&mut self) {
        // The caller can retain this account after the login stream closes.
        // Release any unused session and require fresh consent to reconnect.
        drop(self.take());
    }

    fn authorize(&mut self, deadline: Instant) -> Result<Player, Error> {
        let ticket = match self.take() {
            State::Fresh(cancel) => {
                let mut limit = Limit {
                    cancel,
                    ..Limit::new(deadline)
                };
                let grant = review_launch(&mut self.provider, &mut limit)?;
                let ticket = authenticate(
                    &mut self.provider,
                    limit,
                    grant.client_id,
                    grant.redirect_port,
                )?;
                if ticket.profile.uuid != grant.selected_profile {
                    return Err(Error::Authorization);
                }
                ticket
            }
            State::Confirmed {
                mut ticket,
                client_id,
                port,
            } => {
                ticket.limit.narrow(deadline)?;
                let grant = review_launch(&mut self.provider, &mut ticket.limit)?;
                if grant.client_id != client_id
                    || grant.redirect_port != port
                    || grant.selected_profile != ticket.profile.uuid
                {
                    return Err(Error::Authorization);
                }
                ticket
            }
            _ => return Err(Error::Authorization),
        };
        ticket.limit.check()?;
        let selected = Player {
            uuid: ticket.profile.uuid,
            name: ticket.profile.name.clone(),
        };
        self.state = State::Authorized(ticket);
        Ok(selected)
    }

    fn login_expiry(&self) -> Option<Instant> {
        match &self.state {
            State::Authorized(ticket) | State::Opened(ticket) => Some(ticket.limit.deadline()),
            State::Joined(until) => Some(*until),
            _ => None,
        }
    }

    fn open(&mut self, endpoint: SocketAddr, deadline: Instant) -> Result<P::Channel, Error> {
        let State::Authorized(mut ticket) = self.take() else {
            return Err(Error::Authorization);
        };
        ticket.limit.narrow(deadline)?;
        if endpoint != LOCAL {
            return Err(Error::Authorization);
        }
        self.revalidate(&mut ticket.limit)?;
        let channel = ticket.limit.run(|limit| self.provider.open(LOCAL, limit))?;
        let peer = ticket
            .limit
            .run(|_| channel.peer().map_err(|_| Failure::Denied))?;
        if peer != LOCAL {
            return Err(Error::Authorization);
        }
        self.state = State::Opened(ticket);
        Ok(channel)
    }

    fn join(&mut self, player: &Player, hash: &str, deadline: Instant) -> Result<(), Error> {
        let State::Opened(mut ticket) = self.take() else {
            return Err(Error::Authorization);
        };
        ticket.limit.narrow(deadline)?;
        if player.uuid != ticket.profile.uuid
            || player.name != ticket.profile.name
            || !signed_hash(hash)
        {
            return Err(Error::Authorization);
        }
        self.revalidate(&mut ticket.limit)?;
        ticket.limit.run(|limit| {
            self.provider
                .join(ticket.session, &ticket.profile, hash, limit)
        })?;
        self.state = State::Joined(ticket.limit.deadline());
        Ok(())
    }
}

// Canonical Java signed 160-bit hexadecimal text from the server challenge.
fn signed_hash(hash: &str) -> bool {
    let digits = hash.strip_prefix('-').unwrap_or(hash);
    if digits.starts_with('0') {
        return hash == "0";
    }
    if digits.len() == 40 && digits.as_bytes()[0] >= b'8' {
        return hash == "-8000000000000000000000000000000000000000";
    }
    (1..=40).contains(&digits.len())
        && digits
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
