//! Explicit DMI products for the MS-7B10 family of 185-byte reports.
//!
//! Inclusion requires a known controller layout, an MS-xxxx code from
//! LEDKeeper2 3.0.39.3 (SupportList / SupportList_CommonID), and a matching
//! MSI product specification. See the internal connectors section for
//! [MS-7C94](https://www.msi.com/Motherboard/MAG-B550M-MORTAR-MAX-WIFI/Specification)
//! and the detection and 185-byte tables in
//! [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/MSIMotherboardController).
//!
//! The numbers count accessible JRGB and JRAINBOW/JARGB_V2 connectors,
//! excluding board lighting, JPIPE and JCORSAIR. Use the intersection of
//! physical connectors and known independent zones if the lists disagree.
//! MS-7C56 is deliberately excluded until its APROM revision can be checked.
//! A match still needs a verified HID collection and a valid 0x52 report.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    /// Board number in the SMBIOS product string, not always the physical PID.
    pub id: u16,
    pub rgb: u8,
    pub argb: u8,
    /// Connector type only. No Gen2 detection or mode switching is implied.
    pub gen2: bool,
    /// Allow the shared 0DB0:0076 identity only with further device checks.
    pub common: bool,
    /// The separate global LED switch has been verified for this product.
    pub power: bool,
}

impl Profile {
    pub fn zones(self) -> impl Iterator<Item = crate::Zone> {
        use crate::Zone;
        let argb = if self.gen2 {
            [Zone::JargbV2_1, Zone::JargbV2_2, Zone::JargbV2_3]
        } else {
            [Zone::Jrainbow1, Zone::Jrainbow2, Zone::Jrainbow3]
        };

        argb.into_iter().take(self.argb as usize).chain(
            [Zone::Jrgb1, Zone::Jrgb2]
                .into_iter()
                .take(self.rgb as usize),
        )
    }
}

pub(crate) fn product_name(product: &str) -> &str {
    let name = product.trim();
    match name.split_once(' ') {
        Some((prefix, rest)) if prefix.eq_ignore_ascii_case("MSI") => rest,
        _ => name,
    }
}

// The same board number can designate different retail products. Construct
// the full product names at compile time and never match a number on its own.
macro_rules! table {
    ($($code:literal, $rgb:literal, $argb:literal, $kind:ident => $($name:literal),+;)+) => {
        &[$($(
            (
                concat!($name, " (MS-", $code, ")"),
                $crate::profiles::Connectors::$kind.profile($code, $rgb, $argb),
            ),
        )+)+]
    };
}

pub(crate) use table;

#[derive(Clone, Copy)]
pub(crate) enum Connectors {
    Standard,
    Verified,
    V2,
    Common,
}

impl Connectors {
    pub(crate) const fn profile(self, code: &str, rgb: u8, argb: u8) -> Profile {
        let Ok(id) = u16::from_str_radix(code, 16) else {
            panic!("invalid board code");
        };
        Profile {
            id,
            rgb,
            argb,
            gen2: matches!(self, Self::V2 | Self::Common),
            common: matches!(self, Self::Common),
            power: matches!(self, Self::Verified),
        }
    }
}

