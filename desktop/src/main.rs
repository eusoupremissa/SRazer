mod scene;
mod i18n;
mod equalizer;

use equalizer::Equalizer;

use i18n::{Language, Locale, LANGUAGES};

use gpui::{App, Application, Bounds, Context, Div, Hsla, MouseButton, Window, WindowBounds,
    WindowOptions, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, rgb, size};
use serde_json::Value;
use std::{path::PathBuf, process::Command, time::Duration};

const TOOLS: [&str; 6] = ["Espacial", "Reprodução", "Canais", "Microfone", "Equalizador", "Dispositivos"];
const CHANNELS: [&str; 8] = ["Frontal E", "Frontal D", "Central", "Subwoofer",
    "Traseiro E", "Traseiro D", "Lateral E", "Lateral D"];
const BANDS: [&str; 10] = ["31 Hz", "63 Hz", "125 Hz", "250 Hz", "500 Hz",
    "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz"];

#[derive(Clone, Copy)]
struct Colors {
    top: Hsla, bottom: Hsla, ink: Hsla, muted: Hsla, selected: Hsla, inverse: Hsla,
    surface: Hsla, accent: Hsla,
}

impl Colors {
    fn for_theme(dark: bool) -> Self {
        let palette = if dark {
            [0x10181e, 0x17232b, 0xeff5f4, 0xa9b7bd, 0xffb45f, 0x182129, 0x1d2a32, 0xffbb73]
        } else {
            [0xe6ebeb, 0xf0f3f2, 0x17242b, 0x43565d, 0x79421d, 0xffffff, 0xf6f8f7, 0x984f18]
        };
        let [top, bottom, ink, muted, selected, inverse, surface, accent] =
            palette.map(|color| rgb(color).into());
        Self { top, bottom, ink, muted, selected, inverse, surface, accent }
    }
}

struct Studio {
    backend: Option<PathBuf>,
    snapshot: Value,
    problem: String,
    busy: bool,
    dark: bool,
    locale: Locale,
    language_menu: bool,
    language_error: Option<String>,
    language_focus: gpui::FocusHandle,
    language_options: Vec<gpui::FocusHandle>,
    page: usize,
    channel: usize,
    band: usize,
    eq_dragging: bool,
    eq_focus: gpui::FocusHandle,
    startup_focus: gpui::FocusHandle,
    eq_microphone: bool,
    equalizer: Equalizer,
    channel_focus: Vec<gpui::FocusHandle>,
}

impl Studio {
    fn new(backend: Option<PathBuf>, dark: bool, cx: &mut Context<Self>) -> Self {
        let runtime = cx.background_executor().clone();
        if let Some(path) = backend.clone() {
            cx.spawn(async move |entity, cx| {
                loop {
                    let path = path.clone();
                    let snapshot = runtime.spawn(async move { request(&path, "status") }).await;
                    if entity.update(cx, |studio, cx| {
                        match snapshot {
                            Ok(value) => studio.update_snapshot(value),
                            Err(error) => studio.problem = error,
                        }
                        cx.notify();
                    }).is_err() { break; }
                    runtime.timer(Duration::from_millis(1100)).await;
                }
            }).detach();
        }
        let snapshot = if backend.is_none() {
            serde_json::json!({"output":1,"outputDescription":"Headset estéreo","thxAvailable":true,"spatial":false,"volume":64,
                "balance":0,"microphone":70,"sidetone":26,"channels":[64,64],"outputs":[{"id":1,"description":"Headset estéreo"}]})
        } else { Value::Null };
        Self { backend, snapshot, problem: String::new(), busy: false,
            dark, locale: Locale::new(), language_menu: false, language_error: None,
            language_focus: cx.focus_handle(), language_options: (0..10).map(|_| cx.focus_handle()).collect(),
            page: 0, channel: 0, band: 0, eq_dragging: false, eq_focus: cx.focus_handle(), startup_focus: cx.focus_handle(), eq_microphone: false, equalizer: Equalizer::default(),
            channel_focus: (0..CHANNELS.len()).map(|_| cx.focus_handle()).collect() }
    }

