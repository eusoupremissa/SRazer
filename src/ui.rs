use crate::audio::{self, Headset, Spatial};
use crate::{autostart, hid, mixer, tray::Tray};
use gio::glib::{self, translate::from_glib_full, translate::from_glib_none};
use gio::prelude::*;
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::process::Child;
use std::process::ExitCode;

type Object = *mut c_void;
type Callback = extern "C" fn(Object, Object);

#[link(name = "libgtk-4.so.1", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn gtk_application_new(id: *const c_char, flags: c_uint) -> Object;
    fn gtk_application_get_windows(application: Object) -> *const glib::ffi::GList;
    fn gtk_builder_new_from_string(text: *const c_char, length: isize) -> Object;
    fn gtk_builder_get_object(builder: Object, name: *const c_char) -> Object;
    fn gtk_window_set_application(window: Object, application: Object);
    fn gtk_window_present(window: Object);
    fn gtk_window_destroy(window: Object);
    fn gtk_widget_set_visible(widget: Object, visible: c_int);
    fn gtk_widget_get_visible(widget: Object) -> c_int;
    fn gtk_window_close(window: Object);
    fn gtk_widget_get_display(widget: Object) -> Object;
    fn gtk_css_provider_new() -> Object;
    fn gtk_css_provider_load_from_data(provider: Object, data: *const c_char, length: isize);
    fn gtk_style_context_add_provider_for_display(
        display: Object,
        provider: Object,
        priority: c_uint,
    );
    fn gtk_widget_set_sensitive(widget: Object, sensitive: c_int);
    fn gtk_widget_add_css_class(widget: Object, class: *const c_char);
    fn gtk_widget_remove_css_class(widget: Object, class: *const c_char);
    fn gtk_toggle_button_get_active(button: Object) -> c_int;
    fn gtk_label_get_text(label: Object) -> *const c_char;
    fn gtk_label_set_text(label: Object, text: *const c_char);
    fn gtk_button_set_label(button: Object, text: *const c_char);
    fn gtk_range_get_value(range: Object) -> f64;
    fn gtk_range_set_value(range: Object, value: f64);
    fn gtk_check_button_get_active(button: Object) -> c_int;
    fn gtk_check_button_set_active(button: Object, active: c_int);
    fn gtk_drop_down_get_model(dropdown: Object) -> Object;
    fn gtk_drop_down_set_model(dropdown: Object, model: Object);
    fn gtk_drop_down_get_selected(dropdown: Object) -> c_uint;
    fn gtk_drop_down_set_selected(dropdown: Object, position: c_uint);
}

#[link(name = "libgio-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn g_application_quit(app: Object);
}

#[link(name = "libgobject-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn g_object_unref(object: Object);
    fn g_object_ref(object: Object) -> Object;
    fn g_signal_handler_block(object: Object, id: std::ffi::c_ulong);
    fn g_signal_handler_unblock(object: Object, id: std::ffi::c_ulong);
    fn g_signal_connect_data(
        instance: Object,
        name: *const c_char,
        handler: Callback,
        data: Object,
        destroy: Option<extern "C" fn(Object, Object)>,
        flags: c_uint,
    ) -> std::ffi::c_ulong;
}

#[link(name = "libglib-2.0.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn g_timeout_add(
        interval: c_uint,
        handler: extern "C" fn(Object) -> c_int,
        data: Object,
    ) -> c_uint;
    fn g_source_remove(tag: c_uint) -> c_int;
}

const IDLE: &str = "Escolha o modo espacial para converter áudio 7.1 em estéreo.";
const KNOBS: [&CStr; 5] = [
    c"volume",
    c"balance",
    c"microphone",
    c"sidetone",
    c"channel_gain",
];

struct Control {
    widget: Object,
    handler: std::ffi::c_ulong,
}

#[derive(Default)]
struct LedTest {
    presses: u32,
    led_on: bool,
}

impl LedTest {
    /// Changes only the requested lamp state during a hardware diagnostic.
    fn record(&mut self, presses: u8) -> Option<bool> {
        self.presses = self.presses.saturating_add(u32::from(presses));
        if presses % 2 == 0 {
            return None;
        }
        self.led_on = !self.led_on;
        Some(self.led_on)
    }
}

struct Panel {
    window: Object,
    app: Object,
    _tray: Option<Tray>,
    autostart: Object,
    autostart_status: Object,
    device_status: Object,
    status: Object,
    toggle: Object,
    spatial: Option<Spatial>,
    timer: c_uint,
    ticks: u8,
    hid: Option<hid::Device>,
    led_requested: Option<bool>,
    led_test: Option<LedTest>,
    spatial_ready: bool,
    spatial_for_kraken: bool,
    selected_output: Option<u64>,
    desktop: Option<Child>,
    hid_status: Object,
    mixer_status: Object,
    ranges: [Control; 5],
    agc: Control,
    output_mute: Object,
    mic_mute: Object,
    channel_select: Object,
    channel_test: Object,
    stereo: Object,
    surround: Object,
    route_checked: bool,
    tone: Option<Child>,
    microphone_eq: Option<Spatial>,
    playback_eq: Option<Spatial>,
    playback_curve: Option<[i32; 10]>,
    microphone_curve: Option<[i32; 10]>,
    eq_bands: [Object; 10],
    eq_apply: Object,
    eq_off: Object,
    eq_status: Object,
}

