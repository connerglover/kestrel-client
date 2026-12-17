//! Local decisions for sensitive plugin requests. No DNS, network, files,
//! general-purpose commands, executable callbacks or guest-controlled UI.
//!
//! The trusted supervisor owns one [Broker]. It supplies installation facts,
//! monotonic timestamps and the identity of the calling worker. The plugin
//! never gets a handle to this API. Approval changes policy only. A future
//! trusted dispatcher must [Broker::consume] the exact live operation once,
//! immediately before attempting it. Keep the [Dispatch] for that attempt,
//! abort transport work on invalidation and pass redirects to [Broker::redirect].
//! The broker signals cancellation. Only the transport can close a connection.
//!
//! Long-lived choices survive session changes within a process. A durable
//! storage adapter and permission UI are separate integration tasks. No
//! permissions are imported from themes, packages or shared profiles.
#![forbid(unsafe_code)]

mod scope;

pub use scope::{Data, Endpoint, Operation};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

pub const MAX_PENDING: usize = 32;
pub const MAX_PER_PLUGIN: usize = 4;
pub const MAX_REDIRECTS: usize = 5;
pub const REQUEST_TTL: Duration = Duration::from_secs(60);
pub const CONFIRMATION: &str = "ENABLE EXPERT MODE";
const MAX_ACTIVE: usize = 64;
const MAX_GRANTS: usize = 1024;
const MAX_PROMPTS_PER_MINUTE: u8 = 12;

/// Received from trusted controls only. No preselected choices.
#[derive(Default, Debug, Clone, Copy)]
pub struct Acknowledgment {
    pub reached_end: bool,
    pub device_and_data: bool,
    pub privacy_and_account: bool,
    pub emergency_lockdown: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    ExpertRequired,
    Locked,
    InvalidScope,
    Stale,
    Expired,
    NotApproved,
    Denied,
    Duplicate,
    Capacity,
    RateLimited,
    RedirectLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Installation {
    /// Local stable plugin identity, assigned by the supervisor.
    pub plugin: u64,
    /// Changes on every reinstall, update, publisher or permission change.
    pub generation: u64,
    pub package_digest: [u8; 32],
    pub publisher_digest: [u8; 32],
}

/// Opaque process-local IDs. Authenticate callers in the supervisor. IDs are
/// correlation keys only, never bearer credentials supplied to guest code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Activation(u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequestId(u64);

fn fresh() -> Result<u64, Error> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    SEQUENCE
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
        .map_err(|_| Error::Capacity)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    AllowOnce,
    AllowSession,
    AllowAlways,
    Deny,
    NeverAsk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending(RequestId),
    Ready(RequestId),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Scope {
    pub profile: u64,
    pub installation: Installation,
    pub operation: Operation,
}

/// Display the trusted package identity, scope and lifetime with this request.
/// The host derives a purpose label from the selected operation.
#[derive(Debug)]
pub struct Prompt {
    pub id: RequestId,
    pub scope: Scope,
    pub expires: Instant,
    activation: Activation,
    state: State,
    ancestors: Vec<(RequestId, Operation)>,
}

impl Prompt {
    /// Earlier operations in order, for trusted redirect disclosure.
    pub fn redirected_from(&self) -> impl Iterator<Item = &Operation> {
        self.ancestors.iter().map(|(_, op)| op)
    }
}

#[derive(Debug)]
enum State {
    Pending,
    Ready,
    // Only the broker owns a strong reference. Removing a request for
    // any reason invalidates its dispatch, even if the broker is dropped.
    Dispatched(Arc<()>),
}

/// One attempt only. The trusted worker must check liveness before each
/// stage (including DNS and delivery of a response), abort on cancellation
/// and drop this handle when finished. Never pass it to a plugin.
#[must_use = "hold the dispatch until completion, cancellation or redirect"]
#[derive(Debug)]
pub struct Dispatch {
    id: RequestId,
    expires: Instant,
    live: Weak<()>,
}

impl Dispatch {
    pub fn is_live(&self, now: Instant) -> bool {
        now < self.expires && self.live.strong_count() != 0
    }
}

struct Active {
    installation: Installation,
    declared: Vec<Operation>,
    rate_start: Instant,
    prompts: u8,
}

pub struct Broker {
    profile: u64,
    expert: bool,
    locked: bool,
    active: BTreeMap<Activation, Active>,
    requests: BTreeMap<RequestId, Prompt>,
    grants: BTreeMap<Scope, Choice>,
}

impl Broker {
    pub fn new(profile: u64) -> Self {
        Self {
            profile,
            expert: false,
            locked: false,
            active: BTreeMap::new(),
            requests: BTreeMap::new(),
            grants: BTreeMap::new(),
        }
    }