// MS code, independently controllable RGB ports, addressable ports, header type.
const BOARDS: &[(&str, Profile)] = table! {
    "7B93", 1, 2, Standard => "MPG X570 GAMING PRO CARBON WIFI";
    "7C34", 1, 2, Standard => "MEG X570 GODLIKE";
    "7C35", 1, 2, Standard => "MEG X570 ACE";
    "7C36", 1, 2, Standard => "PRESTIGE X570 CREATION";
    "7C37", 2, 2, Standard => "MPG X570 GAMING PLUS";
    "7C59", 1, 2, Standard => "CREATOR TRX40";
    "7C60", 1, 2, Standard => "TRX40-A PRO";
    "7C67", 1, 1, Standard => "MAG B365M MORTAR";
    "7C71", 1, 2, Standard => "MEG Z490 ACE";
    "7C73", 1, 2, Standard => "MPG Z490 GAMING CARBON WIFI";
    "7C75", 1, 2, Standard => "MPG Z490 GAMING PLUS";
    "7C76", 2, 2, Standard => "MPG Z490M GAMING EDGE WIFI";
    "7C77", 0, 2, Standard => "MEG Z490I UNIFY";
    "7C79", 2, 2, Standard => "MPG Z490 GAMING EDGE WIFI";
    "7C80", 2, 2, Standard => "MAG Z490 TOMAHAWK";
    "7C81", 2, 2, Standard => "MAG B460 TOMAHAWK";
    "7C82", 1, 1, Standard => "MAG B460M MORTAR WIFI",
                              "MAG B460M MORTAR";
    "7C83", 1, 1, Standard => "B460M PRO-VDH WIFI";
    "7C84", 2, 2, Standard => "MAG X570 TOMAHAWK WIFI";
    // MSI only lists the 12V header on this Mini-ITX model.
    "7C86", 1, 0, Standard => "MPG B460I GAMING EDGE WIFI";
    "7C87", 2, 2, Standard => "B450M BAZOOKA MAX WIFI";
    "7C90", 1, 2, Standard => "MPG B550 GAMING CARBON WIFI";
    "7C91", 2, 2, Standard => "MAG B550 TOMAHAWK",
                              "MAG B550 TOMAHAWK MAX WIFI",
                              "MPG B550 GAMING EDGE WIFI";
    "7C92", 0, 1, Standard => "MPG B550I GAMING EDGE WIFI",
                              "MPG B550I GAMING EDGE MAX WIFI";
    "7C94", 1, 2, Standard => "MAG B550M MORTAR",
                              "MAG B550M MORTAR WIFI";
    "7C94", 1, 2, Verified => "MAG B550M MORTAR MAX WIFI";
    "7C95", 2, 2, Standard => "B550M PRO-VDH WIFI",
                              "B550M PRO-VDH";
    "7C98", 1, 1, Standard => "Z490 PLUS";
    "7D03", 1, 2, Standard => "MEG Z590 GODLIKE";
    "7D06", 1, 2, Standard => "MPG Z590 GAMING FORCE";
    "7D07", 2, 2, Standard => "MPG Z590 GAMING EDGE WIFI";
    "7D08", 2, 2, Standard => "MAG Z590 TOMAHAWK WIFI";
    "7D09", 1, 2, Standard => "Z590-A PRO";
    "7D13", 1, 2, Standard => "MEG B550 UNIFY",
                              "MEG B550 UNIFY-X";
    "7D14", 1, 1, Standard => "A520M PRO";
    "7D15", 2, 2, Standard => "MAG B560 TOMAHAWK WIFI";
    "7D17", 1, 2, Standard => "MAG B560M MORTAR",
                              "MAG B560M MORTAR WIFI";
    "7D18", 1, 1, Standard => "B560M PRO-VDH";
    "7D19", 1, 1, Standard => "MPG B560I GAMING EDGE WIFI";
    "7D20", 1, 1, Standard => "B560M PRO";
    "7D25", 1, 2, Standard => "PRO Z690-A WIFI DDR4",
                              "PRO Z690-A DDR4",
                              "PRO Z690-A WIFI",
                              "PRO Z690-A";
    "7D27", 1, 2, Standard => "MEG Z690 ACE";
    "7D28", 1, 2, Standard => "MEG Z690 UNIFY-X",
                              "MEG Z690 UNIFY";
    "7D29", 0, 1, Standard => "MEG Z690I UNIFY";
    "7D30", 1, 2, Standard => "MPG Z690 CARBON WIFI";
    "7D31", 1, 3, Standard => "MPG Z690 EDGE WIFI DDR4",
                              "MPG Z690 EDGE WIFI";
    "7D32", 1, 3, Standard => "MAG Z690 TOMAHAWK WIFI DDR4",
                              "MAG Z690 TOMAHAWK WIFI";
    "7D33", 1, 1, V2 => "PRO Z790-VC WIFI";
    "7D36", 1, 1, Standard => "PRO Z690-P DDR4";
    "7D38", 1, 2, Standard => "MEG Z590 UNIFY-X",
                              "MEG Z590 UNIFY";
    "7D40", 1, 1, V2 => "MPG B760I EDGE WIFI DDR4";
    "7D41", 2, 2, Standard => "MAG B660 TOMAHAWK WIFI DDR4",
                              "MAG B660 TOMAHAWK WIFI";
    "7D42", 1, 2, Standard => "MAG B660M MORTAR WIFI DDR4",
                              "MAG B660M MORTAR DDR4",
                              "MAG B660M MORTAR WIFI",
                              "MAG B660M MORTAR";
    "7D43", 1, 2, Standard => "PRO B660M-A WIFI DDR4",
                              "PRO B660M-A DDR4",
                              "PRO B660M-A WIFI",
                              "PRO B660M-A";
    "7D46", 1, 2, Standard => "PRO H610M-G DDR4";
    "7D50", 1, 2, Standard => "MEG X570S ACE MAX";
    "7D51", 1, 2, Standard => "MEG X570S UNIFY-X MAX";
    "7D52", 1, 2, Standard => "MPG X570S CARBON EK X";
    "7D53", 2, 2, Standard => "MPG X570S EDGE MAX WIFI";
    "7D54", 2, 2, Standard => "MAG X570S TOMAHAWK MAX WIFI";
    "7D59", 1, 2, Standard => "PRO B660-A DDR4";
    // Two RGB sockets, but only one JRGB zone in the 185-byte map.
    "7D67", 1, 2, V2 => "PRO X670-P WIFI";
    "7D69", 1, 3, V2 => "MEG X670E ACE";
    "7D70", 1, 2, V2 => "MPG X670E CARBON WIFI";
    "7D73", 0, 1, V2 => "MPG B650I EDGE WIFI";
    "7D74", 1, 3, V2 => "MPG B650 CARBON WIFI";
    "7D75", 2, 2, V2 => "MAG B650 TOMAHAWK WIFI";
    "7D76", 2, 2, V2 => "MAG B650M MORTAR WIFI";
    "7D77", 2, 2, V2 => "PRO B650M-A WIFI",
                              "PRO B650M-A";
    "7D78", 2, 2, V2 => "PRO B650-P WIFI";
    "7D86", 1, 3, V2 => "MEG Z790 ACE";
    "7D88", 1, 0, Standard => "PRO Z790-S WIFI";
    // The retail specification lists two ARGB ports, despite three zone slots.
    "7D89", 1, 2, V2 => "MPG Z790 CARBON WIFI";
    "7D91", 1, 3, V2 => "MAG Z790 TOMAHAWK WIFI",
                              "MAG Z790 TOMAHAWK WIFI DDR4";
    "7D93", 1, 2, V2 => "Z790 GAMING PRO WIFI";
    "7D96", 2, 2, V2 => "MAG B760 TOMAHAWK WIFI",
                              "MAG B760 TOMAHAWK WIFI DDR4";
    // This B660 model has two 3-pin RAINBOW headers in the MSI spec.
    "7D97", 1, 2, Standard => "MAG B660M MORTAR MAX WIFI DDR4";
    "7D98", 1, 2, V2 => "PRO B760-P WIFI DDR4",
                              "PRO B760-P WIFI";
    "7D99", 1, 2, V2 => "PRO B760M-A WIFI DDR4",
                              "PRO B760M-A WIFI",
                              "PRO B760M-A DDR4";
    "7E01", 1, 2, V2 => "MAG B760M MORTAR MAX WIFI";
    "7E03", 0, 1, V2 => "MPG Z790I EDGE WIFI";
    "7E06", 1, 2, V2 => "PRO Z790-P WIFI DDR4",
                              "PRO Z790-P WIFI",
                              "PRO Z790-P";
    "7E07", 1, 3, V2 => "PRO Z790-A WIFI DDR4",
                              "PRO Z790-A WIFI";
    "7E09", 0, 3, V2 => "B650M PROJECT ZERO";
    "7E10", 2, 2, V2 => "MPG B650 EDGE WIFI";
    "7E12", 2, 2, Common => "MAG X670E TOMAHAWK WIFI";
    "7E16", 2, 2, Common => "X670E GAMING PLUS WIFI";
    "7E24", 2, 2, Common => "B650M GAMING PLUS WIFI";
    "7E25", 1, 3, Common => "MAG Z790 TOMAHAWK MAX WIFI";
    "7E26", 2, 2, Common => "B650 GAMING PLUS WIFI";
    "7E27", 2, 2, Common => "PRO B650M-P";
    // The general controller map includes more ports than these models expose.
    "7E28", 1, 1, Common => "PRO A620M-B";
    "7E30", 1, 2, Common => "B650M GAMING WIFI";
};