/// Runs one GTK application per graphical login and forwards commands from later invocations.
pub fn run(control_only: bool) -> ExitCode {
    let mut flags = gio::ffi::G_APPLICATION_HANDLES_COMMAND_LINE;
    if control_only {
        flags |= gio::ffi::G_APPLICATION_IS_LAUNCHER;
    }
    let app: gio::Application = unsafe {
        from_glib_full(
            gtk_application_new(
                c"io.github.eusoupremissa.SRazer".as_ptr(),
                flags,
            )
            .cast::<gio::ffi::GApplication>(),
        )
    };
    for (option, description) in [
        ("daemon", "Executa em segundo plano"),
        ("quit", "Encerra o SRazer"),
    ] {
        app.add_main_option(
            option,
            glib::Char(0),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            description,
            None,
        );
    }
    app.add_main_option("classic", glib::Char(0), glib::OptionFlags::NONE, glib::OptionArg::None,
        "Abre o painel GTK", None);
    app.add_main_option("control", glib::Char(0), glib::OptionFlags::NONE, glib::OptionArg::String,
        "Controle local do daemon", Some("OPERAÇÃO"));
    app.connect_startup(|_| {
        if let Err(error) = autostart::register_window_icon() {
            eprintln!("Ícone do SRazer: {error}");
        }
    });
    app.connect_activate(|app| {
        activate(app, false);
        let launched = unsafe { app.data::<usize>("srazer-panel") }.is_some_and(|data| {
            let panel = unsafe { &mut *(*data.as_ptr() as *mut Panel) };
            open_desktop(panel)
        });
        if !launched {
            activate(app, true);
        }
    });
    app.connect_command_line(|app, command| {
        let options = command.options_dict();
        if options.contains("quit") {
            app.quit();
        } else if let Ok(Some(request)) = options.lookup::<String>("control") {
            if !command.is_remote() {
                command.printerr_literal("O daemon do SRazer está desligado.\n");
                return glib::ExitCode::FAILURE;
            }
            let result = unsafe { app.data::<usize>("srazer-panel") }
                .ok_or_else(|| "Daemon indisponível.".to_string())
                .and_then(|data| control(unsafe { *data.as_ptr() as Object }, &request));
            return match result {
                Ok(response) => {
                    command.print_literal(&format!("{response}\n"));
                    glib::ExitCode::SUCCESS
                }
                Err(error) => {
                    command.printerr_literal(&format!("{error}\n"));
                    glib::ExitCode::FAILURE
                }
            };
        } else if options.contains("classic") {
            activate(app, true);
        } else if options.contains("daemon") {
            activate(app, false);
        } else {
            app.activate();
        }
        glib::ExitCode::SUCCESS
    });
    let signals = [libc::SIGTERM, libc::SIGINT].map(|signal| {
        let weak = app.downgrade();
        glib::unix_signal_add_local(signal, move || {
            if let Some(app) = weak.upgrade() {
                app.quit();
            }
            glib::ControlFlow::Continue
        })
    });
    let result = app.run();
    for signal in signals {
        signal.remove();
    }
    let window = existing_window(app.as_ptr().cast());
    if !window.is_null() {
        unsafe { gtk_window_destroy(window) };
    }
    ExitCode::from(result.get())
}

/// Finds the window even when it has never been shown or is hidden in the tray.
fn existing_window(app: Object) -> Object {
    let windows = unsafe { gtk_application_get_windows(app) };
    unsafe { windows.as_ref() }.map_or(std::ptr::null_mut(), |windows| windows.data)
}

/// Connects a GTK signal whose native signature is (object, user data) -> void.
unsafe fn connect(
    widget: Object,
    signal: &CStr,
    callback: Callback,
    data: Object,
) -> std::ffi::c_ulong {
    unsafe { g_signal_connect_data(widget, signal.as_ptr(), callback, data, None, 0) }
}

