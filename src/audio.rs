use serde_json::Value;
use std::fmt::Write;
use std::fs::{self, DirBuilder};
use std::os::unix::fs::DirBuilderExt;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CHANNELS: [&str; 8] = ["FL", "FR", "FC", "LFE", "RL", "RR", "SL", "SR"];
pub fn thx_profile_path() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|path| !path.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|dir| PathBuf::from(dir).join(".local/share")))?;
    Some(data.join("srazer/thx-0527.wav"))
}

fn validated_thx_profile() -> Result<Vec<u8>, String> {
    const PROFILE_BYTES: usize = 68 + 32768 * 16 * 4;
    let path = thx_profile_path().ok_or("Pasta de dados do SRazer indisponível.")?;
    if !path.is_file() {
        return Err(format!("Perfil THX ausente: {}", path.display()));
    }
    let file = fs::File::open(&path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::with_capacity(PROFILE_BYTES);
    file.take((PROFILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if !is_thx_profile(&bytes) {
        return Err("Perfil THX inválido. Gere novamente o WAV com o renderizador OEM.".into());
    }
    Ok(bytes)
}

/// Checks the same profile bytes used at activation, so corrupt files are never advertised as ready.
pub fn thx_profile_ready() -> bool { validated_thx_profile().is_ok() }

/// Accepts the bounded 48 kHz, 16-channel layout emitted by the profile validator.
fn is_thx_profile(bytes: &[u8]) -> bool {
    let Some(data) = bytes.len().checked_sub(68) else { return false; };
    if ![4096, 8192, 16384, 32768].map(|taps| taps * 16 * 4).contains(&data)
        || &bytes[..4] != b"RIFF"
        || bytes[4..8] != (60 + data as u32).to_le_bytes()
        || &bytes[8..16] != b"WAVEfmt "
        || bytes[16..20] != 40_u32.to_le_bytes()
        || bytes[20..24] != [0xfe, 0xff, 16, 0]
        || bytes[24..28] != 48000_u32.to_le_bytes()
        || bytes[28..32] != (48000_u32 * 64).to_le_bytes()
        || bytes[32..40] != [64, 0, 32, 0, 22, 0, 32, 0]
        || bytes[40..44] != [0; 4]
        || bytes[44..60] != [3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]
        || &bytes[60..64] != b"data"
        || bytes[64..68] != (data as u32).to_le_bytes()
    {
        return false;
    }
    let mut active = [false; 16];
    for (index, sample) in bytes[68..].chunks_exact(4).enumerate() {
        let value = f32::from_le_bytes(sample.try_into().unwrap());
        if !value.is_finite() || value.abs() > 8.0 {
            return false;
        }
        active[index % 16] |= value.abs() > 1e-4;
    }
    active.into_iter().all(|heard| heard)
}

/// USB interfaces and PipeWire endpoints observed independently.
pub struct Headset {
    pub usb: bool,
    pub sinks: Vec<u64>,
    pub outputs: Vec<(u64, String)>,
    pub output_is_kraken: bool,
    pub published: Option<Endpoint>,
    pub spatial_streams: usize,
    pub microphone_eq: Option<Endpoint>,
    pub playback_equalizer: Option<Endpoint>,
    pub output: Option<Endpoint>,
    pub microphone: Option<Endpoint>,
    pub active_sink: Option<String>,
    pub configured_sink: Option<String>,
}

/// Finds the device without depending on ALSA card numbers, translated names or a serial string.
pub fn usb_present() -> bool {
    fs::read_dir("/sys/bus/usb/devices").is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let path = entry.path();
            [("idVendor", "1532"), ("idProduct", "0527")]
                .iter()
                .all(|(file, id)| {
                    fs::read_to_string(path.join(file)).is_ok_and(|v| v.trim() == *id)
                })
        })
    })
}

/// Queries the active user's PipeWire session.
pub fn scan() -> Result<Headset, String> {
    scan_for(None)
}

