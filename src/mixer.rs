use crate::audio::{self, Endpoint};
use std::io::Write;
use std::process::{Child, Command, Stdio};

/// Runs an audio session command, capturing the diagnostic for the panel.
fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let result = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if !result.status.success() {
        let message = String::from_utf8_lossy(&result.stderr);
        return Err(format!("{program}: {}", message.trim()));
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

/// Sets master output or capture volume using WirePlumber's native percent scale.
pub fn volume(endpoint: &Endpoint, value: u32) -> Result<(), String> {
    run(
        "wpctl",
        &["set-volume", &endpoint.id.to_string(), &format!("{value}%")],
    )?;
    Ok(())
}

/// Toggles the mute state of the selected endpoint.
pub fn mute(endpoint: &Endpoint) -> Result<(), String> {
    run("wpctl", &["set-mute", &endpoint.id.to_string(), "toggle"])?;
    Ok(())
}

/// Applies channel volumes without overwriting the mute state or other node properties.
pub fn channel_volumes(endpoint: &Endpoint, values: &[f64]) -> Result<(), String> {
    if values.len() != endpoint.channels.len()
        || values.is_empty()
        || values
            .iter()
            .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
    {
        return Err("Os níveis dos canais precisam estar entre 0% e 100%.".into());
    }
    let input = format!("{{ channelVolumes = {} }}", serde_json::json!(values));
    run(
        "pw-cli",
        &["set-param", &endpoint.id.to_string(), "Props", &input],
    )?;
    Ok(())
}

/// Converts PipeWire's linear channel amplitude to WirePlumber's cubic UI percentage.
pub fn percent(amplitude: f64) -> f64 {
    (amplitude.clamp(0.0, 1.0).cbrt() * 100.0).round()
}

/// Reports the strongest channel as the master volume.
pub fn master(endpoint: &Endpoint) -> f64 {
    percent(endpoint.channels.iter().copied().fold(0.0, f64::max))
}

/// Reads only the hardware side-monitor gain and the hardware auto-gain switch.
pub fn alsa_controls(card: u64) -> (Option<f64>, Option<bool>) {
    let card = card.to_string();
    let side = run("amixer", &["-c", &card, "sget", "Sidetone"])
        .ok()
        .and_then(|data| {
            if data.contains("[off]") {
                return Some(0.0);
            }
            data.split_once("%]")?.0.rsplit_once('[')?.1.parse().ok()
        });
    let agc = run("amixer", &["-c", &card, "sget", "Auto Gain Control"])
        .ok()
        .and_then(|data| {
            if data.contains("[on]") {
                Some(true)
            } else if data.contains("[off]") {
                Some(false)
            } else {
                None
            }
        });
    (side, agc)
}

/// Sets microphone monitoring gain on this USB card.
pub fn sidetone(card: u64, value: u32) -> Result<(), String> {
    let switch = if value == 0 { "mute" } else { "unmute" };
    run(
        "amixer",
        &[
            "-q",
            "-c",
            &card.to_string(),
            "sset",
            "Sidetone",
            &format!("{value}%"),
            switch,
        ],
    )?;
    Ok(())
}

/// Toggles the device's built-in automatic microphone gain.
pub fn auto_gain(card: u64, enabled: bool) -> Result<(), String> {
    run(
        "amixer",
        &[
            "-q",
            "-c",
            &card.to_string(),
            "sset",
            "Auto Gain Control",
            if enabled { "unmute" } else { "mute" },
        ],
    )?;
    Ok(())
}

/// Updates the EQ on a running graph without changing its links or mixer volume.
pub fn playback_equalizer(endpoint: &Endpoint, gains: [i32; 10]) -> Result<(), String> {
    run("pw-cli", &["set-param", &endpoint.id.to_string(), "Props", &audio::playback_eq_params(gains)])?;
    Ok(())
}

/// Changes microphone EQ in place, preserving the virtual source and its active users.
pub fn microphone_equalizer(endpoint: &Endpoint, gains: [i32; 10]) -> Result<(), String> {
    run("pw-cli", &["set-param", &endpoint.id.to_string(), "Props", &audio::microphone_eq_params(gains)])?;
    Ok(())
}

/// Selects the virtual sink after it has been published in the current session.
pub fn select(endpoint: &Endpoint) -> Result<(), String> {
    run("wpctl", &["set-default", &endpoint.id.to_string()])?;
    Ok(())
}

/// Returns the virtual sink's route to its physical device while respecting manual overrides.
pub fn restore_headset(target: u64) -> Result<(), String> {
    let current = audio::scan_for(Some(target))?;
    if current.configured_sink.as_deref() == Some(audio::input_name().as_str()) {
        if let Some(headset) = current.output {
            return select(&headset);
        }
    }
    Ok(())
}

/// Sends a brief, quiet, single-channel tone to a verified sink.
pub fn test_channel(
    endpoint: &Endpoint,
    selected: usize,
    channels: usize,
) -> Result<Child, String> {
    if selected >= channels || (channels != 8 && channels != 2) {
        return Err("Canal inválido.".into());
    }
    let layout = audio::CHANNELS[..channels].join(",");
    let mut child = Command::new("pw-play")
        .args([
            "--raw",
            "--format=s16",
            "--rate=48000",
            "--latency=20ms",
            "--channels",
            &channels.to_string(),
            "--channel-map",
            &layout,
            "--target",
            &endpoint.serial.to_string(),
            "-P",
            "{ node.dont-fallback = true }",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("pw-play: {e}"))?;
    if let Some(mut input) = child.stdin.take() {
        std::thread::spawn(move || {
            let mut sample = vec![0u8; channels * 2];
            for frame in 0..12_000 {
                let fade = f64::from(frame.min(12_000 - frame).min(480)) / 480.0;
                let value = ((f64::from(frame) * std::f64::consts::TAU * 440.0 / 48_000.0).sin()
                    * fade
                    * 2700.0) as i16;
                sample[selected * 2..selected * 2 + 2].copy_from_slice(&value.to_le_bytes());
                if input.write_all(&sample).is_err() {
                    break;
                }
            }
        });
    }
    Ok(child)
}
