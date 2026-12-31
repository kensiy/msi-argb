//! The master LED switch uses separate 64-byte output/input reports.
use super::{Native, Snapshot, checked_open, last_error};
use std::{
    fs::File,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{ERROR_IO_PENDING, GetLastError, WAIT_TIMEOUT},
    Storage::FileSystem::{ReadFile, WriteFile},
    System::{
        IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
        Threading::CreateEventW,
    },
};

type Packet = [u8; 64];
const QUERY: Packet = {
    let mut packet = [0xcc; 64];
    packet[0] = 1;
    packet[1] = 0xba;
    packet
};

impl Native {
    pub fn power(&self, change: Option<bool>) -> Result<bool, String> {
        let _guard = super::begin_transaction()?;
        self.read()?; // Validate the lighting report before sending any output.
        run(change, self.channel()?)
    }

    /// The firmware may report "on" after resume while all outputs stay dark.
    /// Explicitly cycle the global gate without ever sending a 0x52 feature.
    pub fn cycle_power(&self) -> Result<Snapshot, String> {
        let _guard = super::begin_transaction()?;
        let before = self.read()?;
        cycle(self.channel()?, || thread::sleep(Duration::from_secs(3)))?;
        let after = self
            .read()
            .map_err(|e| format!("总开关已开启，读取分区失败。{e}"))?;
        if !after
            .frame
            .as_ref()
            .zip(before.frame.as_ref())
            .is_some_and(|(a, b)| a.matches_output(b))
        {
            return Err("总开关已开启，但分区配置发生变化，请刷新设备".into());
        }
        Ok(after)
    }

    fn channel(&self) -> Result<impl FnMut(Packet) -> Result<Packet, String> + use<>, String> {
        let (file, _) = checked_open(self.kind, None, &self.path, true, true)?;
        Ok(move |mut request| {
            transfer(&file, &mut request, true)?;
            thread::sleep(Duration::from_millis(1));
            let mut reply = [0; 64];
            transfer(&file, &mut reply, false)?;
            Ok(reply)
        })
    }
}

fn decode(reply: Packet) -> Result<bool, String> {
    let mut expected = QUERY;
    expected[1] = 0x5a;
    expected[6] = reply[6];
    if reply != expected || reply[6] > 1 {
        return Err("灯效总开关返回了无法识别的状态".into());
    }
    Ok(reply[6] == 1)
}

fn run(
    change: Option<bool>,
    mut exchange: impl FnMut(Packet) -> Result<Packet, String>,
) -> Result<bool, String> {
    let current = decode(exchange(QUERY)?)?;
    let Some(wanted) = change.filter(|&v| v != current) else {
        return Ok(current);
    };
    set_verified(wanted, &mut exchange)
}

fn cycle(
    mut exchange: impl FnMut(Packet) -> Result<Packet, String>,
    wait: impl FnOnce(),
) -> Result<(), String> {
    // Verify that the device speaks this protocol before attempting a change.
    decode(exchange(QUERY)?)?;
    let off = set_verified(false, &mut exchange);
    // Even an unacknowledged OFF can have taken effect. Always attempt ON.
    wait();
    set_verified(true, &mut exchange)
        .map_err(|e| format!("未能确认总开关重新开启，请尝试手动开启。{e}"))?;
    off.map(|_| ())
        .map_err(|_| "已确认总开关开启，但无法确认先前的关闭步骤".into())
}

fn set_verified(
    wanted: bool,
    exchange: &mut impl FnMut(Packet) -> Result<Packet, String>,
) -> Result<bool, String> {
    let mut set = [0; 64];
    set[0] = 1;
    set[1] = 0xbb;
    set[6] = u8::from(wanted);
    // Consume the acknowledgement, then confirm with a fresh status query.
    let actual = exchange(set)
        .and_then(|_| exchange(QUERY))
        .and_then(decode)
        .map_err(|e| format!("已尝试切换灯效总开关，无法确认结果。{e}"))?;
    if actual != wanted {
        return Err("灯效总开关回读与预期不符，请检查其他灯控软件".into());
    }
    Ok(actual)
}

