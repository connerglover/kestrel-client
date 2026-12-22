// SPDX-License-Identifier: GPL-3.0-only
//! Offline server policy review. A label cannot authenticate a destination,
//! approve a session or grant permission to run a display.

use crate::profile::DisplaySet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Destination {
    Unknown,
    Proxy,
    Changed,
    Hypixel,
    Minemen,
    BedwarsPractice,
    Unsupported,
    Expired,
}

impl TryFrom<&str> for Destination {
    type Error = &'static str;

    fn try_from(label: &str) -> Result<Self, Self::Error> {
        match label {
            "unknown" => Ok(Self::Unknown),
            "proxy" => Ok(Self::Proxy),
            "changed" => Ok(Self::Changed),
            "hypixel" => Ok(Self::Hypixel),
            "minemen" => Ok(Self::Minemen),
            "bedwars-practice" => Ok(Self::BedwarsPractice),
            "unsupported" => Ok(Self::Unsupported),
            "expired" => Ok(Self::Expired),
            _ => Err("invalid server policy context"),
        }
    }
}

/// Explain the restriction without including any caller-supplied text.
pub fn warning(destination: Destination) -> &'static str {
    match destination {
        Destination::Unknown => {
            "Unknown destination. Server rules are unverified. Optional displays are disabled."
        }
        Destination::Proxy => {
            "Proxy destination. The final server is unverified. Optional displays are disabled."
        }
        Destination::Changed => {
            "Changed destination. Previous permissions no longer apply. Optional displays are disabled."
        }
        Destination::Hypixel => {
            "Hypixel rules apply in lobbies too. Kestrel is awaiting feature review. Optional displays are disabled."
        }
        Destination::Minemen => {
            "Minemen Club prohibits unfair advantages. Display permissions are unverified. Optional displays are disabled."
        }
        Destination::BedwarsPractice => {
            "Bedwars Practice modification rules are unverified. Optional displays are disabled."
        }
        Destination::Unsupported => {
            "Unsupported destination. No applicable policy is available. Optional displays are disabled."
        }
        Destination::Expired => {
            "Expired server policy. Review the current rules before use. Optional displays are disabled."
        }
    }
}

/// Upper bound for optional displays, independent of local profile preferences.
/// No remote context has cleared the required review.
pub fn eligible_displays(_destination: Destination) -> DisplaySet {
    DisplaySet {
        fps: false,
        keys: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_context_denies_both_displays_and_explains_why() {
        use Destination::*;
        let cases = [
            ("unknown", Unknown, "Unknown destination"),
            ("proxy", Proxy, "Proxy destination"),
            ("changed", Changed, "Changed destination"),
            ("hypixel", Hypixel, "Hypixel"),
            ("minemen", Minemen, "Minemen Club"),
            ("bedwars-practice", BedwarsPractice, "Bedwars Practice"),
            ("unsupported", Unsupported, "Unsupported destination"),
            ("expired", Expired, "Expired server policy"),
        ];
        for (label, destination, reason) in cases {
            assert_eq!(Destination::try_from(label), Ok(destination));
            let displays = eligible_displays(destination);
            assert!(!displays.fps && !displays.keys, "{label}");
            let message = warning(destination);
            assert!(message.starts_with(reason), "{label}");
            assert!(
                message.contains("Optional displays are disabled."),
                "{label}"
            );
        }
    }

    #[test]
    fn reject_addresses_and_ambiguous_labels_without_echoing_input() {
        for label in [
            "",
            "Hypixel",
            "hypixel ",
            " proxy",
            "changed\n",
            "minemen\0",
            "bedwars_practice",
            "127.0.0.1",
            "https://private.example/token",
            "hypixel.example:25565",
        ] {
            assert_eq!(
                Destination::try_from(label),
                Err("invalid server policy context")
            );
        }
    }
}
