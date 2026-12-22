//! Trusted launcher handoff. No credentials or provider handles cross into the UI.
use crate::{
    account::{Discovery, DiscoveryProvider, Failure, LocalAccount, PendingProfile},
    host::{self, Launch},
    online::Player,
};
use std::{
    sync::mpsc::{self, SyncSender},
    thread::{self, JoinHandle},
    time::Instant,
};

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Account(Failure),
    Worker,
    NotReady,
    Host(host::Error),
}

enum State<P: DiscoveryProvider> {
    Checking(JoinHandle<Result<PendingProfile<P>, Failure>>),
    Offered(PendingProfile<P>),
    Closed,
}

/// One explicit discovery request. Drop or cancel it before starting a replacement.
#[must_use]
pub struct Selection<P: DiscoveryProvider> {
    owner: Discovery,
    state: State<P>,
    deadline: Instant,
}

impl<P: DiscoveryProvider> Selection<P> {
    pub fn start(provider: P, deadline: Instant) -> Result<Self, Error>
    where
        P: Send + 'static,
        P::Session: Send,
    {
        if Instant::now() >= deadline {
            return Err(Error::Account(Failure::Timeout));
        }
        let mut owner = Discovery::default();
        let attempt = owner.begin();
        let worker = thread::Builder::new()
            .name("kestrel-selection".into())
            .spawn(move || attempt.discover(provider, deadline))
            .map_err(|_| Error::Worker)?;
        Ok(Self {
            owner,
            state: State::Checking(worker),
            deadline,
        })
    }

    /// Signal cancellation without waiting for an outstanding provider operation.
    pub fn cancel(&mut self) {
        self.owner.cancel();
        self.state = State::Closed;
    }

    /// Never wait for interactive login on the launcher thread. An offer can
    /// expire between frames, including while waiting for user confirmation.
    pub fn poll(&mut self) -> Result<Option<&Player>, Error> {
        if matches!(self.state, State::Closed) {
            return Err(Error::Account(Failure::Cancelled));
        }
        if Instant::now() >= self.deadline {
            self.cancel();
            return Err(Error::Account(Failure::Timeout));
        }
        if let State::Checking(job) = &self.state {
            if !job.is_finished() {
                return Ok(None);
            }
            let State::Checking(job) = std::mem::replace(&mut self.state, State::Closed) else {
                unreachable!()
            };
            let result = job
                .join()
                .map_err(|_| Error::Worker)
                .and_then(|r| r.map_err(Error::Account));
            match result {
                Ok(ticket) => self.state = State::Offered(ticket),
                Err(error) => {
                    self.cancel();
                    return Err(error);
                }
            }
        }
        if let State::Offered(profile) = &self.state
            && let Err(error) = profile.valid_until()
        {
            self.cancel();
            return Err(Error::Account(error));
        }
        match &self.state {
            State::Offered(profile) => Ok(Some(profile.profile())),
            _ => unreachable!(),
        }
    }

    /// Requires the exact player previously offered. A fresh launch review
    /// still runs on the host worker before any game connection is permitted.
    pub fn confirm(self, selected: &Player, mut plan: Launch<()>) -> Result<Prepared<P>, Error> {
        let offer = match self.state {
            State::Offered(offer) => offer,
            State::Checking(_) => return Err(Error::NotReady),
            State::Closed => return Err(Error::Account(Failure::Cancelled)),
        };
        plan.deadline = plan
            .deadline
            .min(offer.valid_until().map_err(Error::Account)?);
        plan.validate().map_err(Error::Host)?;
        let account = offer.confirm(selected).map_err(Error::Account)?;
        let Launch {
            terrain,
            resources,
            options,
            deadline,
            trial,
            account: (),
        } = plan;
        Ok(Prepared {
            owner: self.owner,
            launch: Launch {
                account,
                terrain,
                resources,
                options,
                deadline,
                trial,
            },
        })
    }
}

/// Keeps selection alive after the launcher panel closes.
#[must_use]
pub struct Prepared<P: DiscoveryProvider> {
    owner: Discovery,
    launch: Launch<LocalAccount<P>>,
}

impl<P: DiscoveryProvider> Prepared<P> {
    /// For trusted alternate hosts. Retain the owner through viewport delivery.
    pub fn into_parts(self) -> (Discovery, Launch<LocalAccount<P>>) {
        (self.owner, self.launch)
    }

    /// Own the main event loop. Return promptly from on_end and send the
    /// single-use reply to the launcher for a fresh decision, or drop to exit.
    pub fn run(self, on_end: impl FnMut(host::Ended, Resume<P>)) -> Result<(), host::Error>
    where
        P: Send + 'static,
        P::Session: Send,
        P::Channel: Send + 'static,
    {
        host::run_supervised(self.launch, bridge(self.owner, on_end))
    }
}

/// Only the event-loop closure holds the receiver. Exiting the loop revokes
/// a queued selection even if its launcher worker is still running.
fn bridge<P: DiscoveryProvider>(
    owner: Discovery,
    mut on_end: impl FnMut(host::Ended, Resume<P>),
) -> impl FnMut(host::Ended, host::Reconnect<LocalAccount<P>>) {
    let (tx, rx) = mpsc::sync_channel(1);
    let mut first = Some(owner);
    move |reason, reply| {
        // The host calls this only after fully tearing down one session.
        drop(first.take().or_else(|| rx.try_recv().ok()));
        on_end(
            reason,
            Resume {
                reply,
                owners: tx.clone(),
            },
        );
    }
}

pub struct Resume<P: DiscoveryProvider> {
    reply: host::Reconnect<LocalAccount<P>>,
    owners: SyncSender<Discovery>,
}

impl<P: DiscoveryProvider> Resume<P> {
    pub fn open(self, next: Prepared<P>) -> Result<(), host::Error> {
        next.launch.validate()?;
        self.owners
            .try_send(next.owner)
            .map_err(|_| host::Error::Worker)?;
        self.reply.open(next.launch)
    }
}