pub fn scan_for(selection: Option<u64>) -> Result<Headset, String> {
    let snapshot = Command::new("pw-dump")
        .output()
        .map_err(|e| format!("Não foi possível executar pw-dump: {e}"))?;
    if !snapshot.status.success() {
        return Err("Sessão PipeWire indisponível. Verifique PipeWire e WirePlumber.".into());
    }
    let objects: Vec<Value> = serde_json::from_slice(&snapshot.stdout)
        .map_err(|e| format!("Resposta do PipeWire inválida: {e}"))?;
    let kraken = razer_nodes(&objects, "Audio/Sink", Some(0x0527));
    let playback = razer_nodes(&objects, "Audio/Sink", None);
    let outputs = playback.iter().map(|node| (node.serial, node.description.clone())).collect();
    let active_sink = default_sink(&objects, "default.audio.sink");
    let output = select_output(playback, &kraken, selection, active_sink.as_deref());
    let output_is_kraken = output.as_ref().is_some_and(|out| kraken.iter().any(|node| out.serial == node.serial));
    let microphone = output.as_ref().and_then(|out| {
        let device = out.device?;
        unique(razer_nodes(&objects, "Audio/Source", None)
            .into_iter().filter(|node| node.device == Some(device)).collect())
    });
    let find_node = |name: &str| objects.iter()
        .find(|object| object["type"] == "PipeWire:Interface:Node"
            && object["info"]["props"]["node.name"] == name)
        .and_then(endpoint);
    let published = find_node(&input_name());
    let spatial_streams = published.as_ref().map_or(0, |sink| active_stream_count(&objects, sink.id));
    Ok(Headset {
        usb: usb_present(),
        sinks: output.as_ref().map_or_else(Vec::new, |out| vec![out.serial]),
        outputs,
        output_is_kraken,
        output,
        microphone,
        published,
        spatial_streams,
        playback_equalizer: find_node(&playback_eq_name()),
        microphone_eq: find_node(&format!("kraken_spatial_mic_eq_{}", std::process::id())),
        active_sink,
        configured_sink: default_sink(&objects, DEFAULT_KEY),
    })
}

/// Counts active audio applications feeding the virtual sink, once per node.
fn active_stream_count(objects: &[Value], sink: u64) -> usize {
    let connected = objects.iter().filter_map(|link| {
        let info = &link["info"];
        if link["type"] == "PipeWire:Interface:Link" && info["state"] == "active"
            && info["input-node-id"].as_u64() == Some(sink) {
            info["output-node-id"].as_u64()
        } else {
            None
        }
    }).collect::<std::collections::HashSet<_>>();
    objects.iter().filter(|node| {
        node["type"] == "PipeWire:Interface:Node"
            && node["info"]["props"]["media.class"] == "Stream/Output/Audio"
            && node["id"].as_u64().is_some_and(|id| connected.contains(&id))
    }).count()
}

/// Retains an endpoint only when the device can be selected unambiguously.
fn unique(mut endpoints: Vec<Endpoint>) -> Option<Endpoint> {
    if endpoints.len() == 1 {
        endpoints.pop()
    } else {
        None
    }
}

fn select_output(playback: Vec<Endpoint>, kraken: &[Endpoint], selection: Option<u64>, active: Option<&str>) -> Option<Endpoint> {
    let wanted = selection.or_else(|| match kraken {
        [preferred] => Some(preferred.serial),
        _ => playback.iter().find(|out| Some(out.name.as_str()) == active).map(|out| out.serial),
    });
    if let Some(serial) = wanted {
        playback.into_iter().find(|out| out.serial == serial)
    } else {
        unique(playback)
    }
}

pub const DEFAULT_KEY: &str = "default.configured.audio.sink";

/// Reads WirePlumber's selected node name from the PipeWire default metadata object.
fn default_sink(objects: &[Value], key: &str) -> Option<String> {
    objects.iter().find(|object| {
        object["type"] == "PipeWire:Interface:Metadata"
            && object["props"]["metadata.name"] == "default"
    })?["metadata"]
        .as_array()?
        .iter()
        .find(|entry| entry["subject"] == 0 && entry["key"] == key)?["value"]["name"]
        .as_str()
        .map(str::to_owned)
}

/// Stores the global and lifetime-stable IDs plus the live PipeWire mixer values.
pub struct Endpoint {
    pub id: u64,
    pub serial: u64,
    pub name: String,
    pub description: String,
    pub display_name: String,
    pub device: Option<u64>,
    pub card: Option<u64>,
    pub channels: Vec<f64>,
    pub muted: Option<bool>,
}

