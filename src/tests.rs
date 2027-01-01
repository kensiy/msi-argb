use super::*;

#[test]
fn both_languages_describe_the_same_values_and_errors() {
    let snapshot = Snapshot::from_report("test", current());
    let port = snapshot.channel(Zone::Jrainbow2).unwrap();
    let en = port.describe_in(Language::English);
    let zh = port.describe_in(Language::Chinese);
    assert_eq!(zh, port.describe());
    assert!(en.contains("Brightness") && zh.contains("亮度"));
    assert_eq!(en, current().describe_in(port.zone, Language::English));
    for effect in Effect::ALL {
        let label = effect.label_in(Language::English);
        assert!(label.is_ascii() && !label.is_empty());
        assert_eq!(effect.label(), effect.label_in(Language::Chinese));
        assert_ne!(label, effect.label());
    }
    let e = Report::decode(&[0x52; 8]).unwrap_err();
    assert!(e.text(Language::English).contains("8 bytes"));
    assert!(e.text(Language::Chinese).contains("8 字节"));
    let e = apply(&mut mock([current()]), Target::Argb, BLUE).unwrap_err();
    assert!(e.text(Language::English).contains("readback failed"));
    assert!(e.text(Language::Chinese).contains("回读失败"));
}

const BLUE: Setting = Setting {
    effect: Effect::Breathing,
    color: [0x13, 0x7b, 0xe1],
    brightness: 6,
    speed: 2,
};

// Key bytes from MS-7C94. JRGB1 follows the master, the ARGB headers are independent.
fn snapshot() -> [u8; 185] {
    let mut b = [0; 185];
    b[0] = 0x52;
    b[5] = 0x2a;
    b[9] = 0x80;
    b[35] = 0x2a;
    b[39] = 0x80;
    b[41] = 100;
    b[42] = 26;
    b[46] = 0x28;
    b[52] = 100;
    b[74] = 26;
    b[78] = 0xa8;
    b[82] = 1;
    b
}

fn current() -> Report {
    Report::decode(&snapshot()).unwrap()
}

#[test]
fn reject_malformed_feature_reports() {
    let mut b = snapshot();
    assert!(Report::decode(&b[..184]).is_err());
    assert!(Report::decode(&[b.as_slice(), &[0]].concat()).is_err());
    b[0] = 0x53;
    assert!(Report::decode(&b).is_err());
    b[0] = 0x52;
    for fill in [0, 255] {
        b[1..184].fill(fill);
        assert!(Report::decode(&b).is_err());
    }
}

#[test]
fn one_header_preserves_every_other_byte() {
    let mut b = snapshot();
    b[82] |= 0x06;
    b[50] = 0x0c;
    b[123] = 0xa5;
    let r = Report::decode(&b).unwrap();
    let next = r.preview(Target::One(Zone::Jrainbow2), BLUE).unwrap();
    b[82] &= !0x04;
    b[42..51].copy_from_slice(&[2, 19, 123, 225, 26, 19, 123, 225, 0x8c]);
    assert_eq!(next.as_bytes(), &b);
    assert_eq!(next.setting(Zone::Jrainbow2), Some(BLUE));
}

#[test]
fn sync_then_release_headers_without_changing_the_others() {
    let all = current().preview(Target::All, BLUE).unwrap();
    assert_eq!(&all.as_bytes()[..74], &snapshot()[..74]);
    assert_eq!(all.as_bytes()[78], 0x9a);
    assert_eq!(all.as_bytes()[82], 0x87);
    for zone in all.zones() {
        assert!(all.linked(zone));
        assert_eq!(all.setting(zone), Some(BLUE));
    }
    let wave = Setting {
        effect: Effect::RainbowWave,
        ..BLUE
    };
    let argb = all.preview(Target::Argb, wave).unwrap();
    assert_eq!(argb.setting(Zone::Jrgb1), Some(BLUE));
    assert_eq!(argb.as_bytes()[82], 0x81);
    for i in [31, 42] {
        assert_eq!(&argb.as_bytes()[i..i + 9], &[26, 0, 0, 0, 26, 0, 0, 0, 0]);
        assert_eq!(argb.as_bytes()[i + 10], 100);
    }
    let rgb = all.preview(Target::One(Zone::Jrgb1), BLUE).unwrap();
    assert_eq!(rgb.as_bytes()[78], 0x1a);
    assert_eq!(rgb.as_bytes()[82], 0x87);
    assert_eq!(rgb.setting(Zone::Jrgb1), Some(BLUE));
    let rainbow = all.preview(Target::All, wave).unwrap();
    assert_eq!(rainbow.as_bytes()[82], 0x07);
}

