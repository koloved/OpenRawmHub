//! Read-only diagnostic against a physically connected device.
//!
//! `--probe` enumerates every RAWM HID interface, opens the vendor collection
//! and sends a single `QUERY`. It never writes a configuration block, never
//! saves to flash and never reboots the device.

use rawm_hid::{HidApiTransport, HidTransport, MockTransport};
use rawm_protocol::frame::{Frame, chunk_reports};
use rawm_protocol::mouse::MouseParam;

use crate::device::DeviceSession;
use crate::error::{Error, Result};

/// Runs the read-only probe.
///
/// # Errors
///
/// Returns an error when no vendor collection is present or the device does
/// not answer the query.
pub fn run(mock: bool, pid: Option<u16>) -> Result<()> {
    let mut transport: Box<dyn HidTransport> = if mock {
        Box::new(MockTransport::with_default_devices())
    } else {
        Box::new(HidApiTransport::new()?)
    };

    let devices = transport.enumerate()?;
    println!("RAWM HID interfaces ({} total):", devices.len());
    for info in &devices {
        if !info.is_rawm() {
            continue;
        }
        println!(
            "  vid={:04X} pid={:04X} itf={:<2} usage_page=0x{:04X} usage=0x{:04X} vendor={} model={}",
            info.vendor_id,
            info.product_id,
            info.interface_number,
            info.usage_page,
            info.usage,
            info.is_vendor_collection(),
            info.model().map_or("unknown", |model| model.id),
        );
        println!("    path: {}", info.path);
    }

    let mut candidates: Vec<_> = devices
        .iter()
        .filter(|info| {
            info.is_rawm()
                && info.is_vendor_collection()
                && info.model().is_some()
                && pid.is_none_or(|wanted| info.product_id == wanted)
        })
        .cloned()
        .collect();
    // Prefer a wired device: a receiver with no paired mouse still answers, and
    // it would otherwise hide the device the user actually plugged in.
    candidates.sort_by_key(|info| {
        info.model()
            .map_or(1, |model| i32::from(model.transport.is_wireless()))
    });
    if candidates.is_empty() {
        return Err(Error::Ipc(
            "no RAWM vendor HID collection found; connect the device and retry".to_owned(),
        ));
    }

    let mut session = None;
    for target in candidates {
        println!(
            "\nOpening vendor collection: vid={:04X} pid={:04X} itf={}",
            target.vendor_id, target.product_id, target.interface_number
        );
        match DeviceSession::open(transport.as_mut(), target.clone()) {
            Ok(opened) => {
                session = Some(opened);
                break;
            }
            Err(error) => {
                println!("  no answer: {error}");
                raw_diagnostic(transport.as_mut(), &target);
            }
        }
    }
    let mut session =
        session.ok_or_else(|| Error::Ipc("no RAWM device answered the query".to_owned()))?;
    println!("model:    {}", session.model.name);
    println!(
        "firmware: {}",
        session.firmware.as_deref().unwrap_or("unknown")
    );
    println!(
        "battery:  {}",
        session
            .battery_percent
            .map(|percent| format!("{percent}%"))
            .unwrap_or_else(|| "unknown".to_owned())
    );
    println!("charging: {}", session.charging);
    println!(
        "cpi:      {} x {}",
        session.param.cpi_x, session.param.cpi_y
    );
    println!("polling:  {} Hz", session.param.polling_rate);
    println!("lod:      {}", session.param.lod);
    println!("power:    {}", session.param.power_mode);
    println!("motion:   {}", session.param.motion_sync);
    println!("ripple:   {}", session.param.ripple_control);
    println!(
        "onboard:  slot {} of {}",
        session.onboard_index, session.onboard_slots
    );
    println!("dpi table: {:?}", session.param.dpi_levels);
    println!("buttons (loaded={}):", session.config_loaded);
    let btn_count = usize::from(session.model.caps.buttons).min(8);
    for (idx, action) in session.keys.buttons[..btn_count].iter().enumerate() {
        println!("  M{}: {:?}", idx + 1, action);
    }
    match session.read_rssi() {
        Ok(Some(rssi)) => println!("rssi:     {rssi} (raw)"),
        Ok(None) => println!("rssi:     no answer to READ_RSSI"),
        Err(error) => println!("rssi:     READ_RSSI failed: {error}"),
    }
    println!("\nraw info JSON:");
    println!(
        "{}",
        serde_json::to_string_pretty(&session.device_info).unwrap_or_default()
    );
    let stream = session.raw_stream();
    println!("\nraw stream ({}B):", stream.len());
    let printable: String = stream
        .chars()
        .map(|character| {
            if character.is_ascii_graphic() || character == ' ' {
                character
            } else {
                '.'
            }
        })
        .collect();
    println!("{}", &printable[..printable.len().min(1200)]);
    Ok(())
}

