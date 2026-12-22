//! First-time player selection. Discovery never opens a game channel.
use super::{
    Failure, Limit, LocalAccount, Provider, State, Ticket, authenticate, valid_application,
};
use crate::online::{Cancellation, Player};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

pub struct DiscoveryApproval {
    pub client_id: [u8; 16],
    pub redirect_port: u16,
    pub expires: Instant,
    pub service_approved: bool,
    pub account_consent: bool,
}

/// The trusted provider checks current registration and permission to look
/// up a player. Launch always requires a separate, profile-bound review.
pub trait DiscoveryProvider: Provider {
    fn review_discovery(&mut self, limit: &Limit) -> Result<DiscoveryApproval, Failure>;
}

/// Keep alive through viewport delivery. Replacing or closing the selector
/// revokes the previous attempt, even after confirmation.
#[derive(Default)]
pub struct Discovery {
    current: Option<Arc<AtomicBool>>,
}
impl Discovery {
    pub fn begin(&mut self) -> DiscoveryAttempt {
        self.cancel();
        let flag = Arc::new(AtomicBool::new(false));
        self.current = Some(flag.clone());
        DiscoveryAttempt(Cancellation::from_flag(flag))
    }

    pub fn cancel(&mut self) {
        if let Some(flag) = self.current.take() {
            flag.store(true, Ordering::Release);
        }
    }
}
impl Drop for Discovery {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Single-use handle for a discovery worker.
pub struct DiscoveryAttempt(Cancellation);
impl DiscoveryAttempt {
    pub fn discover<P: DiscoveryProvider>(
        self,
        mut provider: P,
        deadline: Instant,
    ) -> Result<PendingProfile<P>, Failure> {
        let mut limit = Limit {
            selection: self.0,
            ..Limit::new(deadline)
        };
        let grant = limit.run(|l| provider.review_discovery(l))?;
        limit.narrow(grant.expires)?;
        let client_id = grant.client_id;
        let port = grant.redirect_port;
        if !valid_application(
            client_id,
            port,
            grant.service_approved,
            grant.account_consent,
        ) {
            return Err(Failure::Denied);
        }
        let ticket = authenticate(&mut provider, limit, client_id, port)?;
        ticket.limit.check()?;
        Ok(PendingProfile {
            ticket,
            provider,
            client_id,
            port,
        })
    }
}

/// Expose only the verified name and UUID for explicit selection. Dismissing
/// this value drops the provider's unused session.
pub struct PendingProfile<P: Provider> {
    ticket: Ticket<P::Session>,
    provider: P,
    client_id: [u8; 16],
    port: u16,
}
impl<P: Provider> PendingProfile<P> {
    pub(crate) fn valid_until(&self) -> Result<Instant, Failure> {
        self.ticket.limit.check()?;
        Ok(self.ticket.limit.deadline())
    }

    pub fn profile(&self) -> &Player {
        &self.ticket.profile
    }

    pub fn confirm(self, selected: &Player) -> Result<LocalAccount<P>, Failure> {
        self.ticket.limit.check()?;
        if selected.uuid != self.profile().uuid || selected.name != self.profile().name {
            return Err(Failure::Denied);
        }
        Ok(LocalAccount {
            provider: self.provider,
            state: State::Confirmed {
                ticket: self.ticket,
                client_id: self.client_id,
                port: self.port,
            },
        })
    }
}