#[test]
fn only_rainbow_uses_the_firmware_palette() {
    for effect in Effect::ALL {
        let s = Setting { effect, ..BLUE };
        let r = current().preview(Target::Argb, s).unwrap();
        for i in [31, 42] {
            assert_eq!(
                r.as_bytes()[i + 8] & 0x80 == 0,
                effect == Effect::RainbowWave
            );
            if matches!(effect, Effect::Off | Effect::RainbowWave) {
                assert_eq!(&r.as_bytes()[i + 1..i + 4], &[0; 3]);
                assert_eq!(&r.as_bytes()[i + 5..i + 8], &[0; 3]);
            }
        }
    }
}

#[test]
fn colors_are_six_ascii_hex_digits() {
    assert_eq!(parse_color("137bE1"), Ok(BLUE.color));
    assert_eq!(parse_color("#137BE1"), Ok(BLUE.color));
    assert_eq!(color_hex(BLUE.color), "#137BE1");
    for bad in ["", "123", "##112233", "ffgg00", "灯光", "+12345"] {
        assert!(parse_color(bad).is_err());
    }
}

struct Mock {
    reads: std::vec::IntoIter<Report>,
    sent: Vec<Report>,
    fail_on: Option<usize>,
}

fn mock(reads: impl Into<Vec<Report>>) -> Mock {
    Mock {
        reads: reads.into().into_iter(),
        sent: vec![],
        fail_on: None,
    }
}

impl Transport for Mock {
    fn read(&mut self) -> Result<Snapshot, Error> {
        self.reads
            .next()
            .map(|r| Snapshot::from_report("test", r))
            .ok_or_else(|| Error::new("read failed", "read failed"))
    }

    fn send(&mut self, frame: &Frame) -> Result<(), Error> {
        let Frame::Standard(report) = frame else {
            panic!()
        };
        self.sent.push(*report);
        if self.fail_on == Some(self.sent.len()) {
            return Err(Error::new("send failed", "send failed"));
        }
        Ok(())
    }
}

#[test]
fn stale_save_flag_cleared_in_both_frames_and_unchanged_state_skipped() {
    let mut b = snapshot();
    b[184] = 1;
    let expected = current().preview(Target::Argb, BLUE).unwrap();
    let mut io = mock([Report::decode(&b).unwrap(), expected, expected]);
    assert_eq!(
        apply(&mut io, Target::Argb, BLUE),
        Ok(Snapshot::from_report("test", expected))
    );
    assert_eq!(io.sent, [current(), expected]);
    assert_eq!(
        apply(&mut io, Target::Argb, BLUE),
        Ok(Snapshot::from_report("test", expected))
    );
    assert_eq!(io.sent.len(), 2);
    assert_eq!(io.reads.len(), 0);
}

#[test]
fn invalid_settings_and_direct_mode_send_nothing() {
    let mut b = snapshot();
    b[74] = 0x25;
    let mut io = mock([Report::decode(&b).unwrap(), current(), current(), current()]);
    for value in [
        BLUE,
        Setting {
            brightness: 11,
            ..BLUE
        },
        Setting { speed: 3, ..BLUE },
        Setting {
            effect: Effect::RainbowWave,
            ..BLUE
        },
    ] {
        assert!(apply(&mut io, Target::One(Zone::Jrgb1), value).is_err());
    }
    assert!(io.sent.is_empty());
}