    fn send(&mut self, verb: impl Into<String>, cx: &mut Context<Self>) {
        let Some(backend) = self.backend.clone() else { return; };
        if self.busy { return; }
        let verb = verb.into();
        self.busy = true;
        self.problem.clear();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            request(&backend, &verb)?;
            request(&backend, "status")
        });
        cx.spawn(async move |entity, cx| {
            let result = task.await;
            let _ = entity.update(cx, |studio, cx| {
                studio.busy = false;
                match result {
                    Ok(status) => studio.update_snapshot(status),
                    Err(error) => studio.problem = error,
                }
                cx.notify();
            });
        }).detach();
    }

    /// Restores each EQ buffer on first connection without overwriting unsent edits.
    fn update_snapshot(&mut self, status: Value) {
        self.equalizer.restore(&status);
        self.snapshot = status;
    }

    /// Reads only the curve belonging to the visible signal path.
    fn gains(&self) -> [i32; 10] { self.equalizer.curve(self.eq_microphone) }

    fn number(&self, name: &str) -> Option<i32> {
        self.snapshot[name].as_f64().map(|value| value.round() as i32)
    }

    fn flag(&self, name: &str) -> bool { self.snapshot[name].as_bool() == Some(true) }

    fn label(&self, text: impl Into<gpui::SharedString>, color: Colors) -> Div {
        let text = text.into();
        div().text_size(px(13.)).text_color(color.muted)
            .child(gpui::SharedString::from(self.text(text.as_ref()).to_owned()))
    }

    fn action(&self, id: &'static str, text: impl Into<gpui::SharedString>, active: bool,
        color: Colors, run: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>) -> impl IntoElement {
        let text = text.into();
        div().id(id).cursor_pointer().px(px(8.)).py(px(6.))
            .border_1().border_color(color.muted.opacity(0.72)).text_size(px(13.))
            .when(active, |this| this.bg(color.selected).text_color(color.inverse))
            .when(!active, |this| this.hover(|style| style.bg(color.ink.opacity(0.11))))
            .child(gpui::SharedString::from(self.text(text.as_ref()).to_owned())).on_click(cx.listener(move |studio, _, _, cx| run(studio, cx)))
    }

    fn setting(&self, id: &'static str, label: &'static str, value: Option<i32>, min: i32, max: i32,
        unit: &'static str, color: Colors, apply: impl Fn(&mut Self, i32, &mut Context<Self>) + Copy + 'static,
        cx: &mut Context<Self>) -> impl IntoElement {
        let ratio = value.map_or(0., |number| (number.clamp(min, max) - min) as f32 / (max - min) as f32);
        let minus = format!("{id}-down");
        let plus = format!("{id}-up");
        let track = std::rc::Rc::new(std::cell::Cell::new(None::<Bounds<gpui::Pixels>>));
        let track_for_paint = track.clone();
        div().flex().flex_col().gap(px(6.))
            .child(self.label(label, color))
            .child(div().flex().items_center().justify_between().gap(px(6.))
                .child(div().id(gpui::SharedString::from(minus)).cursor_pointer().child("−")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        if let Some(value) = value { apply(studio, (value - 1).max(min), cx); }
                    })))
                .child(div().text_size(px(13.)).child(value.map_or("—".into(), |value| format!("{value}{unit}"))))
                .child(div().id(gpui::SharedString::from(plus)).cursor_pointer().child("+")
                    .on_click(cx.listener(move |studio, _, _, cx| {
                        if let Some(value) = value { apply(studio, (value + 1).min(max), cx); }
                    }))))
            .child(div().id(gpui::SharedString::from(format!("{id}-track"))).relative().w_full().h(px(12.)).cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |studio, event: &gpui::MouseDownEvent, _, cx| {
                    if value.is_none() { return; }
                    if let Some(bounds) = track.get() {
                        let distance: f32 = (event.position.x - bounds.left()).into();
                        let width: f32 = bounds.size.width.into();
                        if width > 0.0 {
                            let selected = min + (distance.clamp(0., width) / width * (max - min) as f32).round() as i32;
                            apply(studio, selected, cx);
                        }
                    }
                })).child(
                canvas(move |bounds, _, _| track_for_paint.set(Some(bounds)), move |bounds, _, window, _| {
                    let y = bounds.center().y;
                    let line = gpui::Bounds { origin: gpui::point(bounds.left(), y), size: gpui::size(bounds.size.width, px(1.)) };
                    window.paint_quad(gpui::fill(line, color.muted.opacity(0.72)));
                    if value.is_some() {
                        let thumb = gpui::Bounds { origin: gpui::point(bounds.left() + (bounds.size.width - px(24.)) * ratio, y - px(2.)),
                            size: gpui::size(px(24.), px(5.)) };
                        window.paint_quad(gpui::fill(thumb, color.ink));
                    }
                }).size_full()))
    }

    /// Translates presentation text without changing device commands or identifiers.
    fn text<'a>(&self, source: &'a str) -> &'a str { self.locale.language().text(source) }

    /// Opens the language choices with keyboard focus, or returns to the trigger.
    fn toggle_languages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.language_menu = !self.language_menu;
        window.focus(if self.language_menu { &self.language_options[0] } else { &self.language_focus });
        cx.notify();
    }

    /// Persists the user's choice and redraws without sending anything to the daemon.
    fn select_language(&mut self, selected: Option<Language>, window: &mut Window, cx: &mut Context<Self>) {
        match self.locale.select(selected, self.backend.is_some()) {
            Ok(()) => {
                self.language_menu = false;
                self.language_error = None;
                window.focus(&self.language_focus);
            }
            Err(error) => self.language_error = Some(format!("{} {error}", self.text("Não foi possível salvar o idioma."))),
        }
        cx.notify();
    }

    /// Keeps language selection discoverable in every tab.
    fn language_button(&self, color: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        div().id("language").track_focus(&self.language_focus).tab_index(0)
            .cursor_pointer().px(px(8.)).py(px(6.)).border_1().border_color(color.muted)
            .text_size(px(14.)).focus(|el| el.border_color(color.accent))
            .hover(|el| el.bg(color.ink.opacity(0.08)))
            .child(format!("{}: {}", self.text("Idioma"), self.locale.language().name))
            .on_click(cx.listener(|s, _, window, cx| s.toggle_languages(window, cx)))
            .on_key_down(cx.listener(|s, event: &gpui::KeyDownEvent, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    s.toggle_languages(window, cx);
                }
            }))
    }

    /// Offers automatic detection and all languages in their own names.
    fn language_picker(&self, color: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex().flex_wrap().gap(px(6.)).px(px(28.)).py(px(10.))
            .border_b_1().border_color(color.muted.opacity(0.35))
            .children(std::iter::once(None).chain(LANGUAGES.into_iter().map(Some))
                .enumerate().map(|(index, language)| {
                    let label = language.map_or(self.text("Automático"), |language| language.name);
                    div().id(("language-option", index)).track_focus(&self.language_options[index]).tab_index(0)
                        .cursor_pointer().px(px(10.)).py(px(6.)).border_1().border_color(color.muted)
                        .text_size(px(14.)).focus(|el| el.border_color(color.accent))
                        .when(self.locale.selected == language, |el| el.bg(color.selected).text_color(color.inverse))
                        .hover(|el| el.bg(color.ink.opacity(0.11)))
                        .child(label)
                        .on_click(cx.listener(move |s, _, window, cx| s.select_language(language, window, cx)))
                        .on_key_down(cx.listener(move |s, event: &gpui::KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "enter" | "space" => s.select_language(language, window, cx),
                                "escape" => s.toggle_languages(window, cx),
                                "right" | "down" => window.focus(&s.language_options[(index + 1) % s.language_options.len()]),
                                "left" | "up" => window.focus(&s.language_options[(index + s.language_options.len() - 1) % s.language_options.len()]),
                                _ => {}
                            }
                        }))
                }))
    }

    fn startup_control(&self, color: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.flag("autostart");
        let ready = self.snapshot["autostart"].is_boolean() && !self.busy;
        div().id("autostart").track_focus(&self.startup_focus).tab_index(0)
            .flex().w_full().items_center().justify_between()
            .gap(px(10.)).p(px(11.)).border_1().border_color(color.muted.opacity(0.55))
            .when(ready, |element| element.cursor_pointer().hover(|style| style.bg(color.ink.opacity(0.08))))
            .child(div().min_w_0().flex().flex_col().gap(px(5.))
                .child(div().text_size(px(15.)).child(self.text("Iniciar com o sistema")))
                .child(self.label("Daemon na bandeja ao entrar na sessão", color)))
            .child(div().flex_shrink_0().flex().flex_col().gap(px(5.)).items_end()
                .child(div().flex().items_center().w(px(42.)).h(px(20.)).px(px(3.))
                    .border_1().border_color(if active { color.accent } else { color.muted })
                    .when(active, |element| element.justify_end().bg(color.accent.opacity(0.18)))
                    .child(div().size(px(12.)).bg(if active { color.accent } else { color.muted })))
                .child(self.label(if active { "Ativado" } else { "Desativado" }, color)))
            .focus(|element| element.border_color(color.accent))
            .on_click(cx.listener(move |studio, _, window, cx| {
                window.focus(&studio.startup_focus);
                if ready { studio.send("autostart", cx); }
            }))
            .on_key_down(cx.listener(move |studio, event: &gpui::KeyDownEvent, _, cx| {
                if ready && matches!(event.keystroke.key.as_str(), "space" | "enter") {
                    studio.send("autostart", cx);
                }
            }))
    }

    fn equalizer(&self, color: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = std::rc::Rc::new(std::cell::Cell::new(None::<Bounds<gpui::Pixels>>));
        let record = bounds.clone();
        let mouse_down = bounds.clone();
        let mouse_move = bounds.clone();
        let gains = self.gains();
        let presets = equalizer::presets(self.flag("krakenUltimate"), self.eq_microphone);
        let active_band = self.band;
        let microphone = self.eq_microphone;
        let enabled = self.flag(if microphone { "eq" } else { "playbackEq" });
        div().id("eq-controls").flex().flex_col().flex_1().min_w_0().overflow_y_scroll()
            .p(px(20.)).gap(px(13.)).border_1().border_color(color.muted.opacity(0.35)).bg(color.surface)
            .child(div().flex().items_center().justify_between().gap(px(8.))
                .child(div().text_size(px(21.)).child(self.text("Equalizador")))
                .child(div().flex().gap(px(6.))
                    .child(self.action("eq-playback", "Reprodução", !microphone, color,
                        |s, cx| { s.eq_microphone = false; cx.notify(); }, cx))
                    .child(self.action("eq-mic", "Microfone", microphone, color,
                        |s, cx| { s.eq_microphone = true; cx.notify(); }, cx))))
            .when(self.flag("krakenUltimate") && !microphone, |el| el.child(self.label("Jogo, Filme e Música do Synapse · Kraken Ultimate", color)))
            .child(div().flex().flex_wrap().gap(px(6.)).children(
                presets.into_iter().enumerate().map(|(index, (label, curve))|
                    self.action(["flat", "game", "movie", "music", "voice"][index], label,
                        gains == curve, color,
                        move |s, cx| {
                            if s.busy { return; }
                            s.equalizer.edit(s.eq_microphone, curve);
                            if !s.eq_microphone {
                                s.apply_eq(cx);
                            }
                            cx.notify();
                        }, cx).into_any_element())))
            .child(div().flex().items_center().justify_between()
                .child(self.label(format!("{}  {:+} dB", BANDS[self.band], self.gains()[self.band]), color))
                .when(!presets.iter().any(|(_, curve)| *curve == gains), |el| el.child(self.label("Personalizado", color))))
            .child(div().flex().min_h(px(195.)).flex_1().gap(px(6.))
                .child(div().id("eq-graph").relative().flex_1().cursor_pointer()
                    .track_focus(&self.eq_focus).tab_index(0)
                    .focus(|el| el.border_color(color.accent))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |s, event: &gpui::MouseDownEvent, window, cx| {
                        window.focus(&s.eq_focus);
                        if let Some(bounds) = mouse_down.get() {
                            s.band = eq_band(event.position.x, bounds);
                            s.eq_dragging = true;
                            s.set_eq_gain(eq_gain(event.position.y, bounds), cx);
                        }
                    }))
                    .on_mouse_move(cx.listener(move |s, event: &gpui::MouseMoveEvent, _, cx| {
                        if s.eq_dragging && let Some(bounds) = mouse_move.get() {
                            s.set_eq_gain(eq_gain(event.position.y, bounds), cx);
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| s.eq_dragging = false))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| s.eq_dragging = false))
                    .on_key_down(cx.listener(|s, event: &gpui::KeyDownEvent, _, cx| {
                        match event.keystroke.key.as_str() {
                            "left" => s.band = s.band.saturating_sub(1),
                            "right" => s.band = (s.band + 1).min(9),
                            "up" => s.set_eq_gain(s.gains()[s.band] + 1, cx),
                            "down" => s.set_eq_gain(s.gains()[s.band] - 1, cx),
                            "home" => s.set_eq_gain(0, cx),
                            _ => return,
                        }
                        cx.notify();
                    }))
                    .child(canvas(move |bounds, _, _| record.set(Some(bounds)),
                        move |bounds, _, window, _| scene::draw_eq(window, bounds, &gains, active_band, color.muted, color.accent)).size_full()))
                .child(div().flex().flex_col().justify_between().w(px(44.)).py(px(1.))
                    .children(["+12 dB", "+6 dB", "0 dB", "−6 dB", "−12 dB"].map(|label| self.label(label, color)))))
            .child(div().flex().pr(px(50.)).children(BANDS.map(|band|
                div().flex_1().min_w_0().text_center().text_size(px(11.)).text_color(color.muted).child(band))))
            .child(div().flex().flex_wrap().gap(px(6.))
                .child(self.action("apply-eq", "Aplicar curva", enabled, color, |s, cx| s.apply_eq(cx), cx))
                .when(enabled, |el| el.child(self.action("disable-eq", "Desativar EQ", false, color,
                    move |s, cx| s.send(if microphone { "eq-off" } else { "playback-eq-off" }, cx), cx))))
            .child(self.label(if microphone { "Selecione SRazer · Microfone EQ no aplicativo."
                } else if self.snapshot["spatialMode"] == "thx" { "A curva é aplicada à saída SRazer · THX 7.1." }
                else { "Para ouvir a curva em Estéreo, selecione SRazer · Reprodução EQ no mixer." }, color))
            .when(!self.problem.is_empty(), |el| el.child(self.label(self.problem.clone(), color)))
    }

    fn apply_eq(&mut self, cx: &mut Context<Self>) {
        let bands = self.gains().map(|value| value.to_string()).join(",");
        let command = if self.eq_microphone { "eq" } else { "playback-eq" };
        self.send(format!("{command}:{bands}"), cx);
    }

    fn set_eq_gain(&mut self, gain: i32, cx: &mut Context<Self>) {
        let mut curve = self.gains();
        curve[self.band] = gain.clamp(-12, 12);
        self.equalizer.edit(self.eq_microphone, curve);
        cx.notify();
    }

    fn virtual_outputs(&self, color: Colors) -> impl IntoElement {
        let thx = self.snapshot["spatialMode"] == "thx";
        let streams = self.number("spatialStreams").unwrap_or(0);
        div().flex().flex_col().gap(px(8.)).pt(px(10.)).border_t_1()
            .border_color(color.muted.opacity(0.4))
            .child(self.label("Saídas virtuais para aplicativos", color))
            .when(thx, |element| {
                let label = "SRazer · THX 7.1";
                let state = if self.flag("starting") {
                    self.text("Preparando").into()
                } else if streams == 0 {
                    self.text("Disponível · sem reprodução").into()
                } else if streams == 1 {
                    self.text("Em uso · 1 aplicativo").into()
                } else {
                    self.text("Em uso · aplicativos: {count}").replace("{count}", &streams.to_string())
                };
                element.child(div().flex().flex_col().gap(px(4.)).p(px(9.))
                    .border_1().border_color(color.accent.opacity(0.6))
                    .child(div().text_size(px(15.)).child(label)).child(self.label(state, color)))
            })
            .when(self.flag("playbackEqSink"), |element| {
                element.child(div().p(px(9.)).border_1().border_color(color.muted.opacity(0.45))
                    .child("SRazer · Reprodução EQ"))
            })
            .when(!thx && !self.flag("playbackEqSink"), |element| {
                element.child(self.label("Ative um modo espacial ou aplique uma curva de reprodução.", color))
            })
    }

    /// Selects a channel without playing sound or changing levels until the user requests it.
    fn channel_selector(&self, color: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.snapshot["channels"].as_array().map_or(2, |channels| channels.len()).clamp(2, 8);
        div().flex().flex_col().gap(px(18.)).p(px(24.)).w_full()
            .child(div().text_size(px(24.)).child(self.text("Teste de canais")))
            .child(self.label(if count == 8 { "THX 7.1: oito canais virtuais." }
                else { "Estéreo: canais esquerdo e direito. Ative o THX para testar 7.1." }, color))
            .child(div().flex().flex_wrap().gap(px(10.)).children(
                CHANNELS.iter().take(count).enumerate().map(|(index, label)| {
                    div().id(("select-channel", index)).track_focus(&self.channel_focus[index]).tab_index(0)
                        .min_w(px(140.)).flex_1().cursor_pointer().p(px(14.)).border_1().border_color(color.muted)
                        .when(self.channel.min(count - 1) == index, |el| el.bg(color.selected).text_color(color.inverse))
                        .focus(|el| el.border_color(color.accent))
                        .child(self.text(label))
                        .on_click(cx.listener(move |s, _, window, cx| {
                            s.channel = index; window.focus(&s.channel_focus[index]); cx.notify();
                        }))
                        .on_key_down(cx.listener(move |s, event: &gpui::KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "enter" | "space" => s.channel = index,
                                "right" | "down" => { s.channel = (index + 1) % count; window.focus(&s.channel_focus[s.channel]); }
                                "left" | "up" => { s.channel = (index + count - 1) % count; window.focus(&s.channel_focus[s.channel]); }
                                _ => return,
                            }
                            cx.notify();
                        }))
                })))
            .child(self.label("Selecione um canal e use Testar canal. O nível não altera a posição espacial.", color))
    }

    fn inspector(&self, color: Colors, cx: &mut Context<Self>) -> Div {
        let mut panel = div().flex().flex_col().gap(px(15.)).w_full()
            .child(self.label(["Modo espacial", "Reprodução", "Canais", "Microfone", "Equalizador", "Dispositivo"][self.page], color));
        let volume = |s: &mut Self, value, cx: &mut Context<Self>| s.send(format!("volume:{value}"), cx);
        let balance = |s: &mut Self, value, cx: &mut Context<Self>| s.send(format!("balance:{value}"), cx);
        match self.page {
            0 => {
                let mode = self.snapshot["spatialMode"].as_str().unwrap_or("off");
                let headset = self.snapshot["output"].is_u64();
                let ready = self.flag("thxAvailable") && headset;
                for (id, title, detail, active, selectable) in [
                    ("off", "Estéreo", "Reprodução direta", mode == "off" && self.flag("headsetDefault"), headset),
                    ("thx", "THX 7.1", if !headset { "Conecte ou selecione um headset Razer" } else if ready { "Perfil medido no motor OEM" } else { "Perfil OEM ausente ou inválido" }, mode == "thx", ready),
                ] {
                    let tile = div().id(id).flex().flex_col().gap(px(3.)).w_full()
                        .p(px(10.)).border_1().border_color(if active { color.accent } else { color.muted.opacity(0.45) })
                        .when(active, |el| el.bg(color.accent.opacity(0.13)))
                        .when(selectable, |el| el.cursor_pointer().hover(|style| style.bg(color.ink.opacity(0.08))))
                        .child(div().text_size(px(16.)).child(self.text(title)))
                        .child(self.label(detail, color))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if selectable && !active { s.send(format!("spatial:{id}"), cx); }
                        }));
                    panel = panel.child(tile);
                }
                if let Some(error) = self.snapshot["spatialError"].as_str() {
                    panel = panel.child(self.label(error.to_owned(), color));
                }
                if mode == "thx" && self.flag("starting") {
                    panel = panel.child(self.label("Criando a saída SRazer · THX 7.1…", color));
                } else if mode == "thx" {
                    let streams = self.number("spatialStreams").unwrap_or(0);
                    panel = if streams == 0 {
                        panel.child(self.label("Nenhum aplicativo tocando pelo THX.", color))
                            .child(self.label(if self.flag("spatialDefault") {
                                "SRazer · THX 7.1 é a saída padrão. Aplicativos com outra saída definida no mixer mantêm essa seleção."
                            } else {
                                "No mixer, selecione SRazer · THX 7.1 para o jogo ou player."
                            }, color))
                    } else {
                        panel.child(self.label(self.text("Aplicativos tocando pelo THX: {count}").replace("{count}", &streams.to_string()), color))
                    };
                }
            }
            1 => {
                panel = panel.child(self.setting("volume", "Volume", self.number("volume"), 0, 100, "%", color, volume, cx))
                    .child(self.setting("balance", "Balanço", self.number("balance"), -100, 100, "%", color, balance, cx))
                    .child(self.action("output-mute", if self.flag("outputMuted") { "Reativar saída" } else { "Silenciar saída" },
                        self.flag("outputMuted"), color, |s, cx| s.send("mute", cx), cx))
                    .child(self.virtual_outputs(color));
            }
            2 => {
                let count = self.snapshot["channels"].as_array().map_or(2, |a| a.len()).clamp(2, 8);
                let index = self.channel.min(count - 1);
                let level = self.snapshot["channels"][index].as_f64().map(|number| number.round() as i32);
                panel = panel.child(self.label(CHANNELS[index], color))
                    .child(self.setting("trim", "Nível", level, 0, 100, "%", color,
                        move |s, level, cx| s.send(format!("channel:{index},{level}"), cx), cx))
                    .child(self.action("test-channel", "Testar canal", false, color,
                        move |s, cx| s.send(format!("test:{index}"), cx), cx));
            }
            3 => {
                let agc = self.flag("agc");
                panel = panel
                    .child(self.setting("mic", "Ganho", self.number("microphone"), 0, 100, "%", color,
                        |s, value, cx| s.send(format!("microphone:{value}"), cx), cx))
                    .when(self.number("sidetone").is_some(), |panel| panel
                        .child(self.setting("monitor", "Retorno", self.number("sidetone"), 0, 100, "%", color,
                            |s, value, cx| s.send(format!("sidetone:{value}"), cx), cx)))
                    .child(self.action("mic-mute", if self.flag("micMuted") { "Reativar microfone" } else { "Silenciar microfone" },
                        self.flag("micMuted"), color, |s, cx| s.send("mic-mute", cx), cx))
                    .when(self.snapshot["agc"].as_bool().is_some(), |panel| panel
                        .child(self.action("agc", "Ganho automático", agc, color,
                            move |s, cx| s.send(if agc { "agc:off" } else { "agc:on" }, cx), cx)));
            }
            4 => {}
            _ => {
                panel = panel.child(self.label("Destino físico", color));
                let selected = self.snapshot["output"].as_u64();
                if let Some(outputs) = self.snapshot["outputs"].as_array() {
                    for endpoint in outputs {
                        let Some(serial) = endpoint["id"].as_u64() else { continue; };
                        let description = endpoint["description"].as_str().unwrap_or(self.text("Saída estéreo"));
                        let command = format!("device:{serial}");
                        panel = panel.child(div().id(("output-device", serial))
                            .border_1().border_color(color.muted.opacity(0.45)).p(px(10.))
                            .cursor_pointer().text_size(px(14.))
                            .when(selected == Some(serial), |el| el.bg(color.accent.opacity(0.13)))
                            .child(gpui::SharedString::from(description.to_owned()))
                            .on_click(cx.listener(move |s, _, _, cx| s.send(command.clone(), cx))));
                    }
                }
                if selected.is_none() { panel = panel.child(self.label("Nenhuma saída estéreo detectada.", color)); }
                panel = panel.child(self.virtual_outputs(color))
                    .child(self.label(if self.flag("ledWritable") { "Kraken Ultimate · botão e LED disponíveis" }
                        else { "Botão e LED do Kraken indisponíveis" }, color))
                    .child(self.startup_control(color, cx));
            }

        }
        panel.when(!self.problem.is_empty(), |el| el.child(self.label(self.problem.clone(), color)))
    }
}

