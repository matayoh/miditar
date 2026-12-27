//! The plugin's window: a plain Win32 child that shows the panel and passes the mouse on.
use crate::{engine::Shared, export, panel, panel::*, plug::Bridge, update};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, CStr},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, OnceLock},
    time::Instant,
};
use tiny_skia::Pixmap;
use vst3::{Class, ComWrapper, Steinberg::{kInvalidArgument, kResultFalse, kResultOk, tresult, FIDString, IPlugFrame, IPlugView, IPlugViewTrait, TBool, ViewRect}};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::*, Ole::DROPEFFECT_COPY},
        UI::{Controls::WM_MOUSELEAVE, HiDpi::GetDpiForSystem, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const NARROW: i32 = 800;
const WIDEST: i32 = 3200;

/// The code has to stay loaded: a drag, a timer or the update check may still be running when the host lets go of the last window.
fn module() -> Option<HINSTANCE> {
    static M: OnceLock<isize> = OnceLock::new();
    let m = *M.get_or_init(|| unsafe {
        let mut m = HMODULE::default();
        let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, PCWSTR(module as *const u16), &mut m);
        m.0 as isize
    });
    (m != 0).then_some(HINSTANCE(m as *mut c_void))
}
/// Each build has its own class, so an old copy still loaded cannot answer for a new one.
fn class() -> Option<&'static HSTRING> {
    static C: OnceLock<Option<HSTRING>> = OnceLock::new();
    C.get_or_init(|| unsafe {
        let m = module()?;
        let name = HSTRING::from(format!("Miditar {:x}", m.0 as usize));
        let c = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: m, hCursor: LoadCursorW(None, IDC_ARROW).ok()?, lpszClassName: PCWSTR(name.as_ptr()), ..Default::default() };
        (RegisterClassExW(&c) != 0).then_some(name)
    })
    .as_ref()
}

