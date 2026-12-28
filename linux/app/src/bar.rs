//! The bar that shows that samo listens and what it hears.
//!
//! It is an X11 window, on Wayland too: Wayland has no way for an app on GNOME to put a window at the edge of the screen,
//! above all others and without taking the focus. An X11 window that the window manager is told to leave alone
//! ("override redirect") does all three. It has a thread of its own, which draws it with cairo.

use std::error::Error;
use std::f64::consts::{PI, TAU};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use gtk4::cairo::{Context, Format, ImageSurface, LinearGradient, Operator};
use gtk4::pango::{self, FontDescription, Layout};
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::{Msg, Outbox};

/// Of the window. What is drawn in it is smaller.
const SIZE: (f64, f64) = (520.0, 170.0);
/// From the edge of the screen.
const GAP: f64 = 12.0;
const TEXT_WIDTH: f64 = 460.0;
const PADDING: (f64, f64) = (14.0, 10.0);
const METER: (f64, f64) = (76.0, 22.0);
const FRAME: Duration = Duration::from_millis(16);
/// GNOME on Wayland only notices where the buttons are now when the window is drawn once more after that has changed.
const REPEAT: u32 = 10;

#[derive(Clone, Debug, PartialEq)]
pub enum Mode {
    Recording,
    HandsFree,
    Finishing,
    Message { text: String, button: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Stop,
    Cancel,
    Button,
}

enum Order {
    Begin,
    Mode(Mode),
    Message(Mode, Duration),
    Live,
    Level(f32),
    Text(String, usize),
    Language(String),
    Place(bool),
    Hide,
}

pub struct Bar(Sender<Order>);

impl Bar {
    pub fn start(out: Outbox, on_top: bool) -> Bar {
        let (tx, rx) = channel();
        let font = gtk4::Settings::default().and_then(|s| s.gtk_font_name()).unwrap_or_else(|| "Sans".into());
        let font = FontDescription::from_string(&font).family().unwrap_or_else(|| "Sans".into()).to_string();
        std::thread::spawn(move || {
            if let Err(e) = run(&rx, &out, on_top, &font) {
                // dictation works without it
                eprintln!("samo: the bar can't be shown: {e}");
                rx.iter().for_each(drop);
            }
        });
        Bar(tx)
    }

    pub fn begin(&self) {
        self.order(Order::Begin);
    }

    pub fn mode(&self, mode: Mode) {
        self.order(Order::Mode(mode));
    }

    /// `button`: what it says. `Click::Button` follows when it is pressed.
    pub fn message(&self, text: &str, button: Option<&str>, seconds: f32) {
        let mode = Mode::Message { text: text.into(), button: button.map(Into::into) };
        self.order(Order::Message(mode, Duration::from_secs_f32(seconds)));
    }

    /// The microphone delivers. Until then the meter is dim, so nobody speaks into a microphone that is still off.
    pub fn live(&self) {
        self.order(Order::Live);
    }

    pub fn level(&self, level: f32) {
        self.order(Order::Level(level));
    }

    /// The last `unsure` characters may still change.
    pub fn text(&self, text: String, unsure: usize) {
        self.order(Order::Text(text, unsure));
    }

    pub fn language(&self, code: &str) {
        self.order(Order::Language(code.into()));
    }

    pub fn place(&self, on_top: bool) {
        self.order(Order::Place(on_top));
    }

    pub fn hide(&self) {
        self.order(Order::Hide);
    }