impl Render for Studio {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::for_theme(self.dark);
        let device = self.snapshot["headsetName"].as_str()
            .or_else(|| self.snapshot["outputDescription"].as_str())
            .unwrap_or(self.text(if self.snapshot["outputs"].as_array().is_some_and(|outputs| !outputs.is_empty()) {
                "Selecione um headset em Dispositivos"
            } else {
                "Nenhum headset Razer detectado"
            }));
        let device = if self.backend.is_none() { self.text(device) } else { device };
        let navigation = div().relative().flex().flex_wrap().items_center().gap(px(4.)).px(px(28.)).min_h(px(52.)).flex_shrink_0()
            .border_b_1().border_color(colors.muted.opacity(0.35))
            .children(TOOLS.into_iter().enumerate().map(|(index, label)| {
                div().id(("tool", index)).cursor_pointer().flex().items_center().gap(px(7.))
                    .h(px(38.)).px(px(10.)).text_size(px(14.))
                    .when(self.page == index, |element| element.bg(colors.accent.opacity(0.15)).text_color(colors.accent))
                    .when(self.page != index, |element| element.hover(|style| style.bg(colors.ink.opacity(0.08))))
                    .child(icon(4 + index, if self.page == index { colors.accent } else { colors.muted }))
                    .child(self.text(label))
                    .on_click(cx.listener(move |s, _, _, cx| { s.page = index; cx.notify(); }))
            }));
        let stage = div().relative().flex().flex_col().flex_1().min_w_0().items_center().justify_center()
            .border_1().border_color(colors.muted.opacity(0.22)).bg(colors.surface)
            .when(self.page == 2, |el| el.child(self.channel_selector(colors, cx)))
            .when(self.page != 2, |el| el.child(div().p(px(20.)).text_center().text_size(px(31.))
                .child(gpui::SharedString::from(device.to_owned()))));
        let inspector = div().id("inspector").overflow_y_scroll().w(px(302.)).flex_shrink_0().p(px(16.))
            .bg(colors.surface).border_1().border_color(colors.muted.opacity(0.22))
            .child(self.inspector(colors, cx));
        div().size_full().relative().flex().flex_col().text_color(colors.ink).bg(linear_gradient(
            180., linear_color_stop(colors.top, 0.), linear_color_stop(colors.bottom, 1.)))
            .child(div().relative().flex().items_center().justify_between().px(px(28.)).h(px(63.)).flex_shrink_0()
                .child(div().flex().min_w_0().gap(px(22.)).items_center()
                    .child(div().text_size(px(25.)).font_weight(gpui::FontWeight::BOLD).child("SRazer"))
                    .child(div().id("device-current").min_w_0().overflow_hidden().cursor_pointer().text_size(px(14.))
                        .text_color(colors.muted).child(gpui::SharedString::from(device.to_owned()))
                        .on_click(cx.listener(|s, _, _, cx| { s.page = 5; cx.notify(); }))))
                .child(div().flex().flex_shrink_0().items_center().gap(px(18.))
                    .child(self.language_button(colors, cx))
                    .child(div().id("theme").cursor_pointer().text_size(px(14.))
                        .child(self.text(if self.dark { "Tema claro" } else { "Tema escuro" }))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.dark = !s.dark;
                            if s.backend.is_some() {
                                if let Some(path) = theme_path() {
                                    if let Some(directory) = path.parent() { let _ = std::fs::create_dir_all(directory); }
                                    let _ = std::fs::write(path, if s.dark { "dark" } else { "light" });
                                }
                            }
                            cx.notify();
                        })))
                    .child(div().id("minimize").cursor_pointer().child("−")
                        .on_click(|_, window, _| window.minimize_window()))
                    .child(div().id("close").cursor_pointer().child("×").on_click(|_, _, cx| cx.quit()))))
            .when(self.language_menu, |el| el.child(self.language_picker(colors, cx)))
            .when(self.language_error.is_some(), |el| el.child(
                div().px(px(28.)).py(px(6.)).child(self.label(self.language_error.clone().unwrap_or_default(), colors))))
            .child(navigation)
            .child(div().flex_1().min_h_0().flex().px(px(28.)).pt(px(20.)).gap(px(16.))
                .when(self.page == 4, |el| el.child(self.equalizer(colors, cx)))
                .when(self.page != 4, |el| el.child(stage).child(inspector)))
            .child(div().flex().items_center().justify_between().px(px(28.)).h(px(49.)).flex_shrink_0()
                .child(self.label(if self.backend.is_none() { "Prévia · sem acesso ao áudio" }
                    else if self.busy { "Aplicando…" }
                    else if self.flag("starting") { "Preparando saída binaural…" }
                    else { "PipeWire" }, colors))
                .child(self.label(if self.flag("spatial") && self.number("spatialStreams").unwrap_or(0) > 0 {
                    "Áudio em processamento espacial"
                } else if self.flag("spatial") {
                    "Saída espacial disponível"
                } else { "Reprodução estéreo" }, colors)))
    }
}