#[test]
fn transport_errors_stop_the_sequence() {
    let mut io = mock([]);
    assert!(apply(&mut io, Target::Argb, BLUE).is_err());
    assert!(io.sent.is_empty());
    for n in [1, 2] {
        let mut io = mock([current()]);
        io.fail_on = Some(n);
        assert!(apply(&mut io, Target::Argb, BLUE).is_err());
        assert_eq!(io.sent.len(), n);
    }
}

#[test]
fn missing_or_mismatched_readback_is_not_success() {
    for mut io in [mock([current()]), mock([current(), current()])] {
        assert!(apply(&mut io, Target::Argb, BLUE).is_err());
        assert_eq!(io.sent.len(), 2);
    }
}

#[test]
fn modern_settings_use_only_visible_slots_and_preserve_unknown_bytes() {
    let p = modern_models::lookup("MAG X870 TOMAHAWK WIFI (MS-7E51)").unwrap();
    let mut buf = [0u8; 290];
    buf[0] = 0x50;
    buf[1 + 14] = 0xc0;
    buf[16] = 92;
    buf[1 + 17 * 16] = 2;
    buf[2 + 17 * 16] = 255;
    buf[15 + 17 * 16] = 0x34;
    buf[289] = 1;
    let frame = modern::Modern::decode(&buf, p).unwrap();
    let status = Snapshot::native("test", Frame::Modern(frame), false);
    let zone = Zone::JargbV2_1;
    assert!(status.channel(zone).unwrap().linked);
    assert_eq!(status.setting(zone).unwrap().color, [255, 0, 0]);
    let s = Setting {
        brightness: 5,
        ..BLUE
    };
    let next = status.preview(Target::One(zone), s).unwrap();
    let bytes = next.raw().unwrap();
    assert_eq!(next.setting(zone), Some(BLUE));
    assert_eq!(&bytes[17..289], &buf[17..289]);
    assert_eq!(&bytes[1..5], &[4, 19, 123, 225]);
    assert_eq!(bytes[15], 0x6e);
    assert_eq!(bytes[16], 92);
    assert_eq!(bytes[289], 0);
    assert!(
        status
            .preview(
                Target::All,
                Setting {
                    effect: Effect::RainbowWave,
                    ..s
                }
            )
            .is_err()
    );
    assert!(
        status
            .preview(
                Target::Argb,
                Setting {
                    effect: Effect::Flashing,
                    ..s
                }
            )
            .is_err()
    );
    let all = status.preview(Target::All, s).unwrap();
    for i in [3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 16, 17] {
        let off = 1 + 16 * i;
        assert_eq!(&all.raw().unwrap()[off..off + 16], &buf[off..off + 16]);
    }
    assert!(modern::Modern::decode(&buf[..289], p).is_err());
    buf[1] = 9;
    assert!(
        modern::Modern::decode(&buf, p)
            .unwrap()
            .preview(Target::Argb, s)
            .is_err()
    );
    buf[0] = 0x52;
    assert!(modern::Modern::decode(&buf, p).is_err());
}
#[test]
fn rgb_link_release_keeps_sibling_and_third_argb_lengths() {
    let p = profiles::lookup("MAG B650 TOMAHAWK WIFI (MS-7D75)").unwrap();
    let mut raw = snapshot();
    raw[74] = 1;
    raw[75] = 222;
    raw[82] |= 128;
    let r = Report::for_board(&raw, p).unwrap();
    for z in [Zone::Jrgb1, Zone::Jrgb2] {
        let other = if z == Zone::Jrgb1 {
            Zone::Jrgb2
        } else {
            Zone::Jrgb1
        };
        let after = r.preview(Target::One(z), BLUE).unwrap();
        assert_eq!(after.setting(other), r.setting(other));
        assert_eq!(after.setting(z), Some(BLUE));
        assert!(!after.linked(other));
    }
    assert!(
        Report::for_board(&snapshot(), p)
            .unwrap()
            .preview(Target::One(Zone::Jrgb1), BLUE)
            .is_err()
    );
    let p = profiles::lookup("MAG Z690 TOMAHAWK WIFI (MS-7D32)").unwrap();
    raw[62] = 20;
    raw[63] = 68;
    let r = Report::for_board(&raw, p).unwrap();
    let after = r.preview(Target::One(Zone::Jrainbow3), BLUE).unwrap();
    assert_eq!(&after.as_bytes()[62..64], &[20, 68]);
    assert_eq!(after.setting(Zone::Jrainbow3), Some(BLUE));
    assert!(after.preview(Target::One(Zone::Jrgb2), BLUE).is_err());
}
#[test]
fn dual_requires_both_reports_and_keeps_auxiliary_intact() {
    for (model, _, _) in dual::BOARDS {
        let (p, _) = dual::lookup(model).unwrap();
        let a = snapshot();
        let mut b = a;
        b[104] = 8;
        b[184] = 1;
        assert!(dual::Dual::decode(&a, &b[..162], p).is_err());
        let pair = dual::Dual::decode(&a, &b, p).unwrap();
        let after = pair.preview(Target::All, BLUE).unwrap();
        assert_eq!(&after.auxiliary.as_bytes()[..184], &b[..184]);
        assert_eq!(after.auxiliary.as_bytes()[184], 0);
        assert!(after.channels().iter().all(|p| p.setting == Some(BLUE)));
        b[104] = 9;
        let mismatch = dual::Dual::decode(after.primary.as_bytes(), &b, p).unwrap();
        assert!(!mismatch.matches_output(&after));
    }
}