    fn order(&self, order: Order) {
        let _ = self.0.send(order);
    }
}

/// Everything that is drawn.
struct Look {
    mode: Mode,
    live: bool,
    text: String,
    unsure: usize,
    language: String,
    started: Instant,
    /// When each level is to be drawn. They come in bunches, so they are spread over time.
    levels: Vec<(Instant, f32)>,
}

type Area = (f64, f64, f64, f64);

fn run(rx: &Receiver<Order>, out: &Outbox, mut on_top: bool, font: &str) -> Result<(), Box<dyn Error>> {
    let mut window = Window::new()?;
    let mut look = Look {
        mode: Mode::Recording,
        live: false,
        text: String::new(),
        unsure: 0,
        language: String::new(),
        started: Instant::now(),
        levels: vec![],
    };
    let mut visible = false;
    let mut until: Option<Instant> = None;
    let mut buttons: Vec<(Click, Area)> = vec![];
    let mut repeat = 0;
    loop {
        let order = if visible {
            match rx.recv_timeout(FRAME) {
                Ok(o) => Some(o),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        } else {
            match rx.recv() {
                Ok(o) => Some(o),
                Err(_) => return Ok(()),
            }
        };
        let was_visible = visible;
        let mut changed = false;
        for order in order.into_iter().chain(rx.try_iter()) {
            match order {
                Order::Begin => {
                    (look.live, look.unsure, look.started) = (false, 0, Instant::now());
                    look.text.clear();
                    look.language.clear();
                    look.levels.clear();
                    (look.mode, until, visible) = (Mode::Recording, None, true);
                }
                Order::Mode(mode) => (look.mode, until, visible) = (mode, None, true),
                Order::Message(mode, time) => (look.mode, until, visible) = (mode, Some(Instant::now() + time), true),
                Order::Live => look.live = true,
                Order::Level(level) => {
                    let step = Duration::from_millis(20);
                    let at = look.levels.last().map_or(Instant::now(), |(t, _)| (*t + step).max(Instant::now()));
                    look.levels.push((at, level));
                    if look.levels.len() > 400 {
                        look.levels.drain(..200);
                    }
                    continue;
                }
                Order::Text(text, unsure) => (look.text, look.unsure) = (text, unsure),
                Order::Language(code) => look.language = code,
                Order::Place(top) => {
                    on_top = top;
                    if visible {
                        window.place(on_top)?;
                    }
                }
                Order::Hide => visible = false,
            }
            changed = true;
        }
        if until.is_some_and(|t| Instant::now() >= t) {
            (visible, until) = (false, None);
        }
        for (x, y) in window.clicks()? {
            let hit = |(_, (left, top, width, height)): &&(Click, Area)| {
                (*left..left + width).contains(&x) && (*top..top + height).contains(&y)
            };
            if let Some((click, _)) = buttons.iter().find(hit) {
                out.send(Msg::Bar(*click));
            }
        }
        if !visible {
            if was_visible {
                window.hide()?;
            }
            continue;
        }
        if !was_visible {
            window.place(on_top)?;
        }
        repeat = if changed { REPEAT } else { repeat.saturating_sub(1) };
        if repeat > 0 || matches!(look.mode, Mode::Recording | Mode::HandsFree) {
            buttons = window.draw(|cairo| look.draw(cairo, on_top, font))?;
        }
        if !was_visible {
            window.show()?;
        }
    }
}

impl Look {
    /// Returns where the buttons are.
    fn draw(&self, cairo: &Context, on_top: bool, font: &str) -> Result<Vec<(Click, Area)>, Box<dyn Error>> {
        let label = |text: &str, size: i32, bold: bool| {
            let layout = pangocairo::functions::create_layout(cairo);
            let mut f = FontDescription::new();
            f.set_family(font);
            f.set_absolute_size(f64::from(size * pango::SCALE));
            f.set_weight(if bold { pango::Weight::Semibold } else { pango::Weight::Normal });
            layout.set_font_description(Some(&f));
            layout.set_text(text);
            layout
        };
        let size_of = |l: &Layout| (f64::from(l.pixel_size().0), f64::from(l.pixel_size().1));

        let transcript = (!self.text.is_empty() && !matches!(self.mode, Mode::Message { .. })).then(|| {
            let (text, sure) = shorten(&self.text, self.unsure, 170);
            let layout = label(&text, 14, false);
            layout.set_width(TEXT_WIDTH as i32 * pango::SCALE);
            layout.set_wrap(pango::WrapMode::WordChar);
            layout.set_line_spacing(1.15);
            let mut dim = pango::AttrInt::new_foreground_alpha(u16::MAX / 100 * 55);
            dim.set_start_index(sure as u32);
            let attributes = pango::AttrList::new();
            attributes.insert(dim);
            layout.set_attributes(Some(&attributes));
            layout
        });

        // the row below the text, from left to right
        let clock = self.started.elapsed().as_secs();
        let clock = label(&format!("{}:{:02}", clock / 60, clock % 60), 12, false);
        let tag: String = self.language.chars().take(2).flat_map(char::to_uppercase).collect();
        let tag = (!tag.is_empty()).then(|| label(&tag, 10, true));
        let tag_width = tag.as_ref().map_or(0.0, |t| size_of(t).0 + 12.0 + 10.0);
        let row = match &self.mode {
            Mode::Recording => (METER.0 + tag_width, METER.1),
            Mode::HandsFree => (24.0 + 10.0 + METER.0 + 10.0 + size_of(&clock).0 + tag_width + 10.0 + 24.0, 24.0),
            Mode::Finishing => METER,
            Mode::Message { text, button } => {
                let text = message(&label, text);
                let button = button.as_ref().map_or(0.0, |b| 12.0 + size_of(&label(b, 13, true)).0 + 20.0);
                (size_of(&text).0 + button, size_of(&text).1.max(if button > 0.0 { 26.0 } else { METER.1 }))
            }
        };
        let text_height = transcript.as_ref().map_or(0.0, |t| size_of(t).1 + 8.0);
        let inner = if transcript.is_some() { TEXT_WIDTH } else { row.0 };
        let (width, height) = (inner + 2.0 * PADDING.0, text_height + row.1 + 2.0 * PADDING.1);
        let left = ((SIZE.0 - width) / 2.0).round();
        let top = if on_top { GAP } else { SIZE.1 - GAP - height };

        for i in 0..8 {
            // a soft shadow
            let grow = f64::from(8 - i);
            rounded(cairo, left - grow, top - grow + 2.0, width + 2.0 * grow, height + 2.0 * grow, 20.0 + grow);
            cairo.set_source_rgba(0.0, 0.0, 0.0, 0.03);
            cairo.fill()?;
        }
        cairo.set_operator(Operator::Source);
        rounded(cairo, left, top, width, height, 20.0);
        cairo.set_source_rgba(0.09, 0.09, 0.09, 0.95);
        cairo.fill()?;
        cairo.set_operator(Operator::Over);
        rounded(cairo, left + 0.5, top + 0.5, width - 1.0, height - 1.0, 19.5);
        cairo.set_source_rgba(1.0, 1.0, 1.0, 0.12);
        cairo.set_line_width(1.0);
        cairo.stroke()?;

        let show = |layout: &Layout, x: f64, y: f64, alpha: f64| {
            cairo.set_source_rgba(1.0, 1.0, 1.0, alpha);
            cairo.move_to(x, y);
            pangocairo::functions::show_layout(cairo, layout);
        };
        let (mut x, y) = (left + PADDING.0, top + PADDING.1);
        if let Some(t) = &transcript {
            show(t, x, y, 1.0);
        }
        let middle = y + text_height + row.1 / 2.0;
        let mut buttons = vec![];
        let tag = |x: f64| -> Result<(), Box<dyn Error>> {
            if let Some(t) = &tag {
                let (w, h) = size_of(t);
                rounded(cairo, x, middle - 9.0, w + 12.0, 18.0, 9.0);
                cairo.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                cairo.fill()?;
                show(t, x + 6.0, middle - h / 2.0, 0.7);
            }
            Ok(())
        };
        match &self.mode {
            Mode::Recording => {
                self.meter(cairo, x, middle)?;
                tag(left + width - PADDING.0 - tag_width + 10.0)?;
            }
            Mode::Finishing => self.meter(cairo, x, middle)?,
            Mode::HandsFree => {
                round_button(cairo, x + 12.0, middle, false)?;
                buttons.push((Click::Cancel, (x - 6.0, middle - 18.0, 36.0, 36.0)));
                x += 34.0;
                self.meter(cairo, x, middle)?;
                x += METER.0 + 10.0;
                show(&clock, x, middle - size_of(&clock).1 / 2.0, 0.7);
                x += size_of(&clock).0 + 10.0;
                tag(x)?;
                let right = left + width - PADDING.0 - 12.0;
                round_button(cairo, right, middle, true)?;
                buttons.push((Click::Stop, (right - 18.0, middle - 18.0, 36.0, 36.0)));
            }
            Mode::Message { text, button } => {
                let text = message(&label, text);
                show(&text, x, middle - size_of(&text).1 / 2.0, 1.0);
                x += size_of(&text).0 + 12.0;
                if let Some(b) = button {
                    let b = label(b, 13, true);
                    let (w, h) = size_of(&b);
                    rounded(cairo, x, middle - 13.0, w + 20.0, 26.0, 13.0);
                    cairo.set_source_rgba(1.0, 1.0, 1.0, 0.18);
                    cairo.fill()?;
                    show(&b, x + 10.0, middle - h / 2.0, 1.0);
                    buttons.push((Click::Button, (x - 4.0, middle - 18.0, w + 28.0, 36.0)));
                }
            }
        }
        Ok(buttons)
    }

    /// The voice as bars that move from right to left.
    fn meter(&self, cairo: &Context, x: f64, middle: f64) -> Result<(), Box<dyn Error>> {
        const STEP: f64 = 0.05; // seconds of sound for each bar
        const BAR: f64 = 3.0;
        const PITCH: f64 = 5.5;
        let shine = match (self.live, &self.mode) {
            (_, Mode::Finishing) => 0.45,
            (true, _) => 1.0,
            _ => 0.35,
        };
        let fade = LinearGradient::new(x, 0.0, x + METER.0, 0.0);
        fade.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.0);
        fade.add_color_stop_rgba(0.25, 1.0, 1.0, 1.0, shine);
        fade.add_color_stop_rgba(1.0, 1.0, 1.0, 1.0, shine);
        cairo.save()?;
        cairo.rectangle(x, middle - METER.1 / 2.0, METER.0, METER.1);
        cairo.clip();
        cairo.set_source(&fade)?;
        // each bar stays with its piece of sound and slides on
        let now = self.started.elapsed().as_secs_f64();
        let slot = (now / STEP).floor();
        let slide = (now / STEP - slot) * PITCH;
        for i in 0..=(METER.0 / PITCH) as i32 + 1 {
            let time = (slot - f64::from(i)) * STEP;
            let height = BAR + (METER.1 - BAR) * self.loudest_until(time, STEP);
            let left = x + METER.0 - f64::from(i) * PITCH - slide;
            rounded(cairo, left, middle - height / 2.0, BAR, height, BAR / 2.0);
        }
        cairo.fill()?;
        cairo.restore()?;
        Ok(())
    }

    /// In the `length` seconds before `time`, counted from the start.
    fn loudest_until(&self, time: f64, length: f64) -> f64 {
        if time < 0.0 {
            return 0.0;
        }
        let end = self.started + Duration::from_secs_f64(time);
        let begin = self.started + Duration::from_secs_f64((time - length).max(0.0));
        let near = self.levels.iter().rev().skip_while(|(t, _)| *t > end).take_while(|(t, _)| *t > begin);
        near.map(|(_, level)| f64::from(*level)).fold(0.0, f64::max)
    }
}

fn message(label: &impl Fn(&str, i32, bool) -> Layout, text: &str) -> Layout {
    let layout = label(text, 13, false);
    if f64::from(layout.pixel_size().0) > 360.0 {
        layout.set_width(360 * pango::SCALE);
        layout.set_wrap(pango::WrapMode::WordChar);
        layout.set_height(-3);
        layout.set_ellipsize(pango::EllipsizeMode::End);
    }
    layout
}

/// The last `limit` characters or so, from the start of a word. Also how many bytes of it are sure.
fn shorten(text: &str, unsure: usize, limit: usize) -> (String, usize) {
    let count = text.chars().count();
    let cut = |n: usize| text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
    let sure = cut(count.saturating_sub(unsure));
    if count <= limit {
        return (text.into(), sure);
    }
    let from = cut(count - limit);
    // no word starts there in languages without spaces, and then any character is fine
    let from = text[from..].find(char::is_whitespace).filter(|i| *i < limit / 2).map_or(from, |i| from + i);
    let rest = text[from..].trim_start();
    let from = text.len() - rest.len();
    (format!("…{rest}"), sure.saturating_sub(from) + "…".len())
}

fn rounded(cairo: &Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    let r = radius.min(width / 2.0).min(height / 2.0);
    cairo.new_sub_path();
    cairo.arc(x + width - r, y + r, r, -PI / 2.0, 0.0);
    cairo.arc(x + width - r, y + height - r, r, 0.0, PI / 2.0);
    cairo.arc(x + r, y + height - r, r, PI / 2.0, PI);
    cairo.arc(x + r, y + r, r, PI, 1.5 * PI);
    cairo.close_path();
}

/// A check mark in a white circle, or a cross in a dim one.
fn round_button(cairo: &Context, x: f64, y: f64, check: bool) -> Result<(), Box<dyn Error>> {
    cairo.new_sub_path();
    cairo.arc(x, y, 12.0, 0.0, TAU);
    cairo.set_source_rgba(1.0, 1.0, 1.0, if check { 1.0 } else { 0.16 });
    cairo.fill()?;
    if check {
        cairo.move_to(x - 4.5, y + 0.5);
        cairo.line_to(x - 1.5, y + 3.5);
        cairo.line_to(x + 4.5, y - 3.5);
        cairo.set_source_rgba(0.0, 0.0, 0.0, 1.0);
    } else {
        for (dx, dy) in [(3.5, 3.5), (3.5, -3.5)] {
            cairo.move_to(x - dx, y - dy);
            cairo.line_to(x + dx, y + dy);
        }
        cairo.set_source_rgba(1.0, 1.0, 1.0, 1.0);
    }
    cairo.set_line_width(2.0);
    cairo.stroke()?;
    Ok(())
}

struct Window {
    x: RustConnection,
    root: u32,
    id: u32,
    gc: u32,
    scale: f64,
    /// In real pixels.
    size: (u16, u16),
}

impl Window {
    fn new() -> Result<Window, Box<dyn Error>> {
        let (x, screen) = x11rb::connect(None)?;
        let screen = &x.setup().roots[screen];
        let root = screen.root;
        let depth = screen.allowed_depths.iter().find(|d| d.depth == 32).ok_or("no transparent windows")?;
        let visual = depth.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR).ok_or("no transparent windows")?;
        let visual = visual.visual_id;
        // GNOME puts the scale of the screen there, unless it scales X11 windows itself
        let dpi = x11rb::resource_manager::new_from_default(&x)?.get_value::<f64>("Xft.dpi", "").ok().flatten();
        let scale = (dpi.unwrap_or(96.0) / 96.0).clamp(1.0, 4.0);
        let size = ((SIZE.0 * scale) as u16, (SIZE.1 * scale) as u16);
        let (id, gc, colormap) = (x.generate_id()?, x.generate_id()?, x.generate_id()?);
        x.create_colormap(ColormapAlloc::NONE, colormap, root, visual)?;
        let look = CreateWindowAux::new()
            .override_redirect(1)
            .colormap(colormap)
            .border_pixel(0)
            .event_mask(EventMask::BUTTON_PRESS);
        x.create_window(32, id, root, 0, 0, size.0, size.1, 0, WindowClass::INPUT_OUTPUT, visual, &look)?;
        x.create_gc(gc, id, &CreateGCAux::new())?;
        x.change_property8(PropMode::REPLACE, id, AtomEnum::WM_NAME, AtomEnum::STRING, b"samo")?;
        x.change_property8(PropMode::REPLACE, id, AtomEnum::WM_CLASS, AtomEnum::STRING, b"samo\0samo\0")?;
        let kind = x.intern_atom(false, b"_NET_WM_WINDOW_TYPE")?.reply()?.atom;
        let notification = x.intern_atom(false, b"_NET_WM_WINDOW_TYPE_NOTIFICATION")?.reply()?.atom;
        x.change_property32(PropMode::REPLACE, id, kind, AtomEnum::ATOM, &[notification])?;
        x.flush()?;
        Ok(Window { root, id, gc, scale, size, x })
    }

