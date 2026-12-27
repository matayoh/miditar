//! Miditar.exe: puts the plugin in place, then keeps it up to date.
//! Run it once to install. The plugin starts it with `update` when a new build is out.
#![windows_subsystem = "windows"]
use mike_ui::{
    canvas, harness,
    shell::{self, App, Shell, WindowOptions},
    text::{Align, Weight},
    ui::{Area, Ui},
};
use miditar::{
    art::Art,
    install,
    update::{self, News},
};
use tiny_skia::{Color, Pixmap};
use winit::{
    event::{KeyEvent, MouseButton},
    event_loop::EventLoopProxy,
    keyboard::{Key, NamedKey},
};

static PLUGIN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/plugin.bin"));
const SIZE: (f32, f32) = (960., 540.);

#[derive(Clone, Copy, PartialEq)]
enum Control {
    Go,
    Close,
    Minimize,
}
#[derive(Clone)]
enum State {
    Working,
    /// Installed. True when files were changed just now.
    Current(bool),
    Found(News),
    Getting(f32),
    Failed(String, Option<News>),
}
struct Miditar {
    ui: Ui<Control>,
    art: Option<Art>,
    state: State,
    proxy: EventLoopProxy<State>,
    changed: bool,
    /// Started by the plugin: fetch without asking a second time.
    eager: bool,
}
impl Miditar {
    fn begin(&mut self) {
        self.state = State::Working;
        let (proxy, eager) = (self.proxy.clone(), self.eager);
        let was = self.changed;
        std::thread::spawn(move || {
            let tell = |s| drop(proxy.send_event(s));
            let changed = match setup() {
                Ok(c) => c || was,
                Err(e) => return tell(State::Failed(e, None)),
            };
            match update::look() {
                Ok(Some(n)) if eager => get(n, &tell),
                Ok(Some(n)) => tell(State::Found(n)),
                Ok(None) => tell(State::Current(changed)),
                // Installed is installed, with or without internet.
                Err(_) if changed => tell(State::Current(true)),
                Err(e) => tell(State::Failed(e, None)),
            }
        });
    }
    fn fetch(&mut self, n: News) {
        self.state = State::Getting(0.);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || get(n, &|s| drop(proxy.send_event(s))));
    }
    fn go(&mut self) {
        match self.state.clone() {
            State::Found(n) | State::Failed(_, Some(n)) => self.fetch(n),
            State::Current(_) | State::Failed(_, None) => self.begin(),
            _ => {}
        }
    }
    fn words(&self) -> (String, Vec<String>, Option<&'static str>) {
        let build = if update::build() == 0 { "Made on this computer".into() } else { format!("Build {}", update::build()) };
        match &self.state {
            State::Working => ("One moment".into(), vec!["Checking the plugin and looking for a new build.".into()], None),
            State::Current(true) => ("Miditar is ready".into(), vec![build, "If FL Studio is open, restart it.".into(), "Otherwise find Miditar under Effects and put it on your guitar's mixer track.".into()], Some("Check again")),
            State::Current(false) => ("Up to date".into(), vec![build, "Nothing to do.".into()], Some("Check again")),
            State::Found(n) => (format!("Build {} is out", n.build), n.notes.clone(), Some("Update")),
            State::Getting(p) => ("Updating".into(), vec![format!("{:.0} %", p * 100.)], None),
            State::Failed(e, _) => ("That did not work".into(), vec![e.clone()], Some("Try again")),
        }
    }
}
/// Installs what this exe carries.
fn setup() -> Result<bool, String> {
    if PLUGIN.is_empty() {
        return Err("This copy of Miditar.exe was built without the plugin inside.".into());
    }
    let home = install::home().ok_or("Could not find the VST3 folder.")?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    install::install(PLUGIN, &me, &home).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => "Windows did not let me write to the VST3 folder. Right-click Miditar.exe and pick Run as administrator.".into(),
        _ => format!("Could not write to {}. {e}", home.display()),
    })
}
fn get(n: News, tell: &dyn Fn(State)) {
    let Some(me) = install::home().map(|h| h.join("Miditar.exe")) else { return };
    let mut told = -1;
    let r = update::fetch(&n, &me, |p| {
        let now = (p * 100.) as i32;
        if now != told {
            told = now;
            tell(State::Getting(p.min(1.)));
        }
    });
    // The new exe carries the new plugin and puts it in place itself.
    match r.and_then(|_| std::process::Command::new(&me).arg("updated").spawn().map_err(|e| e.to_string())) {
        Ok(_) => std::process::exit(0),
        Err(e) => tell(State::Failed(e, Some(n))),
    }
}
fn hex(c: u32, a: f32) -> Color {
    let f = |s: u32| ((c >> s) & 255) as f32 / 255.;
    Color::from_rgba(f(16), f(8), f(0), a).unwrap()
}
impl App for Miditar {
    type Control = Control;
    type Event = State;
    fn ui(&mut self) -> &mut Ui<Control> {
        &mut self.ui
    }
    fn started(&mut self, _: &mut Shell<State>) {
        if !harness::active() {
            self.begin();
        }
    }
    fn event(&mut self, state: State, shell: &mut Shell<State>) {
        self.state = state;
        shell.request_redraw();
    }
    fn press(&mut self, c: Option<Control>, button: MouseButton, shell: &mut Shell<State>) {
        if button != MouseButton::Left {
            return;
        }
        match c {
            Some(Control::Go) => self.go(),
            Some(Control::Close) => shell.exit(),
            Some(Control::Minimize) => shell.minimize(),
            None => {
                let _ = shell.window.drag_window();
            }
        }
        shell.request_redraw();
    }
    fn key(&mut self, e: &KeyEvent, shell: &mut Shell<State>) {
        match e.logical_key {
            Key::Named(NamedKey::Escape) => shell.exit(),
            Key::Named(NamedKey::Enter) if !e.repeat => self.go(),
            _ => return,
        }
        shell.request_redraw();
    }
    fn intercept_f11(&self) -> bool {
        false
    }
    fn draw(&mut self, frame: &mut Pixmap) {
        let (w, h) = (frame.width(), frame.height());
        if self.art.as_ref().is_none_or(|a| a.amp.width() != w || a.amp.height() != h) {
            self.art = Some(Art::new(w, h));
        }
        let art = self.art.as_mut().unwrap();
        frame.data_mut().copy_from_slice(art.amp.data());
        for x in [250., 420., 590., 760., 930., 1100.] {
            art.knob(frame, x, 166., 0.5);
        }
        art.part(frame, miditar::art::Part::Tubes, 0.9);
        art.part(frame, miditar::art::Part::Lamp, if matches!(self.state, State::Current(_)) { 1. } else { 0. });
        let ui = &mut self.ui;
        ui.begin_frame();
        // A black plate over the neck, like the badge, big enough to read.
        let u = w as f32 / SIZE.0;
        let card = Area::new((480. - 250.) * u, 172. * u, 500. * u, 232. * u);
        canvas::darken(frame, 0.28);
        canvas::draw_soft_shadow(frame, card.x, card.y + 8. * u, card.w, card.h, 12. * u, 30. * u, 0.6);
        canvas::fill_rounded_rect(frame, card.x, card.y, card.w, card.h, 12. * u, hex(0x15100d, 1.));
        canvas::stroke_rounded_rect(frame, card.x + 6. * u, card.y + 6. * u, card.w - 12. * u, card.h - 12. * u, 8. * u, 1.4 * u, hex(0xc79a4c, 0.9));
        let (title, lines, button) = self.words();
        let ui = &mut self.ui;
        let cream = |a| hex(0xf1e4c4, a);
        ui.text.draw(frame, &title, card.x, card.y + 24. * u, 27. * u, Weight::Bold, cream(1.), card.w, Align::Center);
        let mut y = card.y + 70. * u;
        let most = if button.is_some() { 4 } else { 5 };
        let size = 14.5 * u;
        for l in lines.iter().flat_map(|l| ui.wrap_lines(l, size, card.w - 70. * u, Weight::Regular)).take(most).collect::<Vec<_>>() {
            ui.text.draw(frame, &l, card.x + 30. * u, y, size, Weight::Regular, cream(0.86), card.w - 60. * u, Align::Center);
            y += 21. * u;
        }
        if let State::Getting(p) = self.state {
            let (x, bw) = (card.x + 60. * u, card.w - 120. * u);
            canvas::fill_rounded_rect(frame, x, card.y + 128. * u, bw, 8. * u, 4. * u, cream(0.18));
            canvas::fill_rounded_rect(frame, x, card.y + 128. * u, (bw * p).max(8. * u), 8. * u, 4. * u, hex(0xe0a23c, 1.));
        }
        if let Some(label) = button {
            let bw = ui.text.measure(label, 15. * u, Weight::Bold) + 56. * u;
            let a = Area::new(card.x + (card.w - bw) / 2., card.bottom() - 62. * u, bw, 38. * u);
            let hot = ui.hover_amount(Control::Go);
            canvas::fill_rounded_rect(frame, a.x, a.y + 3. * u, a.w, a.h, 8. * u, hex(0x000000, 0.6));
            canvas::fill_rounded_rect(frame, a.x, a.y, a.w, a.h, 8. * u, hex(0xe6d2a2, 1.));
            canvas::fill_rounded_rect(frame, a.x, a.y, a.w, a.h, 8. * u, hex(0xffffff, 0.35 * hot));
            let top = ui.text.top_for_middle(a.middle().1, 15. * u, Weight::Bold);
            ui.text.draw(frame, label, a.x, top, 15. * u, Weight::Bold, hex(0x2a1509, 1.), a.w, Align::Center);
            ui.push(a, Control::Go);
        }
        for (i, c, mark) in [(0., Control::Close, "\u{2715}"), (1., Control::Minimize, "\u{2013}")] {
            let a = Area::new(w as f32 - (44. + 38. * i) * u, 12. * u, 30. * u, 30. * u);
            let hot = ui.hover_amount(c);
            canvas::fill_circle(frame, a.middle().0, a.middle().1, 15. * u, hex(0x15100d, 0.72 + 0.28 * hot));
            let top = ui.text.top_for_middle(a.middle().1, 13. * u, Weight::Bold);
            ui.text.draw(frame, mark, a.x, top, 13. * u, Weight::Bold, cream(1.), a.w, Align::Center);
            ui.push(a, c);
        }
    }
}
fn main() {
    if harness::variable("STATE").is_some() || harness::variable("SHOT").is_some() {
        harness::enable();
    }
    let arg = std::env::args().nth(1).unwrap_or_default();
    static ICON: &[u8] = include_bytes!("../icon/icon.png");
    let options = WindowOptions { size: SIZE, least: SIZE, frameless: true, icon_png: Some(ICON) };
    shell::run(mike_ui::identity!("Miditar"), options, |proxy| {
        let news = News { build: 12, notes: vec!["Bends wider than two semitones are tracked.".into(), "New tuning: DADGAD.".into()], size: 1, sha256: String::new() };
        let state = match harness::state() {
            "ready" => State::Current(true),
            "found" => State::Found(news),
            "getting" => State::Getting(0.62),
            "failed" => State::Failed("Windows did not let me write to the VST3 folder. Right-click Miditar.exe and pick Run as administrator.".into(), None),
            _ => State::Working,
        };
        Miditar { ui: Ui::new(), art: None, state, proxy, changed: arg == "updated", eager: arg == "update" }
    });
}
