//! Objets COM fournis par l'hôte aux plugins : application hôte, messages, flux mémoire,
//! gestionnaire d'édition, files de paramètres, cadre de fenêtre (et boucle d'événements Linux).

use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(all(unix, not(target_os = "macos")))]
use vst3::ComRef;
use vst3::Steinberg::Vst::{
    IAttributeList, IAttributeListTrait, IComponentHandler, IComponentHandlerTrait,
    IHostApplication, IHostApplicationTrait, IMessage, IMessageTrait, IParamValueQueue,
    IParamValueQueueTrait, IParameterChanges, IParameterChangesTrait, ParamID, ParamValue,
    String128, TChar,
};
use vst3::Steinberg::{
    int32, int64, kInvalidArgument, kNoInterface, kResultFalse, kResultOk, tresult, uint32,
    FIDString, IBStream, IBStreamTrait, IPlugFrame, IPlugFrameTrait, IPlugView, ViewRect, TUID,
};
use vst3::{Class, ComPtr, ComWrapper, Interface};

fn same_iid(a: *const TUID, iid: &[u8; 16]) -> bool {
    if a.is_null() {
        return false;
    }
    let a = unsafe { &*(a as *const [u8; 16]) };
    a == iid
}

/// Copie `text` dans un String128 VST3 (UTF-16, terminé par zéro).
pub fn write_string128(dst: *mut String128, text: &str) {
    if dst.is_null() {
        return;
    }
    let dst = unsafe { &mut *dst };
    let mut n = 0;
    for (i, c) in text.encode_utf16().take(127).enumerate() {
        dst[i] = c as TChar;
        n = i + 1;
    }
    dst[n] = 0;
}

// --- Application hôte ---

pub struct HostApplication {
    pub name: String,
}

impl Class for HostApplication {
    type Interfaces = (IHostApplication,);
}

impl IHostApplicationTrait for HostApplication {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        write_string128(name, &self.name);
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        cid: *mut TUID,
        iid: *mut TUID,
        obj: *mut *mut c_void,
    ) -> tresult {
        if obj.is_null() {
            return kInvalidArgument;
        }
        *obj = std::ptr::null_mut();
        let wants = |guid: &[u8; 16]| same_iid(cid, guid) || same_iid(iid, guid);
        if wants(&IMessage::IID) {
            if let Some(p) = ComWrapper::new(Message::default()).to_com_ptr::<IMessage>() {
                *obj = p.into_raw() as *mut c_void;
                return kResultOk;
            }
        } else if wants(&IAttributeList::IID) {
            if let Some(p) =
                ComWrapper::new(AttributeList::default()).to_com_ptr::<IAttributeList>()
            {
                *obj = p.into_raw() as *mut c_void;
                return kResultOk;
            }
        }
        kNoInterface
    }
}

// --- Messages entre la partie audio et la partie interface d'un plugin ---

pub struct Message {
    id: Mutex<CString>,
    attrs: ComPtr<IAttributeList>,
}

impl Default for Message {
    fn default() -> Self {
        Self {
            id: Mutex::new(CString::default()),
            attrs: ComWrapper::new(AttributeList::default())
                .to_com_ptr::<IAttributeList>()
                .expect("interface déclarée"),
        }
    }
}

impl Class for Message {
    type Interfaces = (IMessage,);
}

impl IMessageTrait for Message {
    unsafe fn getMessageID(&self) -> FIDString {
        // Le pointeur reste valable tant que l'identifiant ne change pas.
        self.id
            .lock()
            .map(|g| g.as_ptr())
            .unwrap_or(std::ptr::null())
    }

    unsafe fn setMessageID(&self, id: FIDString) {
        if let Ok(mut g) = self.id.lock() {
            *g = if id.is_null() {
                CString::default()
            } else {
                CStr::from_ptr(id).to_owned()
            };
        }
    }

    unsafe fn getAttributes(&self) -> *mut IAttributeList {
        // Sans référence ajoutée (convention du SDK pour cet accesseur).
        self.attrs.as_ptr()
    }
}

enum Attr {
    Int(i64),
    Float(f64),
    Str(Vec<TChar>),
    Bin(Vec<u8>),
}

