// SPDX-License-Identifier: GPL-3.0-only
//! HOST-04. Synthetic offers establish compatibility only. No fixture provides
//! consent, an authenticated peer, an entitlement or a live game session.
#![forbid(unsafe_code)]

use kestrel_core::host::{
    Capability, Display, DryRun, Edition, Offer, Reason, Runtime, Version, validate_offer,
};

// Pin the supported contract independently of the implementation's defaults.
const ABI: Version = Version { major: 1, minor: 0 };
const HOOKS: [Capability; 9] = [
    Capability::Disconnect,
    Capability::FrameSnapshots,
    Capability::ResourcePacks,
    Capability::WorldPersistence,
    Capability::NativeSession,
    Capability::TrustedActions,
    Capability::OfflineRights,
    Capability::SharedHud,
    Capability::WorldGraph,
];
const MODES: [Display; 2] = [Display::HudOnly, Display::WorldAndHud];

fn fixture(hooks: &[(Capability, Version)]) -> Offer<'_> {
    Offer {
        edition: Edition::Java,
        game_version: "1.8.9",
        abi: ABI,
        runtime: Runtime::NativeRust,
        capabilities: hooks,
    }
}

fn reject_both(offer: &Offer<'_>) {
    for display in MODES {
        let result = validate_offer(offer, display);
        assert!(
            matches!(result, DryRun::Incompatible(_)),
            "unexpected {result:?} for {display:?} with {offer:?}"
        );
    }
}

#[test]
fn every_hook_subset_is_checked_against_each_display_contract() {
    // The last hook adds the world graph. The first eight are mandatory even
    // for the HUD. A complete offer still cannot grant access to gameplay.
    for mask in 0_u16..512 {
        let hooks: Vec<_> = HOOKS
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, &hook)| (hook, ABI))
            .collect();
        for display in MODES {
            let expected = match display {
                Display::HudOnly => mask & 0xff == 0xff,
                Display::WorldAndHud => mask == 0x1ff,
            };
            let compatible = match validate_offer(&fixture(&hooks), display) {
                DryRun::CompatibleButUnverified => true,
                DryRun::Incompatible(_) => false,
            };
            assert_eq!(compatible, expected, "{display:?} with mask {mask:#011b}");
        }
    }
}

#[test]
fn reject_near_matches_and_non_target_peers_even_with_all_hooks() {
    let hooks = HOOKS.map(|hook| (hook, ABI));
    let mut offer = fixture(&hooks);
    for version in [
        "",
        "1.8",
        "1.8.8",
        "1.8.10",
        "1.08.9",
        "1.8.9.0",
        "1.8.9-pre1",
        " 1.8.9",
        "1.8.9\n",
        "1.8.9\0",
        "1.8.９",
        "26.3",
    ] {
        offer.game_version = version;
        reject_both(&offer);
    }
    reject_both(&Offer {
        edition: Edition::Other,
        ..fixture(&hooks)
    });
    reject_both(&Offer {
        runtime: Runtime::Other,
        ..fixture(&hooks)
    });
}

#[test]
fn abi_skew_rejected_in_both_modes() {
    let hooks = HOOKS.map(|hook| (hook, ABI));
    for (major, minor) in [(0, 0), (0, u16::MAX), (1, 1), (1, u16::MAX), (2, 0)] {
        let offer = Offer {
            abi: Version { major, minor },
            ..fixture(&hooks)
        };
        for display in MODES {
            assert_eq!(
                validate_offer(&offer, display),
                DryRun::Incompatible(Reason::Abi),
                "ABI {major}.{minor} for {display:?}"
            );
        }
    }
}

#[test]
fn mixed_version_duplicate_preserves_first_failure() {
    // A pair stays below the size limit even when duplicating WorldGraph.
    // Entry validation must precede both duplicate and missing-hook checks.
    let newer = Version { major: 1, minor: 1 };
    for hook in HOOKS {
        for versions in [[ABI, newer], [newer, ABI]] {
            let hooks = versions.map(|version| (hook, version));
            for display in MODES {
                assert_eq!(
                    validate_offer(&fixture(&hooks), display),
                    DryRun::Incompatible(Reason::UnsupportedVersion(hook)),
                    "{hooks:?} for {display:?}"
                );
            }
        }
    }
}

#[test]
fn every_advertised_hook_requires_a_supported_version_even_when_optional() {
    let mut hooks = HOOKS.map(|hook| (hook, ABI));
    for version in [
        Version { major: 0, minor: 0 },
        Version { major: 1, minor: 1 },
        Version { major: 2, minor: 0 },
        Version {
            major: u16::MAX,
            minor: u16::MAX,
        },
    ] {
        for i in 0..hooks.len() {
            hooks[i].1 = version;
            reject_both(&fixture(&hooks));
            hooks[i].1 = ABI;
        }
    }
}

#[test]
fn surplus_unknown_hook_cannot_be_ignored_in_any_position() {
    // Keep the list within the supported size to isolate unknown-hook rejection.
    let hud = &HOOKS.map(|hook| (hook, ABI))[..8];
    for i in 0..=hud.len() {
        let mut hooks = hud.to_vec();
        hooks.insert(i, (Capability::Unknown, ABI));
        for display in MODES {
            assert_eq!(
                validate_offer(&fixture(&hooks), display),
                DryRun::Incompatible(Reason::UnknownCapability),
                "unknown hook at index {i} for {display:?}"
            );
        }
    }
}