#[cfg(windows)]
#[test]
fn all_native_models_round_trip_and_route_only_the_requested_output() {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    for (model, len) in native_models() {
        assert!(seen.insert(model.to_ascii_uppercase()));
        let snapshot = crate::windows::fixture(model, len);
        assert!((1..=4).contains(&snapshot.channels.len()));
        assert!(snapshot.zones().eq(native_headers(model)), "{model}");
        for z in snapshot.zones() {
            let after = snapshot.preview(Target::One(z), BLUE).unwrap();
            assert_eq!(after.setting(z), Some(BLUE), "{model} {z}");
            for other in snapshot.zones().filter(|&o| o != z) {
                assert_eq!(
                    after.setting(other),
                    snapshot.setting(other),
                    "{model} {z} -> {other}"
                );
            }
        }
        for z in Zone::ALL
            .into_iter()
            .filter(|&z| snapshot.channel(z).is_none())
        {
            assert!(snapshot.preview(Target::One(z), BLUE).is_err());
        }
    }
}

#[cfg(windows)]
#[test]
fn each_family_uses_its_own_send_sequence_and_verifies_the_result() {
    struct Recorder {
        reads: std::vec::IntoIter<Snapshot>,
        frames: Vec<Frame>,
    }
    impl Transport for Recorder {
        fn read(&mut self) -> Result<Snapshot, Error> {
            self.reads
                .next()
                .ok_or(Error::new("unexpected read", "unexpected read"))
        }
        fn send(&mut self, frame: &Frame) -> Result<(), Error> {
            self.frames.push(frame.clone());
            Ok(())
        }
    }
    for (model, len) in [
        ("MAG X870 TOMAHAWK WIFI (MS-7E51)", 290),
        ("MEG Z690 GODLIKE (MS-7D26)", 185),
        ("H370 GAMING PRO CARBON (MS-7B16)", 112),
        ("MEG Z390 ACE (MS-7B12)", 162),
        ("MAG B650 TOMAHAWK WIFI (MS-7D75)", 185),
    ] {
        let current = crate::windows::fixture(model, len);
        let after = current.preview(Target::Argb, BLUE).unwrap();
        let mut io = Recorder {
            reads: vec![current.clone(), after.clone()].into_iter(),
            frames: vec![],
        };
        assert_eq!(apply(&mut io, Target::Argb, BLUE), Ok(after.clone()));
        assert_eq!(
            io.frames.len(),
            if len == 185 && current.secondary().is_none() {
                2
            } else {
                1
            }
        );
        assert_eq!(io.frames.last(), after.frame.as_ref());
        assert!(io.frames.iter().all(|f| f.bytes().last() == Some(&0)));
        let mut wrong = Recorder {
            reads: vec![current.clone(), current].into_iter(),
            frames: vec![],
        };
        assert!(apply(&mut wrong, Target::Argb, BLUE).is_err());
    }
}