#[derive(Default)]
pub struct AttributeList {
    values: Mutex<HashMap<Vec<u8>, Attr>>,
}

impl Class for AttributeList {
    type Interfaces = (IAttributeList,);
}

unsafe fn key(id: *const c_char) -> Option<Vec<u8>> {
    (!id.is_null()).then(|| CStr::from_ptr(id).to_bytes().to_vec())
}

impl IAttributeListTrait for AttributeList {
    unsafe fn setInt(&self, id: *const c_char, value: int64) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        self.values.lock().unwrap().insert(k, Attr::Int(value));
        kResultOk
    }

    unsafe fn getInt(&self, id: *const c_char, value: *mut int64) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        match self.values.lock().unwrap().get(&k) {
            Some(Attr::Int(v)) if !value.is_null() => {
                *value = *v;
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn setFloat(&self, id: *const c_char, value: f64) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        self.values.lock().unwrap().insert(k, Attr::Float(value));
        kResultOk
    }

    unsafe fn getFloat(&self, id: *const c_char, value: *mut f64) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        match self.values.lock().unwrap().get(&k) {
            Some(Attr::Float(v)) if !value.is_null() => {
                *value = *v;
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn setString(&self, id: *const c_char, string: *const TChar) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        let mut v = Vec::new();
        if !string.is_null() {
            let mut p = string;
            while *p != 0 {
                v.push(*p);
                p = p.add(1);
            }
        }
        self.values.lock().unwrap().insert(k, Attr::Str(v));
        kResultOk
    }

    unsafe fn getString(
        &self,
        id: *const c_char,
        string: *mut TChar,
        size_in_bytes: uint32,
    ) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        match self.values.lock().unwrap().get(&k) {
            Some(Attr::Str(v)) if !string.is_null() && size_in_bytes >= 2 => {
                let max = (size_in_bytes as usize / 2) - 1;
                let n = v.len().min(max);
                std::ptr::copy_nonoverlapping(v.as_ptr(), string, n);
                *string.add(n) = 0;
                kResultOk
            }
            _ => kResultFalse,
        }
    }

    unsafe fn setBinary(
        &self,
        id: *const c_char,
        data: *const c_void,
        size_in_bytes: uint32,
    ) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        let v = if data.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(data as *const u8, size_in_bytes as usize).to_vec()
        };
        self.values.lock().unwrap().insert(k, Attr::Bin(v));
        kResultOk
    }

    unsafe fn getBinary(
        &self,
        id: *const c_char,
        data: *mut *const c_void,
        size_in_bytes: *mut uint32,
    ) -> tresult {
        let Some(k) = key(id) else {
            return kInvalidArgument;
        };
        match self.values.lock().unwrap().get(&k) {
            Some(Attr::Bin(v)) if !data.is_null() && !size_in_bytes.is_null() => {
                // Les données restent dans la liste tant qu'elle vit (comme dans le SDK).
                *data = v.as_ptr() as *const c_void;
                *size_in_bytes = v.len() as uint32;
                kResultOk
            }
            _ => kResultFalse,
        }
    }
}

// --- Flux mémoire (état des plugins) ---

#[derive(Default)]
pub struct MemoryStream {
    inner: Mutex<(Vec<u8>, usize)>,
}

