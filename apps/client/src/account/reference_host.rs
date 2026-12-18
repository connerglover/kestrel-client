//! Account integration for the isolated development reference. Only the
//! trusted supervisor can supply an approved authority. No service is installed.
use super::{
    Approval, BrowserRequest, DiscoveryApproval, DiscoveryProvider, Failure, Identity, Limit,
    LocalAccount, Provider, dial, valid_application,
};
use crate::{
    online::{LOCAL, LocalStream, Player},
    reference, supervisor,
};
use std::{
    net::{SocketAddr, TcpStream},
    time::Instant,
};
use zeroize::Zeroizing;

#[cfg(test)]
mod policy_tests;
#[cfg(test)]
mod tests;

/// A fresh decision from the trusted owner of the live reference.
/// Never construct from files, launcher arguments, plugins or a status reply.
pub struct ReferenceReview {
    pub launch: Approval,
    /// Opaque nonzero identity of this specific running instance. A restart
    /// or a different listener must invalidate it even at the same address.
    pub instance: [u8; 16],
    pub owner_started: bool,
    pub listener_verified: bool,
    pub runtime_verified: bool,
    pub logging_verified: bool,
    pub online_mode: bool,
}

/// Authority required to use the reference host. There is no generic HTTP
/// client or token store here. An approved implementation must independently
/// verify every decision, respect the shared limit and redact all diagnostics.
pub trait ReferenceService {
    /// An opaque, one-use session. Erase private material on drop.
    type Session;
    fn review_discovery(&mut self, limit: &Limit) -> Result<DiscoveryApproval, Failure>;
    /// Check the live instance, registration, permissions and selected player.
    /// Subsequent calls recheck the same grant without prompting or renewing it.
    fn review_reference(&mut self, limit: &Limit) -> Result<ReferenceReview, Failure>;
    /// Pass only to the approved system browser, without shell interpretation.
    fn launch_browser(&mut self, url: &str, limit: &Limit) -> Result<(), Failure>;
    /// Submit the form once with verified TLS, no redirects or retries.
    /// Return only a successful JSON response, bounded at 64 KiB while reading.
    fn exchange_code(
        &mut self,
        endpoint: &str,
        form: &str,
        limit: &Limit,
    ) -> Result<Zeroizing<Vec<u8>>, Failure>;
    /// Use the approved service chain to check entitlement and multiplayer
    /// permission. Do not persist the Microsoft token or expose it to the UI.
    fn verify_java(
        &mut self,
        access: &str,
        limit: &Limit,
    ) -> Result<Identity<Self::Session>, Failure>;
    /// Confirm only a successful join for this player and exact challenge.
    fn join(
        &mut self,
        session: Self::Session,
        player: &Player,
        hash: &str,
        limit: &Limit,
    ) -> Result<(), Failure>;
}

#[derive(PartialEq, Eq)]
struct Binding {
    client: [u8; 16],
    port: u16,
    player: [u8; 16],
    instance: [u8; 16],
}

impl Binding {
    fn checked(review: &ReferenceReview) -> Result<Self, Failure> {
        let grant = &review.launch;
        if !valid_application(
            grant.client_id,
            grant.redirect_port,
            grant.service_approved,
            grant.account_consent,
        ) || !grant.isolated_server
            || grant.selected_profile == [0; 16]
            || review.instance == [0; 16]
            || !review.owner_started
            || !review.listener_verified
            || !review.runtime_verified
            || !review.logging_verified
            || !review.online_mode
        {
            return Err(Failure::Denied);
        }
        Ok(Self {
            client: grant.client_id,
            port: grant.redirect_port,
            player: grant.selected_profile,
            instance: review.instance,
        })
    }
}