/// Builds the daemon's single window, mapping it only for a foreground activation.
fn activate(application: &gio::Application, show: bool) {
    let app = application.as_ptr().cast();
    let ui = include_str!("../assets/panel.ui");
    let css = include_str!("../assets/panel.css");
    unsafe {
        let existing = existing_window(app);
        if !existing.is_null() {
            if show {
                gtk_window_present(existing);
            }
            return;
        }
        let builder = gtk_builder_new_from_string(ui.as_ptr().cast(), ui.len() as isize);
        let object = |id: &CStr| gtk_builder_get_object(builder, id.as_ptr());
        let window = object(c"window");
        gtk_window_set_application(window, app);
        let window_object: glib::Object =
            from_glib_none(window.cast::<glib::gobject_ffi::GObject>());
        window_object.connect_local("close-request", false, move |_| {
            gtk_widget_set_visible(window, 0);
            Some(true.to_value())
        });
        let provider = gtk_css_provider_new();
        gtk_css_provider_load_from_data(provider, css.as_ptr().cast(), css.len() as isize);
        gtk_style_context_add_provider_for_display(gtk_widget_get_display(window), provider, 600);
        g_object_unref(provider);

        let state = Box::new(Panel {
            window,
            app,
            _tray: Tray::start(application),
            autostart: object(c"autostart"),
            autostart_status: object(c"autostart_status"),
            device_status: object(c"device_status"),
            status: object(c"status"),
            toggle: object(c"toggle"),
            spatial: None,
            timer: 0,
            ticks: 0,
            hid: None,
            led_requested: None,
            led_test: None,
            spatial_ready: false,
            spatial_for_kraken: false,
            selected_output: None,
            desktop: None,
            hid_status: object(c"hid_status"),
            mixer_status: object(c"mixer_status"),
            ranges: KNOBS.map(|name| Control {
                widget: object(name),
                handler: 0,
            }),
            agc: Control {
                widget: object(c"agc"),
                handler: 0,
            },
            output_mute: object(c"output_mute"),
            mic_mute: object(c"mic_mute"),
            channel_select: object(c"channel_select"),
            channel_test: object(c"channel_test"),
            stereo: g_object_ref(object(c"stereo")),
            surround: g_object_ref(object(c"surround")),
            route_checked: false,
            tone: None,
            microphone_eq: None,
            playback_eq: None,
            playback_curve: None,
            microphone_curve: None,
            eq_bands: std::array::from_fn(|index| {
                let name = CString::new(format!("eq_{index}")).unwrap();
                object(&name)
            }),
            eq_apply: object(c"eq_apply"),
            eq_off: object(c"eq_off"),
            eq_status: object(c"eq_status"),
        });
        let data: Object = Box::into_raw(state).cast();
        application.set_data("srazer-panel", data as usize);
        connect(object(c"refresh"), c"clicked", refresh, data);
        connect(object(c"toggle"), c"clicked", toggle, data);
        connect(object(c"theme"), c"toggled", theme, data);
        connect(window, c"destroy", destroy, data);
        let panel = &mut *data.cast::<Panel>();
        connect(panel.autostart, c"clicked", change_autostart, data);
        connect(object(c"hide_window"), c"clicked", hide_window, data);
        connect(object(c"quit"), c"clicked", quit, data);
        sync_autostart(panel);
        for range in &mut panel.ranges {
            range.handler = connect(range.widget, c"value-changed", change, data);
        }
        panel.agc.handler = connect(panel.agc.widget, c"toggled", change, data);
        connect(panel.output_mute, c"clicked", change, data);
        connect(panel.mic_mute, c"clicked", change, data);
        connect(panel.channel_test, c"clicked", change, data);
        connect(panel.eq_apply, c"clicked", apply_eq, data);
        connect(panel.eq_off, c"clicked", stop_eq, data);
        connect(object(c"eq_reset"), c"clicked", reset_eq, data);
        panel.timer = g_timeout_add(125, monitor, data);
        if show {
            gtk_window_present(window);
        }
        g_object_unref(builder);
        set_text(panel.status, IDLE);
        detect_button(panel);
        refresh(window, data);
    }
}

fn open_desktop(panel: &mut Panel) -> bool {
    if panel.desktop.as_mut().is_some_and(|child| matches!(child.try_wait(), Ok(None))) {
        return true;
    }
    panel.desktop = std::env::current_exe().ok().and_then(|executable| {
        let bin = executable.parent()?;
        let bundled = bin.join("libexec/srazer-ui");
        let frontend = if bundled.is_file() {
            bundled
        } else {
            bin.parent()?.join("libexec/srazer/srazer-ui")
        };
        std::process::Command::new(frontend).arg("--backend").arg(executable).spawn().ok()
    });
    panel.desktop.is_some()
}