impl MemoryStream {
    pub fn from_bytes(data: Vec<u8>) -> Self {
        Self {
            inner: Mutex::new((data, 0)),
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.inner.lock().unwrap().0.clone()
    }

    pub fn rewind(&self) {
        self.inner.lock().unwrap().1 = 0;
    }
}

impl Class for MemoryStream {
    type Interfaces = (IBStream,);
}

impl IBStreamTrait for MemoryStream {
    unsafe fn read(
        &self,
        buffer: *mut c_void,
        num_bytes: int32,
        num_bytes_read: *mut int32,
    ) -> tresult {
        let mut g = self.inner.lock().unwrap();
        let (data, pos) = &mut *g;
        let n = (num_bytes.max(0) as usize).min(data.len().saturating_sub(*pos));
        if n > 0 && !buffer.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr().add(*pos), buffer as *mut u8, n);
        }
        *pos += n;
        if !num_bytes_read.is_null() {
            *num_bytes_read = n as int32;
        }
        kResultOk
    }

    unsafe fn write(
        &self,
        buffer: *mut c_void,
        num_bytes: int32,
        num_bytes_written: *mut int32,
    ) -> tresult {
        if buffer.is_null() || num_bytes < 0 {
            return kInvalidArgument;
        }
        let mut g = self.inner.lock().unwrap();
        let (data, pos) = &mut *g;
        let n = num_bytes as usize;
        if data.len() < *pos + n {
            data.resize(*pos + n, 0);
        }
        std::ptr::copy_nonoverlapping(buffer as *const u8, data.as_mut_ptr().add(*pos), n);
        *pos += n;
        if !num_bytes_written.is_null() {
            *num_bytes_written = n as int32;
        }
        kResultOk
    }

    unsafe fn seek(&self, pos: int64, mode: int32, result: *mut int64) -> tresult {
        let mut g = self.inner.lock().unwrap();
        let (data, cur) = &mut *g;
        let base = match mode {
            0 => 0i64,
            1 => *cur as i64,
            2 => data.len() as i64,
            _ => return kInvalidArgument,
        };
        let next = base + pos;
        if next < 0 {
            return kResultFalse;
        }
        *cur = next as usize;
        if !result.is_null() {
            *result = next;
        }
        kResultOk
    }

    unsafe fn tell(&self, pos: *mut int64) -> tresult {
        if pos.is_null() {
            return kInvalidArgument;
        }
        *pos = self.inner.lock().unwrap().1 as int64;
        kResultOk
    }
}

// --- Retour des réglages faits dans la fenêtre du plugin ---

/// Modifications de paramètres en attente pour le thread audio, et drapeaux pour le thread
/// principal (état à renvoyer à l'appli, latence changée).
#[derive(Default)]
pub struct EditShared {
    pub pending: Mutex<Vec<(ParamID, ParamValue)>>,
    /// Un réglage a changé : l'état est à renvoyer à l'appli.
    pub dirty: AtomicBool,
    /// Le plugin demande un redémarrage (`restartComponent`), drapeaux VST3.
    pub restart: AtomicU32,
}

pub struct ComponentHandler {
    pub shared: Arc<EditShared>,
}

impl Class for ComponentHandler {
    type Interfaces = (IComponentHandler,);
}

impl IComponentHandlerTrait for ComponentHandler {
    unsafe fn beginEdit(&self, _id: ParamID) -> tresult {
        kResultOk
    }

    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        if let Ok(mut p) = self.shared.pending.lock() {
            if let Some(e) = p.iter_mut().find(|(pid, _)| *pid == id) {
                e.1 = value;
            } else {
                p.push((id, value));
            }
        }
        self.shared.dirty.store(true, Ordering::Release);
        kResultOk
    }

    unsafe fn endEdit(&self, _id: ParamID) -> tresult {
        self.shared.dirty.store(true, Ordering::Release);
        kResultOk
    }

    unsafe fn restartComponent(&self, flags: int32) -> tresult {
        self.shared.restart.fetch_or(flags as u32, Ordering::AcqRel);
        self.shared.dirty.store(true, Ordering::Release);
        kResultOk
    }
}

// --- Files de paramètres passées à `process` (thread audio seulement) ---

pub struct ParamQueue {
    inner: UnsafeCell<(ParamID, Vec<(int32, ParamValue)>)>,
}

impl Class for ParamQueue {
    type Interfaces = (IParamValueQueue,);
}

impl IParamValueQueueTrait for ParamQueue {
    unsafe fn getParameterId(&self) -> ParamID {
        (*self.inner.get()).0
    }

    unsafe fn getPointCount(&self) -> int32 {
        (*self.inner.get()).1.len() as int32
    }

    unsafe fn getPoint(
        &self,
        index: int32,
        sample_offset: *mut int32,
        value: *mut ParamValue,
    ) -> tresult {
        let pts = &(*self.inner.get()).1;
        let Some((o, v)) = pts.get(index.max(0) as usize).filter(|_| index >= 0) else {
            return kResultFalse;
        };
        if !sample_offset.is_null() {
            *sample_offset = *o;
        }
        if !value.is_null() {
            *value = *v;
        }
        kResultOk
    }

