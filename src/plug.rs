//! The VST3 side: one object that is processor and controller, plus the factory that makes it.
//! Follows the gain example of vst3-rs 0.3.0 (MIT).
#![allow(non_upper_case_globals, non_snake_case)]
use crate::{
    engine::{Engine, Shared, Transport},
    params::{self, *},
    take, view,
};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_char, c_void, CString},
    rc::Rc,
    sync::{
        atomic::{AtomicI32, Ordering::Relaxed},
        Arc, Mutex,
    },
};
use vst3::{uid, Class, ComPtr, ComRef, ComWrapper, Steinberg::Vst::*, Steinberg::*};

const NAME: &str = "Miditar";

fn narrow(src: &str, dst: &mut [c_char]) {
    let s = CString::new(src).unwrap_or_default();
    dst.fill(0);
    let most = dst.len() - 1;
    for (s, d) in s.as_bytes().iter().zip(&mut dst[..most]) {
        *d = *s as c_char;
    }
}
fn wide(src: &str, dst: &mut [TChar]) {
    dst.fill(0);
    let most = dst.len() - 1;
    for (s, d) in src.encode_utf16().zip(&mut dst[..most]) {
        *d = s as TChar;
    }
}

/// The way back to the host for knob moves made in the panel. Only used on the window thread.
#[derive(Default)]
pub struct Bridge {
    client: RefCell<Option<ComPtr<IComponentHandler>>>,
    /// Width the window had last, so it opens again the way it was left.
    pub width: Cell<u32>,
}
impl Bridge {
    fn client(&self) -> Option<ComPtr<IComponentHandler>> {
        self.client.borrow().clone()
    }
    pub fn begin(&self, i: usize) {
        if let Some(c) = self.client() {
            unsafe { c.beginEdit(PARAMS[i].id) };
        }
    }
    pub fn set(&self, i: usize, v: f64) {
        if let Some(c) = self.client() {
            unsafe { c.performEdit(PARAMS[i].id, v) };
        }
    }
    pub fn end(&self, i: usize) {
        if let Some(c) = self.client() {
            unsafe { c.endEdit(PARAMS[i].id) };
        }
    }
}

