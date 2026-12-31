//! 800-series Gen1 setup (0x50, 290 bytes). The MSI_800sLed class in
//! LEDKeeper2 3.0.39.3 checks 0DB0:0076 and a board number in the serial
//! prefix. This ID is also used by 185-byte controllers. Never select
//! this layout from USB IDs alone.
//!
//! DMI identities cross-checked with the 761-byte controller family at
//! [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/MSIMotherboardController).
//! Counts are from the internal connectors of each corresponding MSI
//! product page, ranging from one ARGB socket on
//! [7E79](https://www.msi.com/Motherboard/MPG-B850I-EDGE-TI-WIFI/Specification)
//! to two on [7E41](https://www.msi.com/Motherboard/PRO-B860-P-WIFI/Specification)
//! and three on [7E51](https://www.msi.com/Motherboard/MAG-X870-TOMAHAWK-WIFI/Specification).
//! JAF, JPIPE, onboard LEDs and per-LED/direct reports are not exposed.

use crate::profiles::{Profile, product_name, table};

const BOARDS: &[(&str, Profile)] = table! {
    "7E20", 1, 3, Common => "MEG Z890 UNIFY-X";
    "7E32", 1, 3, Common => "MAG Z890 TOMAHAWK WIFI",
                            "PRO Z890-A WIFI";
    "7E34", 1, 3, Common => "Z890 GAMING PLUS WIFI",
                            "Z890 GAMING PLUS WIFI6E",
                            "PRO Z890-P WIFI";
    "7E41", 1, 2, Common => "PRO B860-P WIFI";
    "7E47", 1, 3, Common => "X870 GAMING PLUS WIFI",
                            "PRO X870-P WIFI";
    "7E49", 1, 3, Common => "MPG X870E CARBON WIFI";
    "7E50", 0, 1, Common => "MPG X870I EDGE TI EVO WIFI";
    "7E51", 1, 3, Common => "MAG X870 TOMAHAWK WIFI";
    "7E53", 1, 3, Common => "MAG B850 TOMAHAWK WIFI";
    "7E56", 1, 3, Common => "PRO B850-P WIFI",
                            "B850 GAMING PLUS WIFI";
    "7E57", 1, 2, Common => "PRO B840-P WIFI";
    "7E59", 1, 3, Common => "MAG X870E TOMAHAWK WIFI",
                            "MPG X870E EDGE TI WIFI",
                            "MAG X870E TOMAHAWK MAX WIFI";
    "7E61", 1, 3, Common => "MAG B850M MORTAR WIFI";
    "7E62", 1, 3, Common => "MAG B850 TOMAHAWK MAX WIFI",
                            "MPG B850 EDGE TI WIFI",
                            "MAG B850 TOMAHAWK MAX WIFI II";
    "7E66", 1, 3, Common => "B850M GAMING PLUS WIFI",
                            "PRO B850M-A WIFI";
    "7E70", 1, 3, Common => "X870E GAMING PLUS WIFI",
                            "PRO X870E-P WIFI";
    "7E71", 1, 3, Common => "PRO B850M-P WIFI",
                            "PRO B850M-VC WIFI6E";
    "7E75", 1, 3, Common => "B850 GAMING PLUS WIFI PZ";
    "7E76", 1, 3, Common => "B840M GAMING WIFI6E";
    "7E78", 1, 3, Common => "PRO B850M-A WIFI PZ";
    "7E79", 0, 1, Common => "MPG B850I EDGE TI WIFI";
    "7E80", 1, 3, Common => "B850 GAMING PLUS WIFI6E",
                            "PRO B850-S WIFI6E";
    "7E81", 1, 3, Common => "B850M GAMING PLUS WIFI6E";
    "7E82", 1, 3, Common => "B850M GAMING WIFI";
    "7E83", 1, 3, Common => "B850MPOWER";
    "7E84", 1, 3, Common => "MAG X870E TOMAHAWK MAX WIFI PZ";
    "7E85", 1, 3, Common => "MEG X870E ACE MAX";
    "7E86", 1, 3, Common => "PRO X870E-S EVO WIFI",
                            "MAG X870E GAMING MAX WIFI";
    "7E87", 1, 3, Common => "B850M GAMING WIFI6E";
    "7E89", 1, 3, Common => "B850 GAMING PRO WIFI6E";
    "7E97", 1, 3, Common => "PRO B850-S EVO WIFI";
};

pub(crate) fn models() -> impl Iterator<Item = (&'static str, Profile)> {
    BOARDS.iter().copied()
}

pub(crate) fn lookup(product: &str) -> Option<Profile> {
    let name = product_name(product);
    models().find_map(|(key, profile)| key.eq_ignore_ascii_case(name).then_some(profile))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_are_unique_and_never_resolve_to_the_185_byte_layout() {
        let mut names = HashSet::new();
        for (name, p) in models() {
            assert!(names.insert(name.to_ascii_lowercase()));
            assert_eq!(lookup(name), Some(p));
            assert_eq!(lookup(&format!("MSI {name}")), Some(p));
            assert_eq!(crate::profiles::lookup(name), None);
            assert!(name.ends_with(&format!("(MS-{:04X})", p.id)));
            assert!(p.common && p.gen2 && !p.power);
            assert!(p.rgb <= 1 && (1..=3).contains(&p.argb));
        }
        assert_eq!(lookup("MS-7E59"), None);
        assert_eq!(lookup("MAG X870 TOMAHAWK WIFI (MS-7E59)"), None);
        assert_eq!(lookup("MAG B550 TOMAHAWK (MS-7C91)"), None);
    }

    #[test]
    fn actual_header_counts_override_generic_controller_capacity() {
        for (name, counts) in [
            ("MPG B850I EDGE TI WIFI (MS-7E79)", (0, 1)),
            ("MPG X870I EDGE TI EVO WIFI (MS-7E50)", (0, 1)),
            ("PRO B860-P WIFI (MS-7E41)", (1, 2)),
            ("PRO B840-P WIFI (MS-7E57)", (1, 2)),
            ("MAG X870 TOMAHAWK WIFI (MS-7E51)", (1, 3)),
        ] {
            let p = lookup(name).unwrap();
            assert_eq!((p.rgb, p.argb), counts, "{name}");
        }
    }
}