    unsafe fn addPoint(
        &self,
        sample_offset: int32,
        value: ParamValue,
        index: *mut int32,
    ) -> tresult {
        let pts = &mut (*self.inner.get()).1;
        if pts.len() >= pts.capacity() {
            return kResultFalse;
        }
        pts.push((sample_offset, value));
        if !index.is_null() {
            *index = pts.len() as int32 - 1;
        }
        kResultOk
    }
}

/// Liste des files de paramètres d'un bloc. Capacité fixe : aucune allocation pendant `process`.
pub struct ParamChanges {
    queues: Vec<ComWrapper<ParamQueue>>,
    used: UnsafeCell<usize>,
}

// Large : certains plugins renvoient beaucoup de valeurs (vu-mètres) et ne vérifient pas
// qu'une file leur a bien été donnée.
const MAX_PARAMS: usize = 1024;
const MAX_POINTS: usize = 64;

impl ParamChanges {
    pub fn new() -> Self {
        Self {
            queues: (0..MAX_PARAMS)
                .map(|_| {
                    ComWrapper::new(ParamQueue {
                        inner: UnsafeCell::new((0, Vec::with_capacity(MAX_POINTS))),
                    })
                })
                .collect(),
            used: UnsafeCell::new(0),
        }
    }

    /// Vide la liste (début de bloc).
    pub fn clear(&self) {
        unsafe {
            for q in &self.queues[..*self.used.get()] {
                (*q.inner.get()).1.clear();
            }
            *self.used.get() = 0;
        }
    }

    /// Ajoute une valeur au début du bloc.
    pub fn push(&self, id: ParamID, value: ParamValue) {
        unsafe {
            let mut idx = 0;
            let q = self.addParameterData(&id, &mut idx);
            if !q.is_null() {
                let q = &self.queues[idx as usize];
                let pts = &mut (*q.inner.get()).1;
                pts.clear();
                pts.push((0, value));
            }
        }
    }

    /// Dernière valeur de chaque paramètre (sortie du plugin vers son interface).
    pub fn last_values(&self, out: &mut Vec<(ParamID, ParamValue)>) {
        unsafe {
            for q in &self.queues[..*self.used.get()] {
                let (id, pts) = &*q.inner.get();
                if let Some((_, v)) = pts.last() {
                    out.push((*id, *v));
                }
            }
        }
    }
}

impl Class for ParamChanges {
    type Interfaces = (IParameterChanges,);
}

impl IParameterChangesTrait for ParamChanges {
    unsafe fn getParameterCount(&self) -> int32 {
        *self.used.get() as int32
    }

    unsafe fn getParameterData(&self, index: int32) -> *mut IParamValueQueue {
        if index < 0 || index as usize >= *self.used.get() {
            return std::ptr::null_mut();
        }
        self.queues[index as usize]
            .as_com_ref::<IParamValueQueue>()
            .map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }

    unsafe fn addParameterData(
        &self,
        id: *const ParamID,
        index: *mut int32,
    ) -> *mut IParamValueQueue {
        if id.is_null() {
            return std::ptr::null_mut();
        }
        let used = &mut *self.used.get();
        let found = self.queues[..*used]
            .iter()
            .position(|q| (*q.inner.get()).0 == *id);
        let i = match found {
            Some(i) => i,
            None if *used < self.queues.len() => {
                let q = &self.queues[*used];
                (*q.inner.get()).0 = *id;
                (*q.inner.get()).1.clear();
                *used += 1;
                *used - 1
            }
            None => return std::ptr::null_mut(),
        };
        if !index.is_null() {
            *index = i as int32;
        }
        self.queues[i]
            .as_com_ref::<IParamValueQueue>()
            .map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }
}

// --- Cadre de la fenêtre d'édition ---

/// Demandes de la vue du plugin à sa fenêtre.
#[derive(Default)]
pub struct FrameShared {
    /// Nouvelle taille demandée par le plugin (largeur, hauteur en pixels).
    pub resize: Mutex<Option<(i32, i32)>>,
}