fn eq_band(x: gpui::Pixels, bounds: Bounds<gpui::Pixels>) -> usize {
    let fraction = (x - bounds.left()) / bounds.size.width.max(px(1.));
    ((fraction * BANDS.len() as f32).floor() as usize).min(BANDS.len() - 1)
}

fn eq_gain(y: gpui::Pixels, bounds: Bounds<gpui::Pixels>) -> i32 {
    let top = bounds.top() + px(8.);
    let height = (bounds.size.height - px(16.)).max(px(1.));
    let fraction = ((y - top) / height).clamp(0., 1.);
    (12. - fraction * 24.).round() as i32
}

fn icon(index: usize, color: Hsla) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, _, window, _| scene::glyph(window, bounds, index, color))
        .size(px(23.))
}

fn theme_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|path| PathBuf::from(path).join(".config")))?;
    Some(config.join("srazer").join("desktop-theme"))
}

fn request(backend: &PathBuf, verb: &str) -> Result<Value, String> {
    let result = Command::new(backend).arg("--control").arg(verb).output().map_err(|err| err.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).trim().to_string());
    }
    serde_json::from_slice(&result.stdout).map_err(|_| "Resposta inválida do daemon.".into())
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let mut backend = None;
    let mut dark = false;
    while let Some(arg) = args.next() {
        if arg == "--backend" { backend = args.next().map(PathBuf::from); }
        if arg == "--dark" { dark = true; }
    }
    if backend.is_some() {
        dark |= theme_path().and_then(|path| std::fs::read_to_string(path).ok()).is_some_and(|value| value == "dark");
    }
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1000.), px(740.)), cx);
        cx.open_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(850.), px(650.))),
            titlebar: None,
            app_id: Some("io.github.eusoupremissa.SRazer".into()),
            ..Default::default()
        }, |_, cx| cx.new(|cx| Studio::new(backend, dark, cx))).expect("open SRazer window");
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.activate(true);
    });
}


#[cfg(test)]
mod eq_tests {
    use super::*;

    #[test]
    fn graph_controls_hit_all_bands_and_limit_gain() {
        let bounds = Bounds { origin: gpui::point(px(10.), px(20.)), size: size(px(400.), px(256.)) };
        for band in 0..10 {
            assert_eq!(eq_band(px(30. + 40. * band as f32), bounds), band);
        }
        assert_eq!(eq_band(px(-10.), bounds), 0);
        assert_eq!(eq_band(px(450.), bounds), 9);
        assert_eq!(eq_gain(px(0.), bounds), 12);
        assert_eq!(eq_gain(px(88.), bounds), 6);
        assert_eq!(eq_gain(px(148.), bounds), 0);
        assert_eq!(eq_gain(px(208.), bounds), -6);
        assert_eq!(eq_gain(px(300.), bounds), -12);
    }
}