struct Inner {
    panel: Panel,
    frame: Pixmap,
    /// The same picture with blue first, as Windows wants it.
    shown: Vec<u8>,
    last: Instant,
    news: bool,
}
struct Window {
    hwnd: Cell<HWND>,
    shared: Arc<Shared>,
    bridge: Rc<Bridge>,
    inner: RefCell<Inner>,
}
impl Window {
    fn open(parent: HWND, w: u32, shared: Arc<Shared>, bridge: Rc<Bridge>) -> Option<Rc<Window>> {
        let h = panel::height(w);
        let inner = Inner { panel: Panel::new(shared.clone(), w), frame: Pixmap::new(w, h)?, shown: vec![0; (w * h * 4) as usize], last: Instant::now(), news: false };
        let me = Rc::new(Window { hwnd: Default::default(), shared, bridge, inner: RefCell::new(inner) });
        me.paint();
        update::check_once();
        unsafe {
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(class()?.as_ptr()), w!("Miditar"), WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 0, 0, w as i32, h as i32, Some(parent), None, module(), None).ok()?;
            me.hwnd.set(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&me) as isize);
            SetTimer(Some(hwnd), 1, 16, None);
        }
        Some(me)
    }
    fn resize(&self, w: u32) {
        let h = panel::height(w);
        if let Ok(mut i) = self.inner.try_borrow_mut() {
            if i.frame.width() != w {
                if let Some(p) = Pixmap::new(w, h) {
                    i.panel.resize(w);
                    i.frame = p;
                    i.shown = vec![0; (w * h * 4) as usize];
                }
            }
        }
        unsafe {
            let _ = SetWindowPos(self.hwnd.get(), None, 0, 0, w as i32, h as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE);
        }
        self.paint();
        self.present(None);
    }
    /// Moves everything on and draws the next picture.
    fn paint(&self) {
        let Ok(mut i) = self.inner.try_borrow_mut() else { return };
        let i = &mut *i;
        let dt = i.last.elapsed().as_secs_f32().min(0.1);
        i.last = Instant::now();
        if !i.news {
            if let Some(n) = update::found() {
                i.news = true;
                i.panel.update = Some(format!("Build {}", n.build));
            }
        }
        i.panel.tick(dt);
        i.panel.draw(&mut i.frame);
        for (d, s) in i.shown.chunks_exact_mut(4).zip(i.frame.data().chunks_exact(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0], 255]);
        }
    }
    fn present(&self, dc: Option<HDC>) {
        let Ok(i) = self.inner.try_borrow() else { return };
        let (w, h) = (i.frame.width(), i.frame.height());
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        unsafe {
            let own = dc.is_none();
            let dc = dc.unwrap_or_else(|| GetDC(Some(self.hwnd.get())));
            SetDIBitsToDevice(dc, 0, 0, w, h, 0, 0, 0, h, i.shown.as_ptr().cast(), &info, DIB_RGB_COLORS);
            if own {
                ReleaseDC(Some(self.hwnd.get()), dc);
            }
        }
    }
    /// Calls into the panel. What comes back is done after the panel is let go: the host may call us again meanwhile.
    fn with(&self, f: impl FnOnce(&mut Panel) -> Vec<Act>) {
        let Ok(mut i) = self.inner.try_borrow_mut() else { return };
        let acts = f(&mut i.panel);
        drop(i);
        for a in acts {
            match a {
                Act::Begin(i) => self.bridge.begin(i),
                Act::Set(i, v) => self.bridge.set(i, v),
                Act::End(i) => self.bridge.end(i),
                Act::Export => self.export(),
                Act::Drag => self.drag(),
                Act::Update => self.update(),
            }
        }
    }
    fn say(&self, title: String, body: &str, life: f32) {
        if let Ok(mut i) = self.inner.try_borrow_mut() {
            i.panel.say(title, body, life);
        }
    }
    fn write(&self) -> Option<export::Exported> {
        let take = self.shared.board().take.clone();
        if take.notes.is_empty() {
            self.say("Nothing to export yet".into(), "Play something first. It is recorded as you play.", 5.);
            return None;
        }
        match export::export(&take, &export::Options::from(&self.shared.knobs())) {
            Ok(done) => Some(done),
            Err(e) => {
                self.say("Could not write the files".into(), &format!("{e}"), 10.);
                None
            }
        }
    }
    fn export(&self) {
        let Some(done) = self.write() else { return };
        let title = format!("{} ready for FL Studio", panel::count(done.notes));
        if done.script.is_some() {
            self.say(title, "Open a piano roll and press Ctrl+Alt+Y.\nFirst time: Tools > Scripting > Miditar - last take.", 14.);
        } else {
            self.say(title, "FL's script folder was not found. Drag EXPORT on to FL,\nor import the file from Documents, Miditar.", 14.);
        }
    }
    fn drag(&self) {
        let Some(done) = self.write() else { return };
        unsafe {
            let _ = ReleaseCapture();
            let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(done.midi.as_path()), None) else { return };
            let Ok(data) = item.BindToHandler::<_, windows::Win32::System::Com::IDataObject>(None, &BHID_DataObject) else { return };
            let _ = SHDoDragDrop(Some(self.hwnd.get()), &data, None, DROPEFFECT_COPY);
        }
    }
    fn update(&self) {
        let exe = home().map(|h| h.join("Miditar.exe")).filter(|p| p.is_file());
        let started = exe.is_some_and(|p| std::process::Command::new(p).arg("update").spawn().is_ok());
        if started {
            self.say("Miditar is updating".into(), "Restart FL Studio when it says it is done.", 12.);
        } else {
            self.say("Miditar.exe is missing".into(), "It belongs next to the plugin. Get it from the Miditar page on GitHub.", 12.);
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let h = self.hwnd.get();
            if !h.is_invalid() {
                SetWindowLongPtrW(h, GWLP_USERDATA, 0);
                let _ = KillTimer(Some(h), 1);
                let _ = DestroyWindow(h);
            }
        }
    }
}
/// The folder this plugin was loaded from.
fn home() -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let n = unsafe { GetModuleFileNameW(Some(HMODULE(module()?.0)), &mut buf) } as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(|p| p.to_path_buf())
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let me = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Window;
    if me.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    // Held for the length of the call, in case the host closes the window from inside it.
    Rc::increment_strong_count(me);
    let me = Rc::from_raw(me);
    let at = || ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32);
    let fine = || GetKeyState(VK_SHIFT.0 as i32) < 0 || GetKeyState(VK_CONTROL.0 as i32) < 0;
    match msg {
        WM_TIMER => {
            if IsWindowVisible(hwnd).as_bool() {
                me.paint();
                me.present(None);
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            me.present(Some(dc));
            let _ = EndPaint(hwnd, &ps);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => {
            let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 });
            let (x, y) = at();
            me.with(|p| p.hover(x, y, fine()));
        }
        WM_MOUSELEAVE => me.with(|p| { p.leave(); vec![] }),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(hwnd);
            let (x, y) = at();
            me.with(|p| p.press(x, y, msg == WM_LBUTTONDBLCLK));
        }
        WM_LBUTTONUP => {
            me.with(|p| p.release(false));
            let _ = ReleaseCapture();
        }
        WM_CAPTURECHANGED => me.with(|p| p.release(true)),
        WM_MOUSEWHEEL => {
            let (x, y) = at();
            let mut q = POINT { x: x as i32, y: y as i32 };
            let _ = ScreenToClient(hwnd, &mut q);
            let turns = ((wp.0 >> 16) & 0xffff) as i16 as f32 / 120.;
            me.with(|p| p.wheel(q.x as f32, q.y as f32, turns, fine()));
        }
        WM_SETCURSOR if lp.0 & 0xffff == HTCLIENT as isize => {
            let kind = me.inner.try_borrow().map_or(Pointer::Arrow, |i| i.panel.pointer());
            let id = match kind {
                Pointer::Arrow => IDC_ARROW,
                Pointer::Hand => IDC_HAND,
                Pointer::Drag => IDC_SIZENS,
            };
            if let Ok(c) = LoadCursorW(None, id) {
                SetCursor(Some(c));
            }
            return LRESULT(1);
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            me.hwnd.set(HWND::default());
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    LRESULT(0)
}