pub fn models() -> impl Iterator<Item = (&'static str, Profile)> {
    BOARDS.iter().copied()
}

pub fn lookup(product: &str) -> Option<Profile> {
    let name = product_name(product);
    models().find_map(|(key, profile)| key.eq_ignore_ascii_case(name).then_some(profile))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn known_products_round_trip_without_ambiguous_names() {
        let mut names = HashSet::new();
        for (key, profile) in models() {
            assert!(names.insert(key.to_ascii_lowercase()), "{key}");
            assert_eq!(lookup(key), Some(profile));
            assert_eq!(
                lookup(&format!(" MSI {} ", key.to_ascii_lowercase())),
                Some(profile)
            );
            assert!(key.ends_with(&format!("(MS-{:04X})", profile.id)));
            assert!(profile.rgb <= 2 && profile.argb <= 3);
            assert!((1..=4).contains(&(profile.rgb + profile.argb)));
            assert!(!profile.common || profile.gen2);
            assert_eq!(profile.power, key == "MAG B550M MORTAR MAX WIFI (MS-7C94)");
        }
    }

    #[test]
    fn no_pid_only_or_partial_model_matches() {
        for name in [
            "MS-7C94",
            "MORTAR (MS-7C94)",
            "MAG B550M MORTAR WIFI",
            "MAG B550M MORTAR WIFI (MS-7C95)",
            "MAG B550M MORTAR (MS-7C94) OEM",
            "MAG B550 TOMAHAWK WIFI (MS-7C91)",
            "MPG B550 GAMING PLUS (MS-7C56)",
            "MAG X870 TOMAHAWK WIFI (MS-7E51)",
            "非 MSI",
        ] {
            assert_eq!(lookup(name), None, "{name}");
        }
    }

    #[test]
    fn layouts_match_exposed_headers_instead_of_controller_capacity() {
        for (name, rgb, argb, gen2, common) in [
            ("MAG B550M MORTAR MAX WIFI (MS-7C94)", 1, 2, false, false),
            ("MPG B550I GAMING EDGE WIFI (MS-7C92)", 0, 1, false, false),
            ("MAG Z690 TOMAHAWK WIFI DDR4 (MS-7D32)", 1, 3, false, false),
            ("MAG B650 TOMAHAWK WIFI (MS-7D75)", 2, 2, true, false),
            ("PRO Z790-S WIFI (MS-7D88)", 1, 0, false, false),
            ("B650M PROJECT ZERO (MS-7E09)", 0, 3, true, false),
            ("PRO A620M-B (MS-7E28)", 1, 1, true, true),
        ] {
            let p = lookup(name).unwrap();
            assert_eq!(
                (p.rgb, p.argb, p.gen2, p.common),
                (rgb, argb, gen2, common),
                "{name}"
            );
        }
    }
}
