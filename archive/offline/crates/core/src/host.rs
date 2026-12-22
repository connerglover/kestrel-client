// SPDX-License-Identifier: GPL-3.0-only
//! HOST-04 compatibility checks for an already decoded description.
//! All fields are claims. This layer neither authenticates a peer nor issues
//! session, credential, input, resource or graphics authority.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

/// The initial dry-run revision. New minors require explicit review.
pub const V1: Version = Version { major: 1, minor: 0 };

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edition {
    Java,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Runtime {
    NativeRust,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Display {
    HudOnly,
    WorldAndHud,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    OfflineRights,
    NativeSession,
    WorldPersistence,
    ResourcePacks,
    TrustedActions,
    FrameSnapshots,
    SharedHud,
    Disconnect,
    WorldGraph,
    Unknown,
}

const REQUIRED: [Capability; 8] = [
    Capability::OfflineRights,
    Capability::NativeSession,
    Capability::WorldPersistence,
    Capability::ResourcePacks,
    Capability::TrustedActions,
    Capability::FrameSnapshots,
    Capability::SharedHud,
    Capability::Disconnect,
];

/// Preserve unknown entries and repeats when decoding. A map would hide
/// duplicate declarations. Do not include arbitrary metadata or secrets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Offer<'a> {
    pub edition: Edition,
    pub game_version: &'a str,
    pub abi: Version,
    pub runtime: Runtime,
    pub capabilities: &'a [(Capability, Version)],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    Game,
    Runtime,
    Abi,
    TooManyCapabilities,
    UnknownCapability,
    UnsupportedVersion(Capability),
    Duplicate(Capability),
    Missing(Capability),
}

/// Neither outcome enables a host. Even a perfect match leaves verification,
/// authorization, entitlement and device checks outstanding.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[must_use]
pub enum DryRun {
    Incompatible(Reason),
    CompatibleButUnverified,
}

/// Check only the declarations for the requested display path. The optional
/// world graph never substitutes for the post-world HUD pass or vice versa.
pub fn validate_offer(offer: &Offer<'_>, requested: Display) -> DryRun {
    use DryRun::Incompatible;

    if offer.edition != Edition::Java || offer.game_version != "1.8.9" {
        return Incompatible(Reason::Game);
    }
    if offer.runtime != Runtime::NativeRust {
        return Incompatible(Reason::Runtime);
    }
    if offer.abi != V1 {
        return Incompatible(Reason::Abi);
    }

    let declarations = offer.capabilities;
    if declarations.len() > REQUIRED.len() + 1 {
        return Incompatible(Reason::TooManyCapabilities);
    }
    for (i, &(capability, version)) in declarations.iter().enumerate() {
        if capability != Capability::WorldGraph && !REQUIRED.contains(&capability) {
            return Incompatible(Reason::UnknownCapability);
        }
        if version != V1 {
            return Incompatible(Reason::UnsupportedVersion(capability));
        }
        if declarations[..i]
            .iter()
            .any(|&(seen, _)| seen == capability)
        {
            return Incompatible(Reason::Duplicate(capability));
        }
    }
    let extra = match requested {
        Display::HudOnly => None,
        Display::WorldAndHud => Some(Capability::WorldGraph),
    };
    for capability in REQUIRED.into_iter().chain(extra) {
        if !declarations.contains(&(capability, V1)) {
            return Incompatible(Reason::Missing(capability));
        }
    }
    DryRun::CompatibleButUnverified
}

#[cfg(test)]
mod tests {
    use super::*;
    use DryRun::{CompatibleButUnverified, Incompatible};

    fn fixture(capabilities: &[(Capability, Version)]) -> Offer<'_> {
        Offer {
            edition: Edition::Java,
            game_version: "1.8.9",
            abi: V1,
            runtime: Runtime::NativeRust,
            capabilities,
        }
    }

    #[test]
    fn reject_downgrades_and_unreviewed_revisions() {
        let entries = REQUIRED.map(|cap| (cap, V1));
        for (major, minor) in [(0, u16::MAX), (1, 1), (2, 0), (u16::MAX, u16::MAX)] {
            let offer = Offer {
                abi: Version { major, minor },
                ..fixture(&entries)
            };
            assert_eq!(
                validate_offer(&offer, Display::HudOnly),
                Incompatible(Reason::Abi)
            );
        }
    }

    #[test]
    fn reject_duplicate_unknown_and_oversized_declarations() {
        let mut entries = REQUIRED.map(|cap| (cap, V1)).to_vec();
        for cap in REQUIRED {
            entries.push((cap, V1));
            assert_eq!(
                validate_offer(&fixture(&entries), Display::HudOnly),
                Incompatible(Reason::Duplicate(cap))
            );
            entries.pop();
        }
        entries.push((Capability::Unknown, V1));
        assert_eq!(
            validate_offer(&fixture(&entries), Display::HudOnly),
            Incompatible(Reason::UnknownCapability)
        );
        entries.push((Capability::WorldGraph, V1));
        assert_eq!(
            validate_offer(&fixture(&entries), Display::WorldAndHud),
            Incompatible(Reason::TooManyCapabilities)
        );
    }

    #[test]
    fn world_graph_and_hud_are_independent_claims() {
        let mut entries = REQUIRED.map(|cap| (cap, V1)).to_vec();
        assert_eq!(
            validate_offer(&fixture(&entries), Display::HudOnly),
            CompatibleButUnverified
        );
        assert_eq!(
            validate_offer(&fixture(&entries), Display::WorldAndHud),
            Incompatible(Reason::Missing(Capability::WorldGraph))
        );
        entries.push((Capability::WorldGraph, V1));
        assert_eq!(
            validate_offer(&fixture(&entries), Display::WorldAndHud),
            CompatibleButUnverified
        );
        entries.retain(|&(cap, _)| cap != Capability::SharedHud);
        for mode in [Display::HudOnly, Display::WorldAndHud] {
            assert_eq!(
                validate_offer(&fixture(&entries), mode),
                Incompatible(Reason::Missing(Capability::SharedHud))
            );
        }
    }
}