fn control(data: Object, request: &str) -> Result<serde_json::Value, String> {
    let (verb, argument) = request.split_once(':').unwrap_or((request, ""));
    let panel = unsafe { &mut *data.cast::<Panel>() };
    if verb == "led-test" {
        match argument {
            "on" => {
                if panel.led_test.is_none() {
                    if panel.spatial.is_some() {
                        return Err("Desative o modo espacial antes do teste de LED.".into());
                    }
                    if !panel.hid.as_ref().is_some_and(|device| device.writable) {
                        return Err("O teste precisa de acesso de escrita ao HID do Kraken.".into());
                    }
                    panel.led_test = Some(LedTest::default());
                    panel.led_requested = None;
                    sync_led(panel);
                }
            }
            "off" => {
                if panel.led_test.take().is_some() {
                    if let Some(device) = &panel.hid {
                        // Discard button reports queued while stopping the diagnostic.
                        let _ = device.pending();
                    }
                    panel.led_requested = None;
                    sync_led(panel);
                }
            }
            "status" => {}
            _ => return Err("Use led-test:on, led-test:status ou led-test:off.".into()),
        }
        return Ok(serde_json::json!({
            "active": panel.led_test.is_some(),
            "presses": panel.led_test.as_ref().map(|test| test.presses),
            "ledOnRequested": panel.led_test.as_ref().map(|test| test.led_on),
        }));
    }
    if verb == "status" {
        let headset = audio::scan_for(panel.selected_output)?;
        let output = headset.output.as_ref();
        let microphone = headset.microphone.as_ref();
        let (sidetone, agc) = output.and_then(|node| node.card).map(mixer::alsa_controls)
            .unwrap_or_default();
        let balance = output.and_then(|node| {
            let [left, right] = node.channels.as_slice() else { return None };
            let peak = left.cbrt().max(right.cbrt());
            Some(if peak == 0.0 { 0.0 } else { ((right.cbrt() - left.cbrt()) * 100.0 / peak).round() })
        });
        let channels = headset.published.as_ref().or(output)
            .map(|node| node.channels.iter().copied().map(mixer::percent).collect::<Vec<_>>());
        return Ok(serde_json::json!({
            "device": headset.usb, "spatial": panel.spatial_ready,
            "spatialMode": panel.spatial.as_ref().map(|_| "thx"),
            "spatialStreams": headset.spatial_streams,
            "spatialDefault": headset.published.as_ref().is_some_and(|sink|
                Some(&sink.name) == headset.active_sink.as_ref()),
            "spatialError": if panel.spatial.is_none() {
                let status = unsafe { CStr::from_ptr(gtk_label_get_text(panel.status)) };
                status.to_str().ok().filter(|text| *text != IDLE)
            } else { None },
            "thxAvailable": audio::thx_profile_ready(),
            "krakenUltimate": headset.output_is_kraken,
            "playbackCurve": panel.playback_curve.unwrap_or_default(),
            "microphoneCurve": panel.microphone_curve.unwrap_or_default(),
            "outputs": headset.outputs.iter().map(|(id, description)| serde_json::json!({"id": id, "description": description})).collect::<Vec<_>>(),
            "headsetDefault": output.is_some_and(|sink| Some(&sink.name) == headset.active_sink.as_ref()),
            "output": output.map(|out| out.serial),
            "headsetName": output.map(|out| &out.display_name),
            "outputDescription": output.map(|out| &out.description),
            "starting": panel.spatial.is_some() && !panel.spatial_ready,
            "ledWritable": panel.hid.as_ref().is_some_and(|device| device.writable),
            "volume": output.map(mixer::master), "balance": balance,
            "outputMuted": output.and_then(|node| node.muted),
            "microphone": microphone.map(mixer::master),
            "micMuted": microphone.and_then(|node| node.muted), "sidetone": sidetone,
            "agc": agc, "channels": channels, "eq": headset.microphone_eq.is_some(),
            "playbackEq": if panel.spatial.is_some() { panel.playback_curve.is_some() }
                else { panel.playback_eq.is_some() },
            "playbackEqSink": headset.playback_equalizer.is_some(),
            "autostart": autostart::enabled().unwrap_or_default()
        }));
    }
    match verb {
        "spatial" => {
            match argument {
                "" => change_spatial(panel)?,
                "thx" => set_spatial(panel, true)?,
                "off" => set_spatial(panel, false)?,
                _ => return Err("Modo espacial inválido.".into()),
            }
            refresh(std::ptr::null_mut(), data);
        }
        "device" => {
            if panel.spatial.is_some() || panel.microphone_eq.is_some() || panel.playback_eq.is_some() {
                return Err("Desative os efeitos antes de escolher outro dispositivo.".into());
            }
            let serial = argument.parse().map_err(|_| "Identificador do dispositivo inválido.")?;
            let candidate = audio::scan_for(Some(serial))?;
            if candidate.output.is_none() { return Err("Saída estéreo indisponível.".into()); }
            panel.selected_output = Some(serial);
            refresh(std::ptr::null_mut(), data);
        }
        "autostart" => {
            autostart::enabled().and_then(|enabled| autostart::set_enabled(!enabled))
                .map_err(|error| error.to_string())?;
            sync_autostart(panel);
        }
        "eq-off" => stop_eq(std::ptr::null_mut(), data),
        "playback-eq-off" => {
            if panel.spatial.is_some() {
                let snapshot = audio::scan_for(panel.selected_output)?;
                let thx = snapshot.published.ok_or("Aguarde a saída THX ficar pronta.")?;
                mixer::playback_equalizer(&thx, [0; 10])?;
            }
            panel.playback_curve = None;
            panel.playback_eq = None;
        }
        "eq" | "playback-eq" => {
            let bands: Vec<i32> = argument.split(',').map(str::parse)
                .collect::<Result<_, _>>().map_err(|_| "Curva de EQ inválida.")?;
            let bands: [i32; 10] = bands.try_into().map_err(|_| "Informe dez bandas.")?;
            if bands.iter().any(|band| !(-12..=12).contains(band)) {
                return Err("Informe ganhos entre -12 e +12 dB.".into());
            }
            if verb == "playback-eq" {
                let snapshot = audio::scan_for(panel.selected_output)?;
                if panel.spatial.is_some() {
                    let thx = snapshot.published.ok_or("Aguarde a saída THX ficar pronta.")?;
                    mixer::playback_equalizer(&thx, bands)?;
                } else if let Some(eq) = snapshot.playback_equalizer.as_ref() {
                    mixer::playback_equalizer(eq, bands)?;
                } else if panel.playback_eq.is_some() {
                    return Err("Aguarde a saída de equalização ficar pronta.".into());
                } else {
                    let target = snapshot.output.ok_or("Selecione uma saída estéreo disponível.")?;
                    panel.playback_eq = Some(Spatial::start_playback_eq(target.serial, bands)?);
                }
                panel.playback_curve = Some(bands);
            } else {
                for (widget, gain) in panel.eq_bands.into_iter().zip(bands) {
                    unsafe { gtk_range_set_value(widget, f64::from(gain)) };
                }
                start_eq(panel, bands)?;
            }
        }
        "mute" | "mic-mute" | "agc" | "test" |
        "volume" | "balance" | "microphone" | "sidetone" | "channel" => {
            let headset = audio::scan_for(panel.selected_output)?;
            if matches!(verb, "test" | "channel") {
                let (index, _) = argument.split_once(',').unwrap_or((argument, ""));
                let index: u32 = index.parse().map_err(|_| "Canal inválido.")?;
                let total = if headset.published.is_some() { 8 } else { 2 };
                if index >= total { return Err("Canal indisponível neste modo.".into()); }
                unsafe { gtk_drop_down_set_selected(panel.channel_select, index) };
            }
            let control = match verb {
                "mute" => panel.output_mute,
                "mic-mute" => panel.mic_mute,
                "test" => panel.channel_test,
                "agc" => return mixer::auto_gain(
                    headset.output.as_ref().and_then(|node| node.card).ok_or("Kraken indisponível.")?,
                    match argument { "on" => true, "off" => false, _ => return Err("Use on ou off.".into()) }
                ).map(|()| serde_json::json!({"ok": true})),
                _ => {
                    let index = ["volume", "balance", "microphone", "sidetone", "channel"]
                       .iter().position(|name| *name == verb).unwrap();
                    let raw = argument.split_once(',').map_or(argument, |(_, value)| value);
                    let value: i32 = raw.parse().map_err(|_| "Valor inválido.")?;
                    let lower = if verb == "balance" { -100 } else { 0 };
                    if !(lower..=100).contains(&value) { return Err("Valor fora do intervalo.".into()); }
                    show_range(&panel.ranges[index], Some(f64::from(value)));
                    panel.ranges[index].widget
                }
            };
            apply_control(panel, control, &headset)?;
        }
        _ => return Err("Operação desconhecida.".into()),
    }
    Ok(serde_json::json!({"ok": true}))
}

