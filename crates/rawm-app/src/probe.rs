//! Read-only diagnostic against a physically connected device.
//!
//! `--probe` enumerates every RAWM HID interface, opens the vendor collection
//! and sends a single `QUERY`. It never writes a configuration block, never
//! saves to flash and never reboots the device.

use rawm_hid::{HidApiTransport, HidTransport, MockTransport};
use rawm_protocol::frame::{Frame, chunk_reports};

use crate::device::DeviceSession;
use crate::error::{Error, Result};

/// Runs the read-only probe.
///
/// # Errors
///
/// Returns an error when no vendor collection is present or the device does
/// not answer the query.
pub fn run(mock: bool) -> Result<()> {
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
        .filter(|info| info.is_rawm() && info.is_vendor_collection() && info.model().is_some())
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
    let session =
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
    println!("onboard:  slot {}", session.onboard_index);
    println!("dpi table: {:?}", session.param.dpi_levels);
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