fn transfer(file: &File, packet: &mut Packet, write: bool) -> Result<(), String> {
    let handle = file.as_raw_handle();
    let action = if write {
        "发送总开关命令"
    } else {
        "接收总开关回复"
    };
    let len = packet.len() as u32;
    // SAFETY: each request has its own manual-reset event. The file, packet,
    // event and OVERLAPPED stay live until completion, including cancellation.
    unsafe {
        let raw = CreateEventW(null(), 1, 0, null());
        if raw.is_null() {
            return Err(last_error("创建 HID 事件"));
        }
        let event = OwnedHandle::from_raw_handle(raw);
        let mut op = OVERLAPPED {
            hEvent: event.as_raw_handle(),
            ..Default::default()
        };
        let ptr = &raw mut op;
        let ok = if write {
            WriteFile(handle, packet.as_ptr(), len, null_mut(), ptr)
        } else {
            ReadFile(handle, packet.as_mut_ptr(), len, null_mut(), ptr)
        };
        if ok == 0 && GetLastError() != ERROR_IO_PENDING {
            return Err(last_error(action));
        }
        let mut count = 0;
        if GetOverlappedResultEx(handle, ptr, &mut count, 1000, 0) == 0 {
            let err = GetLastError();
            // CancelIoEx only requests cancellation. Drain even if completion raced it.
            CancelIoEx(handle, ptr);
            GetOverlappedResult(handle, ptr, &mut count, 1);
            return Err(if err == WAIT_TIMEOUT {
                format!("{action}超时")
            } else {
                format!("{action}失败，Windows 错误 {err}")
            });
        }
        if count != len {
            return Err(format!(
                "{action}长度异常，预期 {len} 字节，实际 {count} 字节"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(on: bool) -> Packet {
        let mut reply = [0xcc; 64];
        reply[..2].copy_from_slice(&[1, 0x5a]);
        reply[6] = u8::from(on);
        reply
    }

    #[test]
    fn query_or_unchanged_never_sets() {
        for change in [None, Some(false)] {
            let mut calls = 0;
            let result = run(change, |request| {
                calls += 1;
                assert_eq!(&request[..2], &[1, 0xba]);
                assert_eq!(&request[2..], &[0xcc; 62]);
                Ok(status(false))
            });
            assert_eq!(result, Ok(false));
            assert_eq!(calls, 1);
        }
    }

    #[test]
    fn malformed_query_reply_prevents_write() {
        for index in 0..64 {
            let mut bad = status(false);
            bad[index] ^= 2;
            assert!(
                run(Some(true), |request| {
                    assert_eq!(request, QUERY);
                    Ok(bad)
                })
                .is_err()
            );
        }
    }

    #[test]
    fn recovery_always_cycles_and_verifies_both_states() {
        for initial in [false, true] {
            let mut on = initial;
            let mut commands = Vec::new();
            let mut waited = 0;
            let result = cycle(
                |request| {
                    commands.push((request[1], request[6]));
                    if request == QUERY {
                        return Ok(status(on));
                    }
                    on = request[6] == 1;
                    Ok([0; 64])
                },
                || waited += 1,
            );
            assert_eq!(result, Ok(()));
            assert!(on);
            assert_eq!(waited, 1);
            assert_eq!(
                commands,
                [
                    (0xba, 0xcc),
                    (0xbb, 0),
                    (0xba, 0xcc),
                    (0xbb, 1),
                    (0xba, 0xcc)
                ]
            );
        }
    }

    #[test]
    fn lost_off_reply_still_attempts_to_turn_on() {
        let mut commands = Vec::new();
        let result = cycle(
            |request| {
                if request == QUERY {
                    return Ok(status(true));
                }
                commands.push(request[6]);
                if request[6] == 0 {
                    Err("timeout".into())
                } else {
                    Ok([0; 64])
                }
            },
            || {},
        );
        assert!(result.is_err());
        assert_eq!(commands, [0, 1]);
    }

    #[test]
    fn recovery_refuses_invalid_device_and_failed_on_readback() {
        assert!(
            cycle(
                |p| {
                    assert_eq!(p, QUERY);
                    Ok([0; 64])
                },
                || panic!()
            )
            .is_err()
        );
        assert!(cycle(|_| Ok(status(false)), || {}).is_err());
    }

    #[test]
    fn switching_checks_fresh_status_after_ack() {
        for wanted in [true, false] {
            for actual in [true, false] {
                let mut set = [0; 64];
                set[..2].copy_from_slice(&[1, 0xbb]);
                set[6] = u8::from(wanted);
                let mut steps = [
                    (QUERY, status(!wanted)),
                    (set, [0; 64]),
                    (QUERY, status(actual)),
                ]
                .into_iter();
                let result = run(Some(wanted), |request| {
                    let (expected, reply) = steps.next().unwrap();
                    assert_eq!(request, expected);
                    Ok(reply)
                });
                assert!(steps.next().is_none());
                assert_eq!(result.is_ok(), actual == wanted);
            }
        }
    }
}