/// Refreshes the mixer from real PipeWire and ALSA state.
extern "C" fn refresh(_: Object, data: Object) {
    let panel = unsafe { &mut *data.cast::<Panel>() };
    let snapshot = audio::scan_for(panel.selected_output);
    let (message, ready) = match &snapshot {
        Ok(headset) if headset.output.is_some() => (headset.output.as_ref().unwrap().display_name.clone(), true),
        Ok(headset) if !headset.outputs.is_empty() => ("Selecione um headset Razer em Dispositivos.".into(), false),
        Ok(_) => ("Nenhum headset Razer estéreo detectado.".into(), false),
        Err(error) => (error.clone(), false),
    };
    let headset = snapshot.as_ref().ok();
    let mut spatial_ready = false;
    if let Some(spatial) = panel.spatial.as_mut() {
        let published = headset.and_then(|headset| headset.published.as_ref());
        spatial_ready = published.is_some();
        let target_available =
            headset.is_some_and(|headset| headset.sinks.contains(&spatial.target));
        if !target_available
            || (spatial.started.elapsed().as_secs() >= 6 && published.is_none())
            || !matches!(spatial.child.try_wait(), Ok(None))
        {
            if let Err(error) = stop_spatial(panel) {
                set_text(panel.mixer_status, &error);
            }
            set_text(
                panel.status,
                "A saída binaural ficou indisponível. Verifique a conexão e tente novamente.",
            );
        } else if let (Some(_), Some(virtual_sink), false) =
            (headset, published, panel.route_checked)
        {
            match mixer::select(virtual_sink) {
                Ok(()) => {
                    panel.route_checked = true;
                    set_text(panel.status, "SRazer · THX 7.1 selecionada como saída padrão.");
                }
                Err(error) if spatial.started.elapsed().as_secs() >= 6 => {
                    let _ = stop_spatial(panel);
                    set_text(panel.status, &error);
                }
                Err(_) => {}
            }
        }
    }
    panel.spatial_ready = spatial_ready && panel.spatial.is_some() && panel.route_checked;
    sync_led(panel);
    set_text(panel.device_status, &message);
    unsafe {
        let running = panel.spatial.is_some();
        gtk_widget_set_sensitive(panel.toggle, c_int::from(ready || running));
        gtk_button_set_label(
            panel.toggle,
            if running {
                c"Desativar THX 7.1"
            } else {
                c"Ativar THX 7.1"
            }
            .as_ptr(),
        );
    }
    sync_controls(panel, headset);
    if panel.playback_eq.as_mut().is_some_and(|graph| {
        !headset.is_some_and(|snapshot| snapshot.sinks.contains(&graph.target))
            || !matches!(graph.child.try_wait(), Ok(None))
    }) {
        panel.playback_eq = None;
    }
    sync_eq(panel, headset);
}

/// Updates an adjustment while its own change handler is blocked.
fn show_range(control: &Control, value: Option<f64>) {
    unsafe {
        gtk_widget_set_sensitive(control.widget, c_int::from(value.is_some()));
        g_signal_handler_block(control.widget, control.handler);
        gtk_range_set_value(control.widget, value.unwrap_or(0.0));
        g_signal_handler_unblock(control.widget, control.handler);
    }
}