/// Extracts the first SPA Props object which reports actual channel volumes.
fn endpoint(object: &Value) -> Option<Endpoint> {
    let props = &object["info"]["props"];
    let params = object["info"]["params"]["Props"]
        .as_array()
        .and_then(|params| {
            params
                .iter()
                .find(|param| param["channelVolumes"].is_array())
        });
    let description = props["node.description"].as_str().or(props["node.name"].as_str())?;
    let display_name = props["node.nick"].as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(description);
    Some(Endpoint {
        id: object["id"].as_u64()?,
        serial: props["object.serial"].as_u64()?,
        name: props["node.name"].as_str()?.to_owned(),
        description: description.to_owned(),
        display_name: display_name.to_owned(),
        device: props["device.id"].as_u64(),
        card: props["api.alsa.pcm.card"]
            .as_u64()
            .or_else(|| props["api.alsa.pcm.card"].as_str()?.parse().ok()),
        channels: params
            .and_then(|param| param["channelVolumes"].as_array())
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect(),
        muted: params.and_then(|param| param["mute"].as_bool()),
    })
}

/// Selects physical audio nodes backed by a Razer USB vendor ID.
fn razer_nodes(objects: &[Value], class: &str, product: Option<u64>) -> Vec<Endpoint> {
    let devices: Vec<_> = objects
        .iter()
        .filter(|object| {
            let props = &object["info"]["props"];
            object["type"] == "PipeWire:Interface:Device"
                && usb_id(&props["device.vendor.id"]) == Some(0x1532)
                && product.is_none_or(|id| usb_id(&props["device.product.id"]) == Some(id))
        })
        .filter_map(|object| object["id"].as_u64())
        .collect();
    objects
        .iter()
        .filter(|object| {
            let props = &object["info"]["props"];
            object["type"] == "PipeWire:Interface:Node"
                && props["media.class"] == class
                && props["node.virtual"] != true
                && (class != "Audio/Sink" || props["audio.channels"] == 2)
                && props["device.id"]
                    .as_u64()
                    .is_some_and(|id| devices.contains(&id))
        })
        .filter_map(endpoint)
        .collect()
}

/// Parses the numeric or hex-string USB identifiers published by PipeWire.
fn usb_id(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        let text = value.as_str()?;
        if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            u64::from_str_radix(hex, 16).ok()
        } else { text.parse().ok() }
    })
}

/// Names the virtual sink for this application process.
pub fn input_name() -> String {
    format!("kraken_spatial_input_{}", std::process::id())
}