/// What only the audio thread touches.
struct Audio {
    engine: Box<Engine>,
    moved: u32,
    knobs: [f64; COUNT],
}
struct Plugin {
    shared: Arc<Shared>,
    bridge: Rc<Bridge>,
    channels: AtomicI32,
    audio: Mutex<Audio>,
}
impl Class for Plugin {
    type Interfaces = (IComponent, IAudioProcessor, IEditController, IProcessContextRequirements);
}
impl Plugin {
    const CID: TUID = uid(0x6A1D7E52, 0x3B8C4F0A, 0x9E27C5B4, 0x4D495431);
    fn new() -> Self {
        Self { shared: Default::default(), bridge: Default::default(), channels: AtomicI32::new(2), audio: Mutex::new(Audio { engine: Engine::new(48000.), moved: 0, knobs: [f64::NAN; COUNT] }) }
    }
}
impl Audio {
    /// Takes over knobs that were moved in the panel or by the host outside of processing.
    fn catch_up(&mut self, shared: &Shared) {
        let moved = shared.moved.load(Relaxed);
        if moved != self.moved {
            self.moved = moved;
            for (i, v) in shared.knobs().into_iter().enumerate() {
                self.set(i, v);
            }
        }
    }
    fn set(&mut self, i: usize, v: f64) {
        if self.knobs[i] != v {
            self.knobs[i] = v;
            self.engine.set(i, v);
        }
    }
}
impl IPluginBaseTrait for Plugin {
    unsafe fn initialize(&self, _: *mut FUnknown) -> tresult {
        kResultOk
    }
    unsafe fn terminate(&self) -> tresult {
        let old = self.bridge.client.take();
        drop(old);
        kResultOk
    }
}
impl IComponentTrait for Plugin {
    unsafe fn getControllerClassId(&self, _: *mut TUID) -> tresult {
        kResultFalse
    }
    unsafe fn setIoMode(&self, _: IoMode) -> tresult {
        kResultOk
    }
    unsafe fn getBusCount(&self, media: MediaType, dir: BusDirection) -> i32 {
        match media as MediaTypes {
            MediaTypes_::kAudio => 1,
            MediaTypes_::kEvent => (dir as BusDirections == BusDirections_::kOutput) as i32,
            _ => 0,
        }
    }
    unsafe fn getBusInfo(&self, media: MediaType, dir: BusDirection, index: i32, bus: *mut BusInfo) -> tresult {
        let Some(bus) = bus.as_mut() else { return kInvalidArgument };
        let out = dir as BusDirections == BusDirections_::kOutput;
        if index != 0 {
            return kInvalidArgument;
        }
        let (channels, name) = match media as MediaTypes {
            MediaTypes_::kAudio if out => (2, "Output"),
            MediaTypes_::kAudio => (self.channels.load(Relaxed), "Guitar"),
            MediaTypes_::kEvent if out => (16, "MIDI out"),
            _ => return kInvalidArgument,
        };
        bus.mediaType = media;
        bus.direction = dir;
        bus.channelCount = channels;
        bus.busType = BusTypes_::kMain as BusType;
        bus.flags = BusInfo_::BusFlags_::kDefaultActive as u32;
        wide(name, &mut bus.name);
        kResultOk
    }
    unsafe fn getRoutingInfo(&self, _: *mut RoutingInfo, _: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }
    unsafe fn activateBus(&self, _: MediaType, _: BusDirection, _: i32, _: TBool) -> tresult {
        kResultOk
    }
    unsafe fn setActive(&self, state: TBool) -> tresult {
        if let Ok(mut a) = self.audio.lock() {
            if state == 0 {
                a.engine.stop();
                a.engine.sync(&self.shared);
            } else {
                a.engine.restart();
            }
        }
        kResultOk
    }
    unsafe fn setState(&self, p: *mut IBStream) -> tresult {
        let Some(s) = ComRef::from_raw(p) else { return kInvalidArgument };
        let mut data = vec![];
        let mut buf = vec![0u8; 1 << 16];
        let mut ask = buf.len();
        // Some hosts refuse to read past the end instead of giving what is left, so ask for less and less.
        while ask > 0 && data.len() < 1 << 26 {
            let mut got = 0;
            let r = s.read(buf.as_mut_ptr().cast(), ask as i32, &mut got);
            if r != kResultOk || got <= 0 || got as usize > ask {
                ask /= 2;
                continue;
            }
            data.extend_from_slice(&buf[..got as usize]);
        }
        let Some((knobs, take)) = take::decode(&data) else { return kResultFalse };
        self.shared.replace(knobs, take);
        kResultOk
    }
    unsafe fn getState(&self, p: *mut IBStream) -> tresult {
        let Some(s) = ComRef::from_raw(p) else { return kInvalidArgument };
        let take = self.shared.board().take.clone();
        let mut d = take::encode(&self.shared.knobs(), &take);
        let mut done = 0;
        while done < d.len() {
            let mut n = 0;
            if s.write(d[done..].as_mut_ptr().cast(), (d.len() - done) as i32, &mut n) != kResultOk || n <= 0 {
                return kResultFalse;
            }
            done += n as usize;
        }
        kResultOk
    }
}
impl IAudioProcessorTrait for Plugin {
    unsafe fn setBusArrangements(&self, ins: *mut SpeakerArrangement, n: i32, outs: *mut SpeakerArrangement, m: i32) -> tresult {
        if n != 1 || m != 1 || ins.is_null() || outs.is_null() {
            return kResultFalse;
        }
        if (*ins != SpeakerArr::kMono && *ins != SpeakerArr::kStereo) || *outs != SpeakerArr::kStereo {
            return kResultFalse;
        }
        self.channels.store(if *ins == SpeakerArr::kMono { 1 } else { 2 }, Relaxed);
        kResultTrue
    }
    unsafe fn getBusArrangement(&self, dir: BusDirection, index: i32, arr: *mut SpeakerArrangement) -> tresult {
        if index != 0 || arr.is_null() {
            return kInvalidArgument;
        }
        let mono = dir as BusDirections == BusDirections_::kInput && self.channels.load(Relaxed) == 1;
        *arr = if mono { SpeakerArr::kMono } else { SpeakerArr::kStereo };
        kResultOk
    }
    unsafe fn canProcessSampleSize(&self, size: i32) -> tresult {
        if size as SymbolicSampleSizes == SymbolicSampleSizes_::kSample32 { kResultOk } else { kResultFalse }
    }
    unsafe fn getLatencySamples(&self) -> u32 {
        0
    }
    unsafe fn setupProcessing(&self, s: *mut ProcessSetup) -> tresult {
        let Some(s) = s.as_ref() else { return kInvalidArgument };
        if s.symbolicSampleSize != 0 || !(s.sampleRate.is_finite() && s.sampleRate > 0.) {
            return kResultFalse;
        }
        let Ok(mut a) = self.audio.lock() else { return kResultFalse };
        // No interface runs outside of this, but hosts ask.
        let rate = s.sampleRate.clamp(16000., 768000.);
        if a.engine.rate != rate {
            a.engine.rate = rate;
            a.engine.restart();
        }
        kResultOk
    }
    unsafe fn setProcessing(&self, _: TBool) -> tresult {
        kResultOk
    }
    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        let Some(d) = data.as_ref() else { return kInvalidArgument };
        if d.symbolicSampleSize != 0 || d.numSamples < 0 {
            return kResultFalse;
        }
        let Ok(mut a) = self.audio.try_lock() else { return kResultFalse };
        a.catch_up(&self.shared);
        let frames = d.numSamples as usize;
        let mut t = Transport::default();
        if let Some(c) = d.processContext.as_ref() {
            t.playing = c.state & 2 != 0;
            if c.state & 1024 != 0 && (10.0..=999.).contains(&c.tempo) {
                t.tempo = c.tempo;
            }
            if c.state & 512 != 0 && c.projectTimeMusic.is_finite() {
                t.beat = Some(c.projectTimeMusic);
            }
            if c.state & 8192 != 0 && (1..=32).contains(&c.timeSigNumerator) && (1..=32).contains(&c.timeSigDenominator) {
                t.bar = c.timeSigNumerator as f64 * 4. / c.timeSigDenominator as f64;
            }
        }
        // Automation: every parameter has a list of points. Walk them all together, oldest first.
        let mut lists: [Option<(ComRef<IParamValueQueue>, i32, i32)>; COUNT] = [None; COUNT];
        let mut due = [(i32::MAX, 0f64); COUNT];
        if let Some(changes) = ComRef::from_raw(d.inputParameterChanges) {
            for k in 0..changes.getParameterCount() {
                let Some(q) = ComRef::from_raw(changes.getParameterData(k)) else { continue };
                if let Some(i) = params::index(q.getParameterId()) {
                    let mut l = (q, 0, q.getPointCount());
                    due[i] = next(&mut l);
                    lists[i] = Some(l);
                }
            }
        }
        let mut soon = due.iter().map(|p| p.0).min().unwrap();
        a.engine.transport(t, frames);
        let events = ComRef::from_raw(d.outputEvents);
        let bus = |n: i32, p: *mut AudioBusBuffers| if n > 0 { p.as_mut() } else { None };
        let channel = |b: &AudioBusBuffers, c: usize| {
            let list = b.__field0.channelBuffers32;
            if list.is_null() || c as i32 >= b.numChannels { std::ptr::null_mut() } else { *list.add(c) }
        };
        let (mut left, mut right) = (std::ptr::null_mut::<f32>(), std::ptr::null_mut::<f32>());
        if let Some(b) = bus(d.numInputs, d.inputs) {
            left = channel(b, 0);
            right = channel(b, 1);
            if right.is_null() {
                right = left;
            }
        }
        let output = bus(d.numOutputs, d.outputs);
        let (mut to_l, mut to_r) = (std::ptr::null_mut::<f32>(), std::ptr::null_mut::<f32>());
        if let Some(b) = &output {
            to_l = channel(b, 0);
            to_r = channel(b, 1);
        }
        let mut quiet = 3u64;
        for i in 0..frames.max(1) {
            while soon <= i as i32 || (frames == 0 && soon != i32::MAX) {
                for k in 0..COUNT {
                    if due[k].0 == soon {
                        let v = due[k].1.clamp(0., 1.);
                        a.set(k, v);
                        self.shared.set(k, v);
                        due[k] = lists[k].as_mut().map_or((i32::MAX, 0.), |l| next(l));
                    }
                }
                soon = due.iter().map(|p| p.0).min().unwrap();
            }
            if frames == 0 {
                break;
            }
            let read = |p: *mut f32| if p.is_null() { 0. } else { *p.add(i) };
            let (l, r) = (read(left), read(right));
            let clean = |v: f32| if v.is_finite() { v } else { 0. };
            let (l, r) = a.engine.sample(clean(l), clean(r), |m| {
                let Some(list) = events else { return };
                let mut e: Event = std::mem::zeroed();
                e.sampleOffset = i as i32;
                if m.vel > 0 {
                    e.r#type = Event_::EventTypes_::kNoteOnEvent as u16;
                    e.__field0.noteOn.channel = m.string as i16;
                    e.__field0.noteOn.pitch = m.pitch as i16;
                    e.__field0.noteOn.velocity = m.vel as f32 / 127.;
                    e.__field0.noteOn.noteId = -1;
                } else {
                    e.r#type = Event_::EventTypes_::kNoteOffEvent as u16;
                    e.__field0.noteOff.channel = m.string as i16;
                    e.__field0.noteOff.pitch = m.pitch as i16;
                    e.__field0.noteOff.noteId = -1;
                }
                list.addEvent(&mut e);
            });
            if !to_l.is_null() {
                *to_l.add(i) = l;
            }
            if !to_r.is_null() {
                *to_r.add(i) = r;
            }
            quiet &= !((l != 0.) as u64 | ((r != 0.) as u64) << 1);
        }
        if let Some(b) = output {
            b.silenceFlags = quiet;
        }
        a.engine.sync(&self.shared);
        kResultOk
    }
    unsafe fn getTailSamples(&self) -> u32 {
        0
    }
}
/// The next usable point of an automation list, or never.
unsafe fn next(l: &mut (ComRef<IParamValueQueue>, i32, i32)) -> (i32, f64) {
    while l.1 < l.2 {
        let (mut at, mut v) = (0, 0.);
        l.1 += 1;
        if l.0.getPoint(l.1 - 1, &mut at, &mut v) == kResultOk && v.is_finite() {
            return (at.max(0), v);
        }
    }
    (i32::MAX, 0.)
}
impl IProcessContextRequirementsTrait for Plugin {
    unsafe fn getProcessContextRequirements(&self) -> u32 {
        // Song position, tempo, time signature, playing or not.
        4 | 64 | 128 | 1024
    }
}
impl IEditControllerTrait for Plugin {
    unsafe fn setComponentState(&self, _: *mut IBStream) -> tresult {
        // Same object: setState already has it.
        kResultOk
    }
    unsafe fn setState(&self, s: *mut IBStream) -> tresult {
        IComponentTrait::setState(self, s)
    }
    unsafe fn getState(&self, s: *mut IBStream) -> tresult {
        IComponentTrait::getState(self, s)
    }
    unsafe fn getParameterCount(&self) -> i32 {
        COUNT as i32
    }
    unsafe fn getParameterInfo(&self, i: i32, out: *mut ParameterInfo) -> tresult {
        let (Some(p), Some(b)) = (PARAMS.get(i as usize), out.as_mut()) else { return kInvalidArgument };
        b.id = p.id;
        wide(p.name, &mut b.title);
        wide(p.name, &mut b.shortTitle);
        wide(p.units, &mut b.units);
        b.stepCount = p.steps;
        b.defaultNormalizedValue = p.default;
        b.unitId = 0;
        b.flags = ParameterInfo_::ParameterFlags_::kCanAutomate as i32;
        if p.steps > 1 {
            b.flags |= ParameterInfo_::ParameterFlags_::kIsList as i32;
        }
        kResultOk
    }
    unsafe fn getParamStringByValue(&self, id: u32, n: f64, s: *mut String128) -> tresult {
        let (Some(i), Some(s)) = (params::index(id), s.as_mut()) else { return kInvalidArgument };
        if !n.is_finite() {
            return kInvalidArgument;
        }
        let mut t = params::text(i, n.clamp(0., 1.));
        // The host adds the unit itself.
        if !PARAMS[i].units.is_empty() {
            t = t.trim_end_matches(PARAMS[i].units).trim_end().into();
        }
        wide(&t, s);
        kResultOk
    }
    unsafe fn getParamValueByString(&self, id: u32, s: *mut TChar, n: *mut f64) -> tresult {
        let Some(i) = params::index(id) else { return kInvalidArgument };
        if s.is_null() || n.is_null() {
            return kInvalidArgument;
        }
        let len = (0..128).take_while(|&k| *s.add(k) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(s.cast(), len));
        let Some(v) = params::parse(i, &text) else { return kResultFalse };
        *n = v;
        kResultOk
    }
    unsafe fn normalizedParamToPlain(&self, id: u32, n: f64) -> f64 {
        params::index(id).map_or(0., |i| if PARAMS[i].steps > 0 { params::step(i, n) as f64 } else { n.clamp(0., 1.) })
    }
    unsafe fn plainParamToNormalized(&self, id: u32, v: f64) -> f64 {
        params::index(id).map_or(0., |i| (v / PARAMS[i].steps.max(1) as f64).clamp(0., 1.))
    }
    unsafe fn getParamNormalized(&self, id: u32) -> f64 {
        params::index(id).map_or(0., |i| self.shared.get(i))
    }
    unsafe fn setParamNormalized(&self, id: u32, n: f64) -> tresult {
        let Some(i) = params::index(id) else { return kInvalidArgument };
        if !n.is_finite() {
            return kInvalidArgument;
        }
        self.shared.set(i, n);
        kResultOk
    }
    unsafe fn setComponentHandler(&self, h: *mut IComponentHandler) -> tresult {
        let old = self.bridge.client.replace(ComRef::from_raw(h).map(|h| h.to_com_ptr()));
        drop(old);
        kResultOk
    }
    unsafe fn createView(&self, _: *const c_char) -> *mut IPlugView {
        view::create(self.shared.clone(), self.bridge.clone())
    }
}