pub struct PlugFrame {
    pub shared: Arc<FrameShared>,
    #[cfg(all(unix, not(target_os = "macos")))]
    pub run_loop: Arc<linux::RunLoopShared>,
}

impl Class for PlugFrame {
    #[cfg(all(unix, not(target_os = "macos")))]
    type Interfaces = (IPlugFrame, vst3::Steinberg::Linux::IRunLoop);
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    type Interfaces = (IPlugFrame,);
}

impl IPlugFrameTrait for PlugFrame {
    unsafe fn resizeView(&self, _view: *mut IPlugView, new_size: *mut ViewRect) -> tresult {
        if new_size.is_null() {
            return kInvalidArgument;
        }
        let r = &*new_size;
        if let Ok(mut g) = self.shared.resize.lock() {
            *g = Some((r.right - r.left, r.bottom - r.top));
        }
        kResultOk
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub mod linux {
    //! Boucle d'événements prêtée aux plugins sous Linux (descripteurs à surveiller et minuteries),
    //! tournée par la boucle de fenêtres de l'hôte.
    use super::*;
    use std::time::{Duration, Instant};
    use vst3::Steinberg::Linux::{
        FileDescriptor, IEventHandler, IEventHandlerTrait, IRunLoopTrait, ITimerHandler,
        ITimerHandlerTrait, TimerInterval,
    };

    #[derive(Default)]
    pub struct RunLoopShared {
        handlers: Mutex<Vec<(ComPtr<IEventHandler>, FileDescriptor)>>,
        timers: Mutex<Vec<(ComPtr<ITimerHandler>, Duration, Instant)>>,
    }

    unsafe impl Send for RunLoopShared {}
    unsafe impl Sync for RunLoopShared {}

    impl RunLoopShared {
        /// Appelle les gestionnaires prêts (à appeler souvent depuis le thread des fenêtres).
        pub fn pump(&self) {
            let handlers: Vec<_> = self
                .handlers
                .lock()
                .unwrap()
                .iter()
                .map(|(h, fd)| (h.clone(), *fd))
                .collect();
            for (h, fd) in handlers {
                let mut p = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                if unsafe { libc::poll(&mut p, 1, 0) } > 0 && p.revents != 0 {
                    unsafe { h.onFDIsSet(fd) };
                }
            }
            let now = Instant::now();
            let due: Vec<_> = {
                let mut t = self.timers.lock().unwrap();
                t.iter_mut()
                    .filter(|(_, _, next)| *next <= now)
                    .map(|(h, every, next)| {
                        *next = now + *every;
                        h.clone()
                    })
                    .collect()
            };
            for h in due {
                unsafe { h.onTimer() };
            }
        }
    }

    impl IRunLoopTrait for PlugFrame {
        unsafe fn registerEventHandler(
            &self,
            handler: *mut IEventHandler,
            fd: FileDescriptor,
        ) -> tresult {
            // Pointeur prêté : on prend notre propre référence.
            let Some(h) = ComRef::from_raw(handler).map(|r| r.to_com_ptr()) else {
                return kInvalidArgument;
            };
            self.run_loop.handlers.lock().unwrap().push((h, fd));
            kResultOk
        }

        unsafe fn unregisterEventHandler(&self, handler: *mut IEventHandler) -> tresult {
            self.run_loop
                .handlers
                .lock()
                .unwrap()
                .retain(|(h, _)| h.as_ptr() != handler);
            kResultOk
        }

        unsafe fn registerTimer(&self, handler: *mut ITimerHandler, ms: TimerInterval) -> tresult {
            let Some(h) = ComRef::from_raw(handler).map(|r| r.to_com_ptr()) else {
                return kInvalidArgument;
            };
            let every = Duration::from_millis(ms.max(1));
            self.run_loop
                .timers
                .lock()
                .unwrap()
                .push((h, every, Instant::now() + every));
            kResultOk
        }

        unsafe fn unregisterTimer(&self, handler: *mut ITimerHandler) -> tresult {
            self.run_loop
                .timers
                .lock()
                .unwrap()
                .retain(|(h, _, _)| h.as_ptr() != handler);
            kResultOk
        }
    }
}