    pub fn enable_expert(&mut self, ack: Acknowledgment, phrase: &str) -> Result<(), Error> {
        if self.locked {
            return Err(Error::Locked);
        }
        if !(ack.reached_end
            && ack.device_and_data
            && ack.privacy_and_account
            && ack.emergency_lockdown
            && phrase == CONFIRMATION)
        {
            return Err(Error::ExpertRequired);
        }
        self.expert = true;
        Ok(())
    }

    /// Use on material risk-notice changes too. Older approvals are invalidated.
    pub fn disable_expert(&mut self) {
        self.expert = false;
        self.active.clear();
        self.requests.clear();
        self.grants.clear();
    }

    /// Irreversible for this broker. A fresh recovery session starts closed.
    pub fn lockdown(&mut self) {
        self.locked = true;
        self.disable_expert();
    }

    /// Call even if the profile ID is unchanged after an account or session change.
    pub fn new_session(&mut self, profile: u64) {
        self.profile = profile;
        self.active.clear();
        self.requests.clear();
        self.grants.retain(|_, c| *c != Choice::AllowSession);
    }

    fn check_enabled(&self) -> Result<(), Error> {
        if self.locked {
            Err(Error::Locked)
        } else if !self.expert {
            Err(Error::ExpertRequired)
        } else {
            Ok(())
        }
    }

    /// Trusted activation after package review. Only these exact operations
    /// can ever queue. No implied grant for the current game server.
    pub fn activate(
        &mut self,
        installation: Installation,
        declared: Vec<Operation>,
        now: Instant,
    ) -> Result<Activation, Error> {
        self.check_enabled()?;
        if declared.is_empty() || declared.len() > 64 {
            return Err(Error::InvalidScope);
        }
        if self.active.len() >= MAX_ACTIVE {
            return Err(Error::Capacity);
        }
        if self
            .active
            .values()
            .any(|a| a.installation.plugin == installation.plugin)
        {
            return Err(Error::Duplicate);
        }
        let key = Activation(fresh()?);
        self.active.insert(
            key,
            Active {
                installation,
                declared,
                rate_start: now,
                prompts: 0,
            },
        );
        Ok(key)
    }

    /// Invalidate an install before uninstall, update, downgrade or reactivation.
    pub fn remove(&mut self, plugin: u64) {
        self.active.retain(|_, a| a.installation.plugin != plugin);
        self.revoke(plugin, None);
    }

    /// None revokes this plugin across all profiles. Any pending or approved
    /// request in the revoked scope is canceled, including unused one-shot IDs.
    pub fn revoke(&mut self, plugin: u64, profile: Option<u64>) {
        let keep =
            |s: &Scope| s.installation.plugin != plugin || profile.is_some_and(|p| p != s.profile);
        self.grants.retain(|s, _| keep(s));
        self.requests.retain(|_, p| keep(&p.scope));
    }

    pub fn revoke_scope(&mut self, scope: &Scope) {
        self.grants.remove(scope);
        self.requests.retain(|_, p| {
            p.scope.profile != scope.profile
                || p.scope.installation != scope.installation
                || (p.scope.operation != scope.operation
                    && !p.redirected_from().any(|op| *op == scope.operation))
        });
    }

    pub fn grants(&self) -> impl Iterator<Item = (&Scope, Choice)> {
        self.grants.iter().map(|(s, c)| (s, *c))
    }

    pub fn pending(&mut self, now: Instant) -> impl Iterator<Item = &Prompt> {
        self.expire(now);
        self.requests
            .values()
            .filter(|p| matches!(p.state, State::Pending))
    }

    fn expire(&mut self, now: Instant) {
        self.requests.retain(|_, p| {
            now < p.expires
                && !matches!(&p.state, State::Dispatched(token) if Arc::weak_count(token) == 0)
        });
    }

    /// A cancellation racing a redirect also invalidates the successor.
    pub fn cancel(&mut self, id: RequestId) {
        self.requests
            .retain(|key, p| *key != id && !p.ancestors.iter().any(|(old, _)| *old == id));
    }

    pub fn request(
        &mut self,
        key: Activation,
        operation: Operation,
        now: Instant,
    ) -> Result<Status, Error> {
        let expires = now.checked_add(REQUEST_TTL).ok_or(Error::Expired)?;
        self.queue(key, operation, now, expires, Vec::new())
    }