    /// In the middle of an edge of the screen.
    fn place(&self, on_top: bool) -> Result<(), Box<dyn Error>> {
        let (left, top, width, height) = self.area()?;
        let x = left + (width - i32::from(self.size.0)) / 2;
        let y = if on_top { top } else { top + height - i32::from(self.size.1) };
        self.x.configure_window(self.id, &ConfigureWindowAux::new().x(x).y(y))?;
        Ok(())
    }

    /// The screen to use, without the panels of the desktop: left, top, width, height.
    fn area(&self) -> Result<(i32, i32, i32, i32), Box<dyn Error>> {
        let monitors = self.x.randr_get_monitors(self.root, true)?.reply()?.monitors;
        let mut areas: Vec<_> = monitors
            .iter()
            .map(|m| (m.primary, (i32::from(m.x), i32::from(m.y), i32::from(m.width), i32::from(m.height))))
            .collect();
        areas.sort_by_key(|(primary, _)| !primary);
        let mouse = self.x.query_pointer(self.root)?.reply()?;
        let (mx, my) = (i32::from(mouse.root_x), i32::from(mouse.root_y));
        // on Wayland the place of the mouse is only known over X11 windows
        let on_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let has_mouse = |a: &(i32, i32, i32, i32)| (a.0..a.0 + a.2).contains(&mx) && (a.1..a.1 + a.3).contains(&my);
        let with_mouse = areas.iter().map(|(_, a)| *a).find(|a| !on_wayland && has_mouse(a));
        let screen = with_mouse.or(areas.first().map(|(_, a)| *a)).ok_or("no screen")?;

        let name = self.x.intern_atom(false, b"_NET_WORKAREA")?.reply()?.atom;
        let work = self.x.get_property(false, self.root, name, AtomEnum::CARDINAL, 0, 4)?.reply()?;
        let work: Vec<i32> = work.value32().map(|v| v.map(|n| n as i32).collect()).unwrap_or_default();
        let [wx, wy, ww, wh] = work[..] else { return Ok(screen) };
        let (left, top) = (screen.0.max(wx), screen.1.max(wy));
        let (right, bottom) = ((screen.0 + screen.2).min(wx + ww), (screen.1 + screen.3).min(wy + wh));
        // the work area is one rectangle for all screens, which can be wrong when they differ
        let useful = right - left > screen.2 / 2 && bottom - top > screen.3 / 2;
        Ok(if useful { (left, top, right - left, bottom - top) } else { screen })
    }