/// Runs the reversible RAM-only write test.
///
/// Never sends `SAVE_CONFIG_TO_FDS (0x34)`, `RESTORE (0x35)` or `REBOOT (0x33)`:
/// every change lives in device RAM and is reverted before the test returns.
///
/// # Errors
///
/// Returns an error when the device does not answer or a read-back does not
/// match what was written.
pub fn write_test(mock: bool, pid: Option<u16>) -> Result<()> {
    let mut transport: Box<dyn HidTransport> = if mock {
        Box::new(MockTransport::with_default_devices())
    } else {
        Box::new(HidApiTransport::new()?)
    };
    let devices = transport.enumerate()?;
    let mut candidates: Vec<_> = devices
        .iter()
        .filter(|info| {
            info.is_rawm()
                && info.is_vendor_collection()
                && info.model().is_some()
                && pid.is_none_or(|wanted| info.product_id == wanted)
        })
        .cloned()
        .collect();
    candidates.sort_by_key(|info| {
        info.model()
            .map_or(1, |model| i32::from(model.transport.is_wireless()))
    });

    let mut session = None;
    for target in candidates {
        match DeviceSession::open(transport.as_mut(), target) {
            Ok(opened) => {
                session = Some(opened);
                break;
            }
            Err(error) => println!("  no answer: {error}"),
        }
    }
    let mut session =
        session.ok_or_else(|| Error::Ipc("no RAWM device answered the query".to_owned()))?;

    println!("device:   {}", session.model.name);
    println!(
        "firmware: {}",
        session.firmware.as_deref().unwrap_or("unknown")
    );

    // Step 1 — write back exactly what the device reported.
    let original = MouseParam::from_info(&session.device_info);
    println!(
        "\n[1] writing the reported parameters back (cpi {}, polling {} Hz)",
        original.cpi_x, original.polling_rate
    );
    session.write_param(original.clone())?;
    if mock {
        session.refresh()?;
    } else {
        refresh_with_retry(&mut session)?;
    }
    let read_back = MouseParam::from_info(&session.device_info);
    println!(
        "    read back: cpi {} · polling {} Hz · lod {} · power {} · ms {} · rctrl {}",
        read_back.cpi_x,
        read_back.polling_rate,
        read_back.lod,
        read_back.power_mode,
        read_back.motion_sync,
        read_back.ripple_control
    );
    if read_back.polling_rate != original.polling_rate {
        return Err(Error::Ipc(format!(
            "read-back mismatch: wrote {} Hz, device reports {} Hz",
            original.polling_rate, read_back.polling_rate
        )));
    }
    println!("    OK — the write path works and the device kept its values");

    // Step 2 — change one safe parameter and prove it reached the hardware.
    let target_rate = if original.polling_rate == 500 {
        250
    } else {
        500
    };
    println!(
        "\n[2] changing polling {} Hz -> {} Hz (RAM only)",
        original.polling_rate, target_rate
    );
    let mut changed = original.clone();
    changed.polling_rate = target_rate;
    session.write_param(changed)?;
    if mock {
        session.refresh()?;
    } else {
        refresh_with_retry(&mut session)?;
    }
    let after_change = MouseParam::from_info(&session.device_info);
    println!("    device now reports {} Hz", after_change.polling_rate);
    if after_change.polling_rate != target_rate {
        return Err(Error::Ipc(format!(
            "the device did not accept the change: expected {target_rate} Hz, got {} Hz",
            after_change.polling_rate
        )));
    }
    println!("    OK — the change is visible on the hardware");

    // Step 3 — restore the original value.
    println!("\n[3] restoring polling {} Hz", original.polling_rate);
    session.write_param(original.clone())?;
    if mock {
        session.refresh()?;
    } else {
        refresh_with_retry(&mut session)?;
    }
    let restored = MouseParam::from_info(&session.device_info);
    println!("    device now reports {} Hz", restored.polling_rate);
    if restored.polling_rate != original.polling_rate {
        return Err(Error::Ipc(format!(
            "restore failed: expected {} Hz, got {} Hz",
            original.polling_rate, restored.polling_rate
        )));
    }
    println!("    OK — original value restored");
    println!("\nno 0x34, 0x35 or 0x33 packet was sent");
    Ok(())
}