/// Creates the eight-input, two-output HRTF graph with headroom for summed channels.
fn spatial_config(target: u64, gains: [i32; 10]) -> String {
    let name = input_name();
    let label = "SRazer · THX 7.1";
    let mut nodes = String::new();
    let mut links = String::new();
    let mut inputs = String::new();
    for (index, channel) in CHANNELS.iter().enumerate() {
        writeln!(
            nodes,
            "{{ type = builtin label = copy name = src{channel} }}"
        )
        .unwrap();
        for (ear, side) in ["L", "R"].into_iter().enumerate() {
            let ir_channel = index * 2 + ear;
            let port = index + 1;
            writeln!(
                nodes,
                "{{ type = builtin label = convolver name = ir{channel}{side}
                 config = {{ filename = \"spatial.wav\" channel = {ir_channel} gain = 1 }} }}"
            )
            .unwrap();
            writeln!(
                links,
                "{{ output = \"src{channel}:Out\" input = \"ir{channel}{side}:In\" }}
                {{ output = \"ir{channel}{side}:Out\" input = \"mix{side}:In {port}\" }}"
            )
            .unwrap();
        }
        write!(inputs, " \"src{channel}:In\"").unwrap();
    }
    for side in ["L", "R"] {
        eq_chain(side, gains, &mut nodes, &mut links);
        writeln!(links, r#"{{ output = "mix{side}:Out" input = "{side}trim:In" }}"#).unwrap();
    }
    format!(
        r#"
context.spa-libs = {{ audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }}
context.modules = [
  {{ name = libpipewire-module-rt flags = [ ifexists nofail ] }}
  {{ name = libpipewire-module-protocol-native }}
  {{ name = libpipewire-module-client-node }}
  {{ name = libpipewire-module-adapter }}
  {{ name = libpipewire-module-filter-chain args = {{
    node.description = "{label}"
    filter.graph = {{
      nodes = [ {nodes}
        {{ type = builtin label = mixer name = mixL }}
        {{ type = builtin label = mixer name = mixR }}
      ]
      links = [ {links} ]
      inputs = [ {inputs} ]
      outputs = [ "Leq9:Out" "Req9:Out" ]
    }}
    capture.props = {{
      node.name = "{name}"
      media.class = Audio/Sink
      audio.channels = 8
      node.rate = "1/48000"
      audio.position = [ FL FR FC LFE RL RR SL SR ]
      priority.session = 0
    }}
    playback.props = {{
      node.name = "kraken_spatial_output"
      node.passive = true
      node.dont-fallback = true
      node.dont-reconnect = true
      target.object = "{target}"
      stream.dont-remix = true
      audio.channels = 2
      audio.position = [ FL FR ]
    }}
  }} }}
]
"#
    )
}

pub const EQ_FREQUENCIES: [u32; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

fn eq_headroom(gains: [i32; 10]) -> f64 {
    let peak = f64::from(gains.into_iter().max().unwrap_or(0).max(0));
    10.0_f64.powf(-peak * 1.75 / 20.0)
}

/// Encodes only filter gains and headroom, leaving node volume and mute untouched.
pub fn playback_eq_params(gains: [i32; 10]) -> String { equalizer_params(gains, &["L", "R"]) }

/// Updates the running mono graph without destroying its endpoint or application links.
pub fn microphone_eq_params(gains: [i32; 10]) -> String { equalizer_params(gains, &[""]) }

/// Shares the exact control names used by the generated mono and stereo graphs.
fn equalizer_params(gains: [i32; 10], prefixes: &[&str]) -> String {
    let mut props = String::from("{ params = [");
    for side in prefixes {
        write!(props, r#" "{side}trim:Mult" {:.8}"#, eq_headroom(gains)).unwrap();
        for (index, gain) in gains.into_iter().enumerate() {
            write!(props, r#" "{side}eq{index}:Gain" {gain}.0"#).unwrap();
        }
    }
    props.push_str(" ] }");
    props
}

fn playback_eq_name() -> String {
    format!("srazer_playback_eq_{}", std::process::id())
}

/// Writes one independent chain of ten peaking filters with headroom.
fn eq_chain(prefix: &str, gains: [i32; 10], nodes: &mut String, links: &mut String) {
    let headroom = eq_headroom(gains);
    writeln!(nodes, r#"{{ type = builtin label = linear name = {prefix}trim control = {{ "Mult" = {headroom} }} }}"#).unwrap();
    writeln!(links, r#"{{ output = "{prefix}trim:Out" input = "{prefix}eq0:In" }}"#).unwrap();
    for (index, (frequency, gain)) in EQ_FREQUENCIES.iter().zip(gains).enumerate() {
        writeln!(
            nodes,
            r#"{{ type = builtin label = bq_peaking name = {prefix}eq{index}
            control = {{ "Freq" = {frequency} "Q" = 1.4 "Gain" = {gain} }} }}"#
        )
        .unwrap();
        if index > 0 {
            writeln!(
                links,
                r#"{{ output = "{prefix}eq{}:Out" input = "{prefix}eq{index}:In" }}"#,
                index - 1
            )
            .unwrap();
        }
    }
}

/// Generates the explicit PipeWire sink for playback EQ.
fn playback_eq_config(target: u64, gains: [i32; 10]) -> String {
    let name = playback_eq_name();
    let mut nodes = String::new();
    let mut links = String::new();
    for side in ["L", "R"] {
        eq_chain(side, gains, &mut nodes, &mut links);
    }
    format!(r#"
context.spa-libs = {{ audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }}
context.modules = [
  {{ name = libpipewire-module-protocol-native }}
  {{ name = libpipewire-module-client-node }}
  {{ name = libpipewire-module-adapter }}
  {{ name = libpipewire-module-filter-chain args = {{
    node.description = "SRazer · Reprodução EQ"
    filter.graph = {{
      nodes = [ {nodes} ]
      links = [ {links} ]
      inputs = [ "Ltrim:In" "Rtrim:In" ]
      outputs = [ "Leq9:Out" "Req9:Out" ]
    }}
    capture.props = {{
      node.name = "{name}"
      media.class = Audio/Sink
      audio.channels = 2
      audio.position = [ FL FR ]
      priority.session = 0
    }}
    playback.props = {{
      node.name = "srazer_playback_eq_output"
      node.passive = true
      node.dont-fallback = true
      node.dont-reconnect = true
      target.object = "{target}"
      stream.dont-remix = true
      audio.channels = 2
      audio.position = [ FL FR ]
    }}
  }} }}
]
"#)
}

/// Generates the explicit mono source for microphone EQ.
fn microphone_config(target: u64, gains: [i32; 10]) -> String {
    let mut nodes = String::new();
    let mut links = String::new();
    eq_chain("", gains, &mut nodes, &mut links);
    format!(
        r#"
context.spa-libs = {{ audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }}
context.modules = [
  {{ name = libpipewire-module-protocol-native }}
  {{ name = libpipewire-module-client-node }}
  {{ name = libpipewire-module-adapter }}
  {{ name = libpipewire-module-filter-chain args = {{
    node.description = "SRazer · Microfone EQ"
    filter.graph = {{
      nodes = [ {nodes} ]
      links = [ {links} ]
      inputs = [ "trim:In" ]
      outputs = [ "eq9:Out" ]
    }}
    capture.props = {{
      node.name = "kraken_spatial_mic_input"
      target.object = "{target}"
      node.passive = true
      node.dont-fallback = true
      node.dont-reconnect = true
      audio.channels = 1
      audio.position = [ MONO ]
    }}
    playback.props = {{
      node.name = "kraken_spatial_mic_eq_{pid}"
      media.class = Audio/Source
      audio.channels = 1
      audio.position = [ MONO ]
      priority.session = 0
    }}
  }} }}
]
"#,
        pid = std::process::id()
    )
}

/// Owns the PipeWire client and removes its private files on exit.
pub struct Spatial {
    pub child: Child,
    pub target: u64,
    pub started: std::time::Instant,
    dir: PathBuf,
}

impl Spatial {
    /// Starts a graph for an explicit stereo output.
    pub fn start_thx(target: u64, gains: [i32; 10]) -> Result<Self, String> {
        let profile = validated_thx_profile()?;
        Self::launch(target, spatial_config(target, gains), Some(&profile))
    }

    /// Starts playback EQ for only the explicitly selected sink.
    pub fn start_playback_eq(target: u64, gains: [i32; 10]) -> Result<Self, String> {
        Self::launch(target, playback_eq_config(target, gains), None)
    }

    /// Starts an explicit virtual microphone without setting the default capture device.
    pub fn start_microphone_eq(target: u64, gains: [i32; 10]) -> Result<Self, String> {
        if gains.iter().any(|gain| !(-12..=12).contains(gain)) {
            return Err("Cada faixa precisa estar entre −12 dB e +12 dB.".into());
        }
        Self::launch(target, microphone_config(target, gains), None)
    }

    /// Starts an independent filter client with only its own private resources.
    fn launch(target: u64, configuration: String, response: Option<&[u8]>) -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?;
        let dir = std::env::temp_dir().join(format!(
            "kraken-spatial-{}-{}",
            std::process::id(),
            stamp.as_nanos()
        ));
        DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| e.to_string())?;
        let start = (|| {
            if let Some(response) = response {
                fs::write(dir.join("spatial.wav"), response)?;
            }
            fs::write(dir.join("spatial.conf"), configuration)?;
            Command::new("pipewire")
                .arg("-c")
                .arg(dir.join("spatial.conf"))
                .current_dir(&dir)
                .stdin(Stdio::null())
                .spawn()
        })();
        match start {
            Ok(child) => Ok(Self {
                child,
                target,
                dir,
                started: std::time::Instant::now(),
            }),
            Err(error) => {
                let _ = fs::remove_dir_all(&dir);
                Err(format!(
                    "Não foi possível iniciar o filtro PipeWire: {error}"
                ))
            }
        }
    }
}

impl Drop for Spatial {
    /// Waits for the child after requesting termination so no zombie remains.
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Verifies that a similar description, input or non-stereo profile cannot receive the output.
    #[test]
    fn only_active_streams_feed_the_virtual_output() {
        let nodes = serde_json::json!([
            {"type":"PipeWire:Interface:Node","id":8,"info":{"props":{"media.class":"Stream/Output/Audio"}}},
            {"type":"PipeWire:Interface:Node","id":9,"info":{"props":{"media.class":"Stream/Output/Audio"}}},
            {"type":"PipeWire:Interface:Link","info":{"state":"active","input-node-id":10,"output-node-id":8}},
            {"type":"PipeWire:Interface:Link","info":{"state":"active","input-node-id":10,"output-node-id":8}},
            {"type":"PipeWire:Interface:Link","info":{"state":"paused","input-node-id":10,"output-node-id":9}},
            {"type":"PipeWire:Interface:Link","info":{"state":"active","input-node-id":11,"output-node-id":9}}
        ]);
        assert_eq!(active_stream_count(nodes.as_array().unwrap(), 10), 1);
        assert_eq!(active_stream_count(nodes.as_array().unwrap(), 11), 1);
        assert_eq!(active_stream_count(nodes.as_array().unwrap(), 12), 0);
    }

    /// Rejects malformed headers, non-finite samples and missing ears before activation.
    #[test]
    fn validates_all_profile_channels_and_header_fields() {
        let data = 4096 * 16 * 4;
        let mut bytes = vec![0; 68 + data];
        bytes[..4].copy_from_slice(b"RIFF");
        bytes[4..8].copy_from_slice(&(60 + data as u32).to_le_bytes());
        bytes[8..16].copy_from_slice(b"WAVEfmt ");
        bytes[16..20].copy_from_slice(&40_u32.to_le_bytes());
        bytes[20..24].copy_from_slice(&[0xfe, 0xff, 16, 0]);
        bytes[24..28].copy_from_slice(&48000_u32.to_le_bytes());
        bytes[28..32].copy_from_slice(&(48000_u32 * 64).to_le_bytes());
        bytes[32..40].copy_from_slice(&[64, 0, 32, 0, 22, 0, 32, 0]);
        bytes[44..60].copy_from_slice(&[3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
        bytes[60..64].copy_from_slice(b"data");
        bytes[64..68].copy_from_slice(&(data as u32).to_le_bytes());
        for sample in bytes[68..132].chunks_exact_mut(4) { sample.copy_from_slice(&0.25_f32.to_le_bytes()); }
        assert!(is_thx_profile(&bytes));
        for index in [4, 24, 28, 32, 40, 44, 64] {
            let mut malformed = bytes.clone(); malformed[index] ^= 1;
            assert!(!is_thx_profile(&malformed), "header byte {index}");
        }
        let mut missing_ear = bytes.clone(); missing_ear[68..72].fill(0);
        assert!(!is_thx_profile(&missing_ear));
        let mut invalid = bytes.clone(); invalid[68..72].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(!is_thx_profile(&invalid));
        assert!(!is_thx_profile(&bytes[..bytes.len() - 1]));
        bytes.push(0); assert!(!is_thx_profile(&bytes));
    }

    /// Keeps every gain on its own mono band without writing volume or mute controls.
    #[test]
    fn live_microphone_eq_uses_mono_control_names() {
        let params = microphone_eq_params([2; 10]);
        assert_eq!(params.matches(":Gain").count(), 10);
        assert!(params.contains("\"trim:Mult\""));
        assert!(params.contains("\"eq9:Gain\" 2.0"));
        assert!(!params.contains("channelVolumes") && !params.contains("mute"));
        assert!(!params.contains("Leq"));
        let stereo = playback_eq_params([2; 10]);
        assert_eq!(stereo.matches(":Gain").count(), 20);
    }

    /// PipeWire may encode USB identifiers as JSON numbers, decimal strings or hex strings.
    #[test]
    fn accepts_numeric_usb_identifiers_without_name_matching() {
        for value in [json!(5426), json!("5426"), json!("0x1532"), json!("0X1532")] {
            assert_eq!(usb_id(&value), Some(0x1532));
        }
        for value in [json!("Razer"), json!(-1), Value::Null, json!("0xno")] {
            assert_eq!(usb_id(&value), None);
        }
    }

    #[test]
    fn playback_eq_keeps_the_ear_channels_independent() {
        let graph = playback_eq_config(52, [4; 10]);
        assert_eq!(graph.matches("label = bq_peaking").count(), 20);
        assert!(graph.contains(r#"inputs = [ "Ltrim:In" "Rtrim:In" ]"#));
        assert!(graph.contains(r#"outputs = [ "Leq9:Out" "Req9:Out" ]"#));
        assert!(graph.contains(r#"target.object = "52""#));
        assert!(graph.contains("node.dont-fallback = true"));
    }

    #[test]
    fn targets_only_the_kraken_stereo_sink() {
        let objects = json!([
            {"id":11,"type":"PipeWire:Interface:Device","info":{"props":{"device.vendor.id":"0x1532","device.product.id":"0x0527"}}},
            {"id":12,"type":"PipeWire:Interface:Device","info":{"props":{"device.vendor.id":"0x1532","device.product.id":"0x0520"}}},
            {"id":100,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"test","device.id":11,"media.class":"Audio/Sink","audio.channels":2,"object.serial":21}}},
            {"id":100,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"test","device.id":11,"media.class":"Audio/Source","audio.channels":2,"object.serial":22}}},
            {"id":100,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"test","device.id":12,"media.class":"Audio/Sink","audio.channels":2,"object.serial":23}}},
            {"id":100,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"test","device.id":11,"media.class":"Audio/Sink","audio.channels":8,"object.serial":24}}}
        ]);
        let sinks = razer_nodes(objects.as_array().unwrap(), "Audio/Sink", Some(0x0527));
        assert_eq!(
            sinks.iter().map(|sink| sink.serial).collect::<Vec<_>>(),
            [21]
        );
    }

    #[test]
    fn thx_graph_has_all_ear_channels_and_targets_only_the_selected_sink() {
        let graph = spatial_config(91, [3; 10]);
        assert!(graph.contains(r#"output = "mixL:Out" input = "Ltrim:In""#));
        assert!(graph.contains(r#"output = "mixR:Out" input = "Rtrim:In""#));
        assert!(graph.contains(r#"outputs = [ "Leq9:Out" "Req9:Out" ]"#));
        assert_eq!(graph.matches("label = bq_peaking").count(), 20);
        assert!(graph.contains("SRazer · THX 7.1"));
        assert!(graph.contains(r#"target.object = "91""#));
        for channel in 0..16 {
            assert!(graph.contains(&format!("channel = {channel} gain = 1 ")));
        }
        assert!(graph.contains("node.dont-fallback = true"));
        assert!(!is_thx_profile(b"RIFF"));
    }

    #[test]
    fn selects_an_explicit_stereo_device_without_falling_back() {
        let nodes = json!([
            {"id":11,"type":"PipeWire:Interface:Device","info":{"props":{"device.vendor.id":"0x1532"}}},
            {"id":12,"type":"PipeWire:Interface:Device","info":{"props":{"device.vendor.id":5426}}},
            {"id":13,"type":"PipeWire:Interface:Device","info":{"props":{"device.vendor.id":"0x8086"}}},
            {"id":103,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"spdif","device.id":13,"media.class":"Audio/Sink","audio.channels":2,"object.serial":24}}},
            {"id":100,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"usb","node.nick":"Razer Headset","node.description":"Razer Headset Stereo","device.id":11,"media.class":"Audio/Sink","audio.channels":2,"object.serial":21}}},
            {"id":101,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"bluez","device.id":12,"media.class":"Audio/Sink","audio.channels":2,"object.serial":22}}},
            {"id":102,"type":"PipeWire:Interface:Node","info":{"props":{"node.name":"virtual","media.class":"Audio/Sink","audio.channels":2,"object.serial":23}}}
        ]);
        let outputs = || razer_nodes(nodes.as_array().unwrap(), "Audio/Sink", None);
        assert_eq!(select_output(outputs(), &[], Some(22), Some("usb")).unwrap().serial, 22);
        assert!(select_output(outputs(), &[], Some(23), Some("usb")).is_none());
        assert!(select_output(outputs(), &[], Some(24), Some("spdif")).is_none());
        let usb = select_output(outputs(), &[], None, Some("usb")).unwrap();
        assert_eq!(usb.serial, 21);
        assert_eq!(usb.display_name, "Razer Headset");
        assert_eq!(usb.description, "Razer Headset Stereo");
        assert_eq!(select_output(outputs(), &[], Some(22), None).unwrap().display_name, "bluez");
    }

    /// Verifies all ten microphone bands are ordered and only the virtual source is advertised.
    #[test]
    fn builds_ten_band_mono_microphone_graph() {
        let mut gains = [0; 10];
        gains[5] = 6;
        let graph = microphone_config(54, gains);
        assert_eq!(graph.matches("label = bq_peaking").count(), 10);
        assert_eq!(graph.matches("output =").count(), 10);
        assert!(graph.contains(r#""Freq" = 1000 "Q" = 1.4 "Gain" = 6"#));
        assert!(graph.contains(r#"target.object = "54""#));
        assert!(graph.contains("media.class = Audio/Source"));
        assert!(graph.contains("node.dont-fallback = true"));
    }
}