/// Renders endpoint state and exposes the channel layout for the current mode.
fn sync_controls(panel: &Panel, headset: Option<&Headset>) {
    let output = headset.and_then(|headset| headset.output.as_ref());
    let mic = headset.and_then(|headset| headset.microphone.as_ref());
    let virtual_sink = headset.and_then(|headset| headset.published.as_ref());
    let channels = virtual_sink.or(output);
    let (sidetone, agc) = output
        .and_then(|node| node.card)
        .map(mixer::alsa_controls)
        .unwrap_or_default();
    let balance = output.and_then(|node| {
        let [left, right] = node.channels.as_slice() else {
            return None;
        };
        let peak = left.max(*right);
        Some(if peak > 0.0 {
            ((right.cbrt() - left.cbrt()) / peak.cbrt() * 100.0).round()
        } else {
            0.0
        })
    });
    let selected = unsafe {
        let model = if virtual_sink.is_some() {
            panel.surround
        } else {
            panel.stereo
        };
        if gtk_drop_down_get_model(panel.channel_select) != model {
            gtk_drop_down_set_model(panel.channel_select, model);
        }
        gtk_drop_down_get_selected(panel.channel_select) as usize
    };
    show_range(
        &panel.ranges[0],
        output
            .filter(|node| !node.channels.is_empty())
            .map(mixer::master),
    );
    show_range(&panel.ranges[1], balance);
    show_range(
        &panel.ranges[2],
        mic.filter(|node| !node.channels.is_empty())
            .map(mixer::master),
    );
    show_range(&panel.ranges[3], sidetone);
    show_range(
        &panel.ranges[4],
        channels
            .and_then(|node| node.channels.get(selected))
            .copied()
            .map(mixer::percent),
    );
    for (button, endpoint) in [(panel.output_mute, output), (panel.mic_mute, mic)] {
        let muted = endpoint.and_then(|node| node.muted);
        unsafe {
            gtk_widget_set_sensitive(button, c_int::from(muted.is_some()));
            gtk_button_set_label(
                button,
                if muted == Some(true) {
                    c"Reativar"
                } else {
                    c"Silenciar"
                }
                .as_ptr(),
            );
        }
    }
    unsafe {
        gtk_widget_set_sensitive(panel.channel_test, c_int::from(channels.is_some()));
        gtk_widget_set_sensitive(panel.agc.widget, c_int::from(agc.is_some()));
        g_signal_handler_block(panel.agc.widget, panel.agc.handler);
        gtk_check_button_set_active(panel.agc.widget, c_int::from(agc.unwrap_or(false)));
        g_signal_handler_unblock(panel.agc.widget, panel.agc.handler);
    }
}

/// Applies a deliberate change to the current headset rather than a cached global PipeWire ID.
extern "C" fn change(widget: Object, data: Object) {
    let panel = unsafe { &mut *data.cast::<Panel>() };
    let result = audio::scan_for(panel.selected_output).and_then(|headset| apply_control(panel, widget, &headset));
    set_text(
        panel.mixer_status,
        result.as_ref().err().map(String::as_str).unwrap_or(""),
    );
}

/// Dispatches mixer changes and plays test tones only in response to a click.
fn apply_control(panel: &mut Panel, widget: Object, headset: &Headset) -> Result<(), String> {
    let unavailable = "Controle indisponível para este dispositivo.";
    let output = headset.output.as_ref();
    let mic = headset.microphone.as_ref();
    let card = output.and_then(|node| node.card);
    let selected = unsafe { gtk_drop_down_get_selected(panel.channel_select) as usize };
    if widget == panel.output_mute {
        return mixer::mute(output.ok_or(unavailable)?);
    }
    if widget == panel.mic_mute {
        return mixer::mute(mic.ok_or(unavailable)?);
    }
    if widget == panel.agc.widget {
        return mixer::auto_gain(card.ok_or(unavailable)?, unsafe {
            gtk_check_button_get_active(widget) != 0
        });
    }
    let (endpoint, count) = if let Some(endpoint) = &headset.published {
        (Some(endpoint), 8)
    } else {
        (output, 2)
    };
    if widget == panel.channel_test {
        stop_tone(panel);
        panel.tone = Some(mixer::test_channel(
            endpoint.ok_or(unavailable)?,
            selected,
            count,
        )?);
        return Ok(());
    }
    let value = unsafe { gtk_range_get_value(widget) };
    match panel.ranges.iter().position(|range| range.widget == widget) {
        Some(0) => mixer::volume(output.ok_or(unavailable)?, value.round() as u32),
        Some(1) => {
            let output = output.ok_or(unavailable)?;
            let peak = output
                .channels
                .iter()
                .copied()
                .fold(0.0, f64::max)
                .clamp(0.0, 1.0);
            let right = (1.0 + value.min(0.0) / 100.0).powi(3) * peak;
            let left = (1.0 - value.max(0.0) / 100.0).powi(3) * peak;
            mixer::channel_volumes(output, &[left, right])
        }
        Some(2) => mixer::volume(mic.ok_or(unavailable)?, value.round() as u32),
        Some(3) => mixer::sidetone(card.ok_or(unavailable)?, value.round() as u32),
        Some(4) => {
            let endpoint = endpoint.ok_or(unavailable)?;
            let mut volumes = endpoint.channels.clone();
            *volumes.get_mut(selected).ok_or(unavailable)? = (value / 100.0).powi(3);
            mixer::channel_volumes(endpoint, &volumes)
        }
        _ => Err(unavailable.into()),
    }
}

/// Uses the same spatial toggle for the panel and the physical Kraken button.
extern "C" fn toggle(_: Object, data: Object) {
    let panel = unsafe { &mut *data.cast::<Panel>() };
    if let Err(error) = change_spatial(panel) {
        set_text(panel.status, &error);
    }
    refresh(std::ptr::null_mut(), data);
}

fn change_spatial(panel: &mut Panel) -> Result<(), String> {
    set_spatial(panel, panel.spatial.is_none())
}