/// Runs a reversible RAM-only remap test strictly on M6 (index 5), never touching M1 or flash (`0x34`).
///
/// # Errors
///
/// Returns an error when no RAWM device answers or read-back disagrees with the write.
pub fn remap_test(mock: bool, pid: Option<u16>) -> Result<()> {
    use rawm_protocol::buttons::{Action, MouseButton};

    let mut transport: Box<dyn HidTransport> = if mock {
        Box::new(MockTransport::with_default_devices())
    } else {
        Box::new(HidApiTransport::new()?)
    };
    let devices = transport.enumerate()?;
    let mut candidates: Vec<_> = devices
        .iter()
        .filter(|info| {
            info.is_rawm()
                && info.is_vendor_collection()
                && info.model().is_some()
                && pid.is_none_or(|wanted| info.product_id == wanted)
        })
        .cloned()
        .collect();
    candidates.sort_by_key(|info| {
        info.model()
            .map_or(1, |model| i32::from(model.transport.is_wireless()))
    });

    let mut session = None;
    for target in candidates {
        match DeviceSession::open(transport.as_mut(), target) {
            Ok(opened) => {
                session = Some(opened);
                break;
            }
            Err(error) => println!("  no answer: {error}"),
        }
    }
    let mut session =
        session.ok_or_else(|| Error::Ipc("no RAWM device answered the query".to_owned()))?;

    println!("device:   {}", session.model.name);
    let original_m6 = session.keys.buttons[5];
    println!(
        "[1] current M6 = {:?} (M1 = {:?})",
        original_m6, session.keys.buttons[0]
    );

    let replacement = if original_m6 == Action::DpiUp {
        Action::Mouse(MouseButton::Middle)
    } else {
        Action::DpiUp
    };
    println!("[2] remapping M6 -> {replacement:?} (RAM only, single 0x16/0x18 without 0x03/0x34)");
    session.write_single_button(5, replacement)?;
    if mock {
        session.refresh()?;
    } else {
        refresh_with_retry(&mut session)?;
    }
    println!("    read back M6 = {:?}", session.keys.buttons[5]);
    if session.keys.buttons[5] != replacement {
        // Attempt best-effort restore before returning error.
        let _ = session.write_single_button(5, original_m6);
        return Err(Error::Ipc(format!(
            "M6 read-back mismatch: expected {replacement:?}, got {:?}",
            session.keys.buttons[5]
        )));
    }

    println!("[3] restoring original M6 = {original_m6:?}");
    session.write_single_button(5, original_m6)?;
    if mock {
        session.refresh()?;
    } else {
        refresh_with_retry(&mut session)?;
    }
    println!("    read back M6 = {:?}", session.keys.buttons[5]);
    if session.keys.buttons[5] != original_m6 {
        return Err(Error::Ipc(format!(
            "M6 restore mismatch: expected {original_m6:?}, got {:?}",
            session.keys.buttons[5]
        )));
    }
    println!("    OK — M6 remapped cleanly without touching 0x34 or M1");
    Ok(())
}

/// Waits for the device to settle after a write and re-queries it.
fn refresh_with_retry(session: &mut DeviceSession) -> Result<()> {
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let mut last = None;
    for _ in 0..3 {
        match session.refresh() {
            Ok(()) => return Ok(()),
            Err(error) => {
                last = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(800));
            }
        }
    }
    Err(last.unwrap_or_else(|| Error::Ipc("the device did not answer".to_owned())))
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes one query and dumps whatever the device sends back.
fn raw_diagnostic(transport: &mut dyn HidTransport, target: &rawm_hid::HidDeviceInfo) {
    let Ok(mut device) = transport.open(target) else {
        println!("  diagnostic: cannot reopen the device");
        return;
    };
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let Ok(body) = Frame::query(timestamp).encode() else {
        return;
    };
    for report in chunk_reports(&body, None, 64) {
        println!("  TX {}B: {}", report.len(), hex(&report));
        if let Err(error) = device.write_report(&report) {
            println!("  write failed: {error}");
            return;
        }
    }
    let mut seen = 0usize;
    let mut dump = String::new();
    let mut reassembler = rawm_protocol::frame::Reassembler::new();
    let mut text = String::new();
    let mut frames = 0usize;
    for _ in 0..60 {
        let mut buffer = [0u8; 128];
        match device.read_report(&mut buffer, 300) {
            Ok(0) => {}
            Ok(read) => {
                let report = &buffer[..read];
                // Skip the idle wired status reports: their stream section is
                // all 0xFF, so they carry no protocol data.
                let idle = report.first() == Some(&0x52)
                    && report
                        .get(19..35)
                        .is_some_and(|s| s.iter().all(|b| *b == 0xFF));
                if idle {
                    continue;
                }
                seen += 1;
                println!("  RX {read}B: {}", hex(report));
                dump.push_str(&hex(report));
                dump.push('\n');
                if let rawm_protocol::report::Inbound::Wired(stream) =
                    rawm_protocol::report::parse_report(report)
                {
                    if seen <= 3 {
                        println!("    stream: {}", hex(stream));
                    }
                    reassembler.push(stream);
                    text.push_str(&String::from_utf8_lossy(stream));
                    while let Some(frame) = reassembler.next_frame() {
                        frames += 1;
                        println!(
                            "    frame cmd=0x{:X} len={} head={}",
                            frame.cmd.as_u8(),
                            frame.payload.len(),
                            hex(&frame.payload[..frame.payload.len().min(12)])
                        );
                    }
                }
            }
            Err(error) => {
                println!("  read failed: {error}");
                return;
            }
        }
    }
    println!("  non-idle reports: {seen}");
    println!("  frames parsed: {frames} · text {}B", text.len());
    if let Some(start) = text.find("\"r\":") {
        let from = text[..start].rfind('{').unwrap_or(start);
        println!(
            "  info candidate: {}",
            &text[from..(from + 200).min(text.len())]
        );
    }
    if !dump.is_empty() {
        let path = std::path::Path::new("target/probe-dump.txt");
        let _ = std::fs::write(path, &dump);
        println!("  dump written to {}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_probe_and_m6_remap_round_trip() {
        run(true, Some(0x232C)).expect("mock probe succeeds");
        remap_test(true, Some(0x232C)).expect("mock M6 remap and restore succeeds");
    }
}