// Internal seam for scripted file, callback and stream tests. The public
// constructors always choose Native and never return a raw provider.
pub trait Platform {
    type Channel: LocalStream;
    fn inspect(&mut self, limit: &Limit) -> Result<(), Failure>;
    fn receive(
        &mut self,
        request: BrowserRequest<'_>,
        launch: impl FnOnce(&str, &Limit) -> Result<(), Failure>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure>;
    fn connect(&mut self, limit: &Limit) -> Result<Self::Channel, Failure>;
}

pub struct Native;
impl Platform for Native {
    type Channel = TcpStream;
    fn inspect(&mut self, limit: &Limit) -> Result<(), Failure> {
        reference::inspect_while(|| limit.check())
    }
    fn receive(
        &mut self,
        request: BrowserRequest<'_>,
        launch: impl FnOnce(&str, &Limit) -> Result<(), Failure>,
    ) -> Result<Zeroizing<Vec<u8>>, Failure> {
        request.receive(launch)
    }
    fn connect(&mut self, limit: &Limit) -> Result<Self::Channel, Failure> {
        dial::connect(limit)
    }
}

/// Use [LocalAccount::for_reference] for a known player or
/// [supervisor::Selection::start_reference] for first-time selection.
pub struct ReferenceProvider<S, I = Native> {
    service: S,
    platform: I,
    binding: Option<Binding>,
}

impl<S> ReferenceProvider<S> {
    fn new(service: S) -> Self {
        Self {
            service,
            platform: Native,
            binding: None,
        }
    }
}

impl<S: ReferenceService> LocalAccount<ReferenceProvider<S>> {
    /// Prepare a known player. Construction performs no I/O.
    pub fn for_reference(service: S) -> Self {
        Self::new(ReferenceProvider::new(service))
    }
}

impl<S: ReferenceService> supervisor::Selection<ReferenceProvider<S>> {
    /// Discovery alone never grants server access or opens a game socket.
    pub fn start_reference(service: S, deadline: Instant) -> Result<Self, supervisor::Error>
    where
        S: Send + 'static,
        S::Session: Send,
    {
        Self::start(ReferenceProvider::new(service), deadline)
    }
}

impl<S: ReferenceService, I: Platform> DiscoveryProvider for ReferenceProvider<S, I> {
    fn review_discovery(&mut self, limit: &Limit) -> Result<DiscoveryApproval, Failure> {
        self.service.review_discovery(limit)
    }
}

impl<S: ReferenceService, I: Platform> Provider for ReferenceProvider<S, I> {
    type Channel = I::Channel;
    type Session = S::Session;

    fn review(&mut self, limit: &Limit) -> Result<Approval, Failure> {
        let review = limit.run(|l| self.service.review_reference(l))?;
        self.binding = Some(Binding::checked(&review)?);
        Ok(review.launch)
    }

    fn browser(&mut self, request: BrowserRequest<'_>) -> Result<Zeroizing<Vec<u8>>, Failure> {
        self.platform.receive(request, |url, limit| {
            self.service.launch_browser(url, limit)
        })
    }

    fn redeem(
        &mut self,
        endpoint: &str,
        form: &str,
        limit: &Limit,
    ) -> Result<Identity<S::Session>, Failure> {
        if endpoint != super::TOKEN {
            return Err(Failure::Denied);
        }
        // Count transit time against the returned lifetime. No retry on an
        // ambiguous exchange. Only a fresh authorization supplies a new code.
        let start = Instant::now();
        let response = limit.run(|l| self.service.exchange_code(endpoint, form, l))?;
        let grant = super::microsoft::parse(&response, start)?;
        let mut remaining = Limit {
            deadline: limit.deadline().min(grant.expires),
            cancel: limit.cancel.clone(),
            selection: limit.selection.clone(),
        };
        let mut identity = remaining.run(|l| self.service.verify_java(grant.access, l))?;
        remaining.narrow(identity.expires)?;
        identity.expires = remaining.deadline();
        Ok(identity)
    }

    fn revalidate(&mut self, limit: &Limit) -> Result<Instant, Failure> {
        let binding = self.binding.as_ref().ok_or(Failure::Denied)?;
        // File evidence is necessary but cannot establish listener ownership.
        // Ask the authority again after file I/O, immediately before use.
        limit.run(|l| self.platform.inspect(l))?;
        let current = limit.run(|l| self.service.review_reference(l))?;
        if *binding != Binding::checked(&current)? {
            return Err(Failure::Denied);
        }
        Ok(current.launch.expires)
    }

    fn open(&mut self, endpoint: SocketAddr, limit: &Limit) -> Result<I::Channel, Failure> {
        if endpoint != LOCAL || self.binding.is_none() {
            return Err(Failure::Denied);
        }
        self.platform.connect(limit)
    }

    fn join(
        &mut self,
        session: S::Session,
        player: &Player,
        hash: &str,
        limit: &Limit,
    ) -> Result<(), Failure> {
        if self.binding.take().is_none_or(|b| b.player != player.uuid) {
            return Err(Failure::Denied);
        }
        self.service.join(session, player, hash, limit)
    }
}