fn set_spatial(panel: &mut Panel, enabled: bool) -> Result<(), String> {
    if panel.led_test.is_some() {
        return Err("Encerre o teste de LED para alternar o modo espacial.".into());
    }
    if enabled && panel.spatial.is_some() {
        return Ok(());
    }
    let target = panel.spatial.as_ref().map(|graph| graph.target).or(panel.selected_output);
    let headset = audio::scan_for(target)?;
    let output = headset.output.as_ref().ok_or("Conecte ou selecione um headset Razer.")?;
    if !enabled {
        mixer::select(output)?;
        stop_spatial(panel)?;
        set_text(panel.status, IDLE);
        return Ok(());
    }
    panel.spatial = Some(Spatial::start_thx(output.serial, panel.playback_curve.unwrap_or_default())?);
    panel.selected_output = Some(output.serial);
    panel.spatial_for_kraken = headset.output_is_kraken;
    panel.route_checked = false;
    set_text(panel.status, "Criando a saída THX…");
    Ok(())
}

/// Stops the active test tone before changing destinations or closing the panel.
fn stop_tone(panel: &mut Panel) {
    if let Some(mut tone) = panel.tone.take() {
        let _ = tone.kill();
        let _ = tone.wait();
    }
}

/// Returns to the physical headset if the SRazer virtual sink still owns the route.
fn stop_spatial(panel: &mut Panel) -> Result<(), String> {
    stop_tone(panel);
    let restore = panel.spatial.as_ref().map_or(Ok(()), |graph| mixer::restore_headset(graph.target));
    panel.spatial = None;
    panel.spatial_ready = false;
    panel.spatial_for_kraken = false;
    sync_led(panel);
    restore
}

/// Opens the correct HID and tells the user when the session lacks permission.
fn sync_led(panel: &mut Panel) {
    let Some(device) = &panel.hid else { return };
    let enabled = panel.led_test.as_ref().map_or(panel.spatial_ready && panel.spatial_for_kraken, |test| test.led_on);
    if panel.led_requested.replace(enabled) == Some(enabled) {
        return;
    }
    let message = if !device.writable {
        "Botão THX vinculado · LED sem permissão de escrita HID.".into()
    } else {
        match device.set_led(enabled) {
            Ok(()) => "Botão THX vinculado · comando de LED enviado.".into(),
            Err(error) => format!("Botão THX vinculado · LED: {error}"),
        }
    };
    set_text(panel.hid_status, &message);
}

fn detect_button(panel: &mut Panel) {
    match hid::open() {
        Ok(file) => {
            panel.hid = Some(file);
            panel.led_requested = None;
            sync_led(panel);
        }
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            set_text(
                panel.hid_status,
                "Botão físico indisponível · sem permissão de leitura HID.",
            );
        }
        Err(_) => set_text(
            panel.hid_status,
            "Botão físico indisponível · conecte um Kraken Ultimate.",
        ),
    }
}

/// Polls the non-blocking HID and refreshes heavyweight audio state about once a second.
extern "C" fn monitor(data: Object) -> c_int {
    let panel = unsafe { &mut *data.cast::<Panel>() };
    let mut presses = 0;
    if let Some(file) = &mut panel.hid {
        match file.pending() {
            Ok(count) => presses = count,
            Err(_) => panel.hid = None,
        }
    }
    panel.ticks = (panel.ticks + 1) % 8;
    let refresh_audio = panel.ticks == 0;
    if refresh_audio {
        if panel.hid.is_none() {
            detect_button(panel);
        }
        if panel
            .tone
            .as_mut()
            .is_some_and(|tone| matches!(tone.try_wait(), Ok(Some(_))))
        {
            panel.tone = None;
        }
    }
    if let Some(test) = &mut panel.led_test {
        if test.record(presses).is_some() {
            sync_led(panel);
        }
        return 1;
    }
    if presses % 2 == 1
        && audio::scan_for(panel.selected_output).is_ok_and(|headset| headset.output_is_kraken)
    {
        toggle(std::ptr::null_mut(), data);
    } else if refresh_audio
        && (panel.spatial.is_some()
            || panel.microphone_eq.is_some()
            || unsafe { gtk_widget_get_visible(panel.window) != 0 })
    {
        refresh(std::ptr::null_mut(), data);
    }
    1
}

/// Applies the displayed gain curve to a virtual microphone backed only by the Kraken.
extern "C" fn apply_eq(_: Object, data: Object) {
    let panel = unsafe { &mut *data.cast::<Panel>() };
    let gains = panel
        .eq_bands
        .map(|band| unsafe { gtk_range_get_value(band).round() as i32 });
    if let Err(error) = start_eq(panel, gains) {
        set_text(panel.eq_status, &error);
    }
}

fn start_eq(panel: &mut Panel, gains: [i32; 10]) -> Result<(), String> {
    let headset = audio::scan_for(panel.selected_output)?;
    let microphone = headset.microphone.as_ref().ok_or("Microfone do dispositivo indisponível.")?;
    if let Some(effect) = panel.microphone_eq.as_ref() {
        if effect.target != microphone.serial {
            return Err("O dispositivo do microfone mudou. Desative e reative o EQ.".into());
        }
        let source = headset.microphone_eq.as_ref().ok_or("Aguarde a entrada de equalização ficar pronta.")?;
        mixer::microphone_equalizer(source, gains)?;
    } else {
        panel.microphone_eq = Some(Spatial::start_microphone_eq(microphone.serial, gains)?);
        set_text(panel.eq_status, "Preparando a entrada virtual…");
    }
    panel.microphone_curve = Some(gains);
    Ok(())
}