    fn show(&self) -> Result<(), Box<dyn Error>> {
        self.x.configure_window(self.id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
        self.x.map_window(self.id)?;
        self.x.flush()?;
        Ok(())
    }

    fn hide(&self) -> Result<(), Box<dyn Error>> {
        self.x.unmap_window(self.id)?;
        self.x.flush()?;
        Ok(())
    }

    fn draw(
        &mut self,
        paint: impl FnOnce(&Context) -> Result<Vec<(Click, Area)>, Box<dyn Error>>,
    ) -> Result<Vec<(Click, Area)>, Box<dyn Error>> {
        let mut surface = ImageSurface::create(Format::ARgb32, self.size.0.into(), self.size.1.into())?;
        let cairo = Context::new(&surface)?;
        cairo.scale(self.scale, self.scale);
        let buttons = paint(&cairo)?;
        drop(cairo);
        // clicks beside the buttons go to the app below
        let s = self.scale;
        let areas = buttons.iter().map(|(_, (x, y, w, h))| Rectangle {
            x: (x * s) as i16,
            y: (y * s) as i16,
            width: (w * s) as u16,
            height: (h * s) as u16,
        });
        let areas: Vec<_> = areas.collect();
        self.x.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, self.id, 0, 0, &areas)?;
        // a window that is not shown forgets what is drawn, so its picture is the background too
        let pixmap = self.x.generate_id()?;
        self.x.create_pixmap(32, pixmap, self.id, self.size.0, self.size.1)?;
        let data = surface.data()?;
        self.x.put_image(ImageFormat::Z_PIXMAP, pixmap, self.gc, self.size.0, self.size.1, 0, 0, 0, 32, &data)?;
        self.x.change_window_attributes(self.id, &ChangeWindowAttributesAux::new().background_pixmap(pixmap))?;
        self.x.clear_area(false, self.id, 0, 0, 0, 0)?;
        self.x.free_pixmap(pixmap)?;
        self.x.flush()?;
        Ok(buttons)
    }

    /// Since the last call, in the coordinates of the drawing.
    fn clicks(&self) -> Result<Vec<(f64, f64)>, Box<dyn Error>> {
        let mut clicks = vec![];
        while let Some(event) = self.x.poll_for_event()? {
            match event {
                Event::ButtonPress(e) if e.detail == 1 => {
                    clicks.push((f64::from(e.event_x) / self.scale, f64::from(e.event_y) / self.scale));
                }
                Event::Error(e) => eprintln!("samo: bar: {e:?}"),
                _ => {}
            }
        }
        Ok(clicks)
    }
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn shows_the_end_of_a_long_text() {
        assert_eq!(shorten("one two", 3, 170), ("one two".into(), 4));
        let (text, sure) = shorten("one two three four", 4, 12);
        assert_eq!((text.as_str(), &text[sure..]), ("…three four", "four"));
        // everything that is shown may still change
        assert_eq!(shorten("one two three four", 18, 12).1, "…".len());
        // no spaces, more than one byte for each character
        assert_eq!(shorten("一二三四五六", 1, 4).0, "…三四五六");
    }
}