struct Factory;
impl Class for Factory {
    type Interfaces = (IPluginFactory2,);
}
impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> tresult {
        let Some(i) = info.as_mut() else { return kInvalidArgument };
        narrow(NAME, &mut i.vendor);
        narrow(crate::update::PAGE, &mut i.url);
        narrow("", &mut i.email);
        i.flags = PFactoryInfo_::FactoryFlags_::kUnicode as i32;
        kResultOk
    }
    unsafe fn countClasses(&self) -> i32 {
        1
    }
    unsafe fn getClassInfo(&self, index: i32, info: *mut PClassInfo) -> tresult {
        let Some(i) = info.as_mut().filter(|_| index == 0) else { return kInvalidArgument };
        i.cid = Plugin::CID;
        i.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        narrow("Audio Module Class", &mut i.category);
        narrow(NAME, &mut i.name);
        kResultOk
    }
    unsafe fn createInstance(&self, cid: FIDString, iid: FIDString, obj: *mut *mut c_void) -> tresult {
        if cid.is_null() || iid.is_null() || obj.is_null() || *(cid as *const TUID) != Plugin::CID {
            return kInvalidArgument;
        }
        let Some(p) = ComWrapper::new(Plugin::new()).to_com_ptr::<FUnknown>() else { return kResultFalse };
        let p = p.as_ptr();
        ((*(*p).vtbl).queryInterface)(p, iid as *mut TUID, obj)
    }
}
impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, index: i32, info: *mut PClassInfo2) -> tresult {
        let Some(i) = info.as_mut().filter(|_| index == 0) else { return kInvalidArgument };
        i.cid = Plugin::CID;
        i.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        narrow("Audio Module Class", &mut i.category);
        narrow(NAME, &mut i.name);
        i.classFlags = 0;
        narrow("Fx|Analyzer", &mut i.subCategories);
        narrow(NAME, &mut i.vendor);
        narrow(concat!(env!("CARGO_PKG_VERSION"), ".", env!("MIDITAR_BUILD")), &mut i.version);
        narrow("VST 3.7", &mut i.sdkVersion);
        kResultOk
    }
}
#[no_mangle]
extern "system" fn InitDll() -> bool {
    true
}
#[no_mangle]
extern "system" fn ExitDll() -> bool {
    true
}
#[no_mangle]
extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory).to_com_ptr::<IPluginFactory>().map_or(std::ptr::null_mut(), |f| f.into_raw())
}