struct View {
    shared: Arc<Shared>,
    bridge: Rc<Bridge>,
    window: RefCell<Option<Rc<Window>>>,
    width: Cell<u32>,
}
impl Class for View {
    type Interfaces = (IPlugView,);
}
pub fn create(shared: Arc<Shared>, bridge: Rc<Bridge>) -> *mut IPlugView {
    let mut width = bridge.width.get();
    if width == 0 {
        // As large as is comfortable on this screen.
        let (dpi, sw, sh) = unsafe { (GetDpiForSystem(), GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        width = (1200 * dpi as i32 / 96).min(sw * 8 / 10).min(sh * 7 / 10 * 16 / 9).clamp(NARROW, WIDEST) as u32;
    }
    ComWrapper::new(View { shared, bridge, window: Default::default(), width: Cell::new(width) }).to_com_ptr::<IPlugView>().map_or(std::ptr::null_mut(), |p| p.into_raw())
}
/// Keeps the panel 16 by 9, holding on to the edge that is not being dragged.
fn constrain(r: &mut ViewRect, was: (i32, i32)) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let ask = if w == was.0 && h != was.1 { h * 16 / 9 } else { w };
    let w = ask.clamp(NARROW, WIDEST);
    let h = panel::height(w as u32) as i32;
    if r.left != 0 && r.right == was.0 {
        r.left = r.right - w;
    } else {
        r.right = r.left + w;
    }
    if r.top != 0 && r.bottom == was.1 {
        r.top = r.bottom - h;
    } else {
        r.bottom = r.top + h;
    }
}
impl IPlugViewTrait for View {
    unsafe fn isPlatformTypeSupported(&self, t: FIDString) -> tresult {
        if !t.is_null() && CStr::from_ptr(t).to_bytes() == b"HWND" { kResultOk } else { kResultFalse }
    }
    unsafe fn attached(&self, parent: *mut c_void, t: FIDString) -> tresult {
        if self.isPlatformTypeSupported(t) != kResultOk || parent.is_null() || self.window.borrow().is_some() {
            return kResultFalse;
        }
        let w = Window::open(HWND(parent), self.width.get(), self.shared.clone(), self.bridge.clone());
        let r = if w.is_some() { kResultOk } else { kResultFalse };
        self.window.replace(w);
        r
    }
    unsafe fn removed(&self) -> tresult {
        if let Some(w) = self.window.take() {
            w.with(|p| p.release(true));
        }
        kResultOk
    }
    unsafe fn onWheel(&self, _: f32) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyDown(&self, _: u16, _: i16, _: i16) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyUp(&self, _: u16, _: i16, _: i16) -> tresult {
        kResultFalse
    }
    unsafe fn getSize(&self, r: *mut ViewRect) -> tresult {
        let Some(r) = r.as_mut() else { return kInvalidArgument };
        let w = self.width.get();
        *r = ViewRect { left: 0, top: 0, right: w as i32, bottom: panel::height(w) as i32 };
        kResultOk
    }
    unsafe fn onSize(&self, r: *mut ViewRect) -> tresult {
        let Some(r) = r.as_ref() else { return kInvalidArgument };
        // Whatever the host gives, fill it without stretching.
        let w = (r.right - r.left).min((r.bottom - r.top) * 16 / 9 + 1).clamp(320, WIDEST) as u32;
        self.width.set(w);
        self.bridge.width.set(w);
        let window = self.window.borrow().clone();
        if let Some(window) = window {
            window.resize(w);
        }
        kResultOk
    }
    unsafe fn onFocus(&self, _: TBool) -> tresult {
        kResultOk
    }
    unsafe fn setFrame(&self, _: *mut IPlugFrame) -> tresult {
        kResultOk
    }
    unsafe fn canResize(&self) -> tresult {
        kResultOk
    }
    unsafe fn checkSizeConstraint(&self, r: *mut ViewRect) -> tresult {
        let Some(r) = r.as_mut() else { return kInvalidArgument };
        let w = self.width.get();
        constrain(r, (w as i32, panel::height(w) as i32));
        kResultOk
    }
}
#[test]
fn stays_sixteen_by_nine() {
    let mut r = ViewRect { left: 0, top: 0, right: 1000, bottom: 700 };
    constrain(&mut r, (1200, 675));
    assert_eq!((r.right, r.bottom), (1000, 563));
    let mut r = ViewRect { left: 0, top: 0, right: 1200, bottom: 900 };
    constrain(&mut r, (1200, 675));
    assert_eq!((r.right, r.bottom), (1600, 900));
    let mut r = ViewRect { left: 100, top: 0, right: 1200, bottom: 675 };
    constrain(&mut r, (1200, 675));
    assert_eq!((r.left, r.right), (100, 1200));
}