/// Removes the virtual EQ source without changing the primary audio input.
extern "C" fn stop_eq(_: Object, data: Object) {
    let panel = unsafe { &mut *data.cast::<Panel>() };
    panel.microphone_eq = None;
    set_text(
        panel.eq_status,
        "Ative o EQ para criar uma entrada de microfone separada.",
    );
    unsafe { gtk_widget_set_sensitive(panel.eq_off, 0) };
}

/// Resets the edited curve to unity. The user applies it explicitly.
extern "C" fn reset_eq(_: Object, data: Object) {
    let panel = unsafe { &*data.cast::<Panel>() };
    for band in panel.eq_bands {
        unsafe { gtk_range_set_value(band, 0.0) };
    }
    set_text(
        panel.eq_status,
        "Curva zerada. Clique em Aplicar EQ para usar os novos valores.",
    );
}

/// Monitors publication and exits if the bound physical microphone disappears.
fn sync_eq(panel: &mut Panel, headset: Option<&Headset>) {
    if let Some(effect) = panel.microphone_eq.as_mut() {
        let published = headset.is_some_and(|headset| headset.microphone_eq.is_some());
        let still_present = headset
            .and_then(|headset| headset.microphone.as_ref())
            .is_some_and(|mic| mic.serial == effect.target);
        if !still_present
            || (!published && effect.started.elapsed().as_secs() >= 6)
            || !matches!(effect.child.try_wait(), Ok(None))
        {
            panel.microphone_eq = None;
            set_text(panel.eq_status, "A entrada de EQ ficou indisponível.");
        } else if published {
            set_text(
                panel.eq_status,
                "Entrada pronta. Selecione SRazer · Microfone EQ no aplicativo de voz.",
            );
        }
    }
    unsafe {
        gtk_widget_set_sensitive(
            panel.eq_apply,
            c_int::from(headset.is_some_and(|h| h.microphone.is_some())),
        );
        gtk_widget_set_sensitive(panel.eq_off, c_int::from(panel.microphone_eq.is_some()));
    }
}

/// Labels the toggle with the action available for the persisted state.
fn sync_autostart(panel: &Panel) {
    let enabled = autostart::enabled();
    let label = if matches!(enabled, Ok(true)) {
        c"Iniciar com o sistema · Ativado"
    } else {
        c"Iniciar com o sistema · Desativado"
    };
    unsafe { gtk_button_set_label(panel.autostart, label.as_ptr()) };
    let message = enabled
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    set_text(panel.autostart_status, &message);
    unsafe { gtk_widget_set_visible(panel.autostart_status, c_int::from(!message.is_empty())) };
}

/// Persists the startup preference only after a deliberate click.
extern "C" fn change_autostart(_: Object, data: Object) {
    let panel = unsafe { &*data.cast::<Panel>() };
    let result = autostart::enabled().and_then(|enabled| autostart::set_enabled(!enabled));
    sync_autostart(panel);
    if let Err(error) = result {
        set_text(panel.autostart_status, &error.to_string());
        unsafe { gtk_widget_set_visible(panel.autostart_status, 1) };
    }
}

/// Hides the panel while the daemon and its tray icon keep running.
extern "C" fn hide_window(_: Object, data: Object) {
    let panel = unsafe { &*data.cast::<Panel>() };
    unsafe { gtk_window_close(panel.window) };
}

/// Exits the background application from the visible panel.
extern "C" fn quit(_: Object, data: Object) {
    let panel = unsafe { &*data.cast::<Panel>() };
    unsafe { g_application_quit(panel.app) };
}

/// Applies the light palette whenever the theme button is active.
extern "C" fn theme(button: Object, data: Object) {
    let panel = unsafe { &*data.cast::<Panel>() };
    unsafe {
        if gtk_toggle_button_get_active(button) != 0 {
            gtk_widget_add_css_class(panel.window, c"light".as_ptr());
        } else {
            gtk_widget_remove_css_class(panel.window, c"light".as_ptr());
        }
    }
}

/// Releases the timer and active audio client when the native window is destroyed.
extern "C" fn destroy(_: Object, data: Object) {
    let mut panel = unsafe { Box::from_raw(data.cast::<Panel>()) };
    if let Some(mut desktop) = panel.desktop.take() {
        let _ = desktop.kill();
        let _ = desktop.wait();
    }
    unsafe {
        g_source_remove(panel.timer);
        let application: gio::Application = from_glib_none(panel.app.cast::<gio::ffi::GApplication>());
        application.steal_data::<usize>("srazer-panel");
        g_object_unref(panel.stereo);
        g_object_unref(panel.surround);
    }
    panel.led_test = None;
    if let Err(error) = stop_spatial(&mut panel) {
        eprintln!("{error}");
    }
}

/// Sets plain text without GTK markup.
fn set_text(label: Object, text: &str) {
    if let Ok(text) = CString::new(text) {
        unsafe { gtk_label_set_text(label, text.as_ptr()) };
    }
}

#[cfg(test)]
mod led_test_checks {
    use super::LedTest;

    #[test]
    fn tracks_each_press_without_replacing_the_audio_graph() {
        let mut test = LedTest::default();
        assert_eq!(test.record(0), None);
        assert_eq!(test.record(1), Some(true));
        assert_eq!(test.record(2), None);
        assert_eq!(test.record(1), Some(false));
        assert_eq!(test.presses, 4);
    }
}