#[test]
fn passes_audio_and_keeps_instances_apart() {
    unsafe {
        let (a, b) = (Plugin::new(), Plugin::new());
        a.setParamNormalized(PARAMS[MASTER].id, 0.);
        assert_eq!(b.getParamNormalized(PARAMS[MASTER].id), PARAMS[MASTER].default);
        // Gate off, so the level is only up to the master.
        b.setParamNormalized(PARAMS[GATE].id, 0.);
        let play = |p: &Plugin| {
            let mut l: Vec<f32> = (0..512).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
            let was = l.clone();
            let mut r = l.clone();
            let mut ch = [l.as_mut_ptr(), r.as_mut_ptr()];
            let mut input: AudioBusBuffers = std::mem::zeroed();
            input.numChannels = 2;
            input.__field0.channelBuffers32 = ch.as_mut_ptr();
            let mut output = input;
            let mut d: ProcessData = std::mem::zeroed();
            (d.numInputs, d.numOutputs, d.inputs, d.outputs) = (1, 1, &mut input, &mut output);
            for _ in 0..40 {
                l.copy_from_slice(&was);
                r.copy_from_slice(&was);
                d.numSamples = 512;
                assert_eq!(p.process(&mut d), kResultOk);
            }
            d.numSamples = 0;
            assert_eq!(p.process(&mut d), kResultOk);
            (was, l)
        };
        let (_, out) = play(&a);
        assert!(out.iter().all(|v| v.abs() < 1e-4));
        let (was, out) = play(&b);
        assert!(was.iter().zip(&out).all(|(a, b)| (a - b).abs() < 1e-3));
    }
}