    /// End the dispatched HTTPS attempt before checking the proposed next
    /// hop. Reuse only the trusted identity and original deadline. Every hop
    /// needs its own declared destination, disclosure and grant.
    pub fn redirect(
        &mut self,
        source: Dispatch,
        destination: Endpoint,
        data: Data,
        now: Instant,
    ) -> Result<Status, Error> {
        self.check_enabled()?;
        let mut previous = self.requests.remove(&source.id).ok_or(Error::Stale)?;
        if now >= previous.expires {
            return Err(Error::Expired);
        }
        if !matches!(previous.scope.operation, Operation::Https { .. }) {
            return Err(Error::InvalidScope);
        }
        if previous.ancestors.len() >= MAX_REDIRECTS {
            return Err(Error::RedirectLimit);
        }
        previous
            .ancestors
            .push((previous.id, previous.scope.operation));
        let next = Operation::Https { destination, data };
        if previous.ancestors.iter().any(|(_, op)| *op == next) {
            return Err(Error::InvalidScope);
        }
        self.queue(
            previous.activation,
            next,
            now,
            previous.expires,
            previous.ancestors,
        )
    }

    fn queue(
        &mut self,
        key: Activation,
        operation: Operation,
        now: Instant,
        expires: Instant,
        ancestors: Vec<(RequestId, Operation)>,
    ) -> Result<Status, Error> {
        self.check_enabled()?;
        self.expire(now);
        let active = self.active.get_mut(&key).ok_or(Error::Stale)?;
        if !active.declared.contains(&operation) {
            return Err(Error::InvalidScope);
        }
        let scope = Scope {
            profile: self.profile,
            installation: active.installation,
            operation,
        };
        let approved = match self.grants.get(&scope) {
            Some(Choice::NeverAsk) => return Err(Error::Denied),
            Some(Choice::AllowSession | Choice::AllowAlways) => true,
            _ => false,
        };
        if self.requests.values().any(|p| p.scope == scope) {
            return Err(Error::Duplicate);
        }
        if self.requests.len() >= MAX_PENDING
            || self
                .requests
                .values()
                .filter(|p| p.activation == key)
                .count()
                >= MAX_PER_PLUGIN
        {
            return Err(Error::Capacity);
        }
        if !approved {
            if now.saturating_duration_since(active.rate_start) >= Duration::from_secs(60) {
                active.rate_start = now;
                active.prompts = 0;
            }
            if active.prompts >= MAX_PROMPTS_PER_MINUTE {
                return Err(Error::RateLimited);
            }
            active.prompts += 1;
        }
        let id = RequestId(fresh()?);
        self.requests.insert(
            id,
            Prompt {
                id,
                scope,
                expires,
                activation: key,
                state: if approved {
                    State::Ready
                } else {
                    State::Pending
                },
                ancestors,
            },
        );
        Ok(if approved {
            Status::Ready(id)
        } else {
            Status::Pending(id)
        })
    }

    /// Only the trusted permission surface can call this. A successful deny
    /// removes the request. It never transitions it to a dispatchable state.
    pub fn decide(&mut self, id: RequestId, choice: Choice, now: Instant) -> Result<(), Error> {
        self.check_enabled()?;
        let request = self.requests.get_mut(&id).ok_or(Error::Stale)?;
        if now >= request.expires {
            self.cancel(id);
            return Err(Error::Expired);
        }
        if !matches!(request.state, State::Pending) {
            return Err(Error::Stale);
        }
        if matches!(
            choice,
            Choice::AllowSession | Choice::AllowAlways | Choice::NeverAsk
        ) {
            if self.grants.len() >= MAX_GRANTS {
                self.cancel(id);
                return Err(Error::Capacity);
            }
            self.grants.insert(request.scope.clone(), choice);
        }
        match choice {
            Choice::Deny | Choice::NeverAsk => self.cancel(id),
            _ => request.state = State::Ready,
        }
        Ok(())
    }

    /// One call per attempted operation. A premature or mismatched attempt
    /// consumes the approval too. Replays cannot issue a second dispatch.
    /// In-flight attempts count towards both queue limits until dropped.
    pub fn consume(
        &mut self,
        key: Activation,
        id: RequestId,
        operation: &Operation,
        now: Instant,
    ) -> Result<Dispatch, Error> {
        self.check_enabled()?;
        let request = self.requests.get_mut(&id).ok_or(Error::Stale)?;
        if now >= request.expires {
            self.cancel(id);
            return Err(Error::Expired);
        }
        match request.state {
            State::Pending => {
                self.cancel(id);
                return Err(Error::NotApproved);
            }
            State::Dispatched(_) => return Err(Error::Stale),
            State::Ready => {}
        }
        if request.activation != key
            || request.scope.profile != self.profile
            || self.active.get(&key).map(|a| a.installation) != Some(request.scope.installation)
            || request.scope.operation != *operation
        {
            self.cancel(id);
            return Err(Error::Stale);
        }
        let token = Arc::new(());
        let live = Arc::downgrade(&token);
        request.state = State::Dispatched(token);
        Ok(Dispatch {
            id,
            expires: request.expires,
            live,
        })
    }
}
