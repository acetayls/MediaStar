//! Une instance de plugin VST3 : création, réglage des bus, état, et traitement du son.
//!
//! Deux moitiés : [`Instance`] reste sur le thread principal de l'hôte (état, interface),
//! [`Processor`] part sur le thread audio. Toutes deux pointent sur les mêmes objets COM.

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use vst3::Steinberg::Vst::{
    AudioBusBuffers, AudioBusBuffers__type0, BusInfo, IAudioProcessor, IAudioProcessorTrait,
    IComponent, IComponentHandler, IComponentTrait, IConnectionPoint, IConnectionPointTrait,
    IEditController, IEditControllerTrait, IParameterChanges, ParamID, ParamValue, ProcessContext,
    ProcessData, ProcessSetup, SpeakerArrangement,
};
use vst3::Steinberg::{
    kResultOk, kResultTrue, FUnknown, IBStream, IPlugView, IPluginBaseTrait, IPluginFactoryTrait,
    TUID,
};
use vst3::{ComPtr, ComWrapper, Interface};

use crate::com::{ComponentHandler, EditShared, MemoryStream, ParamChanges};
use crate::module::{cid_from_hex, Module};
use crate::protocol::SlotState;

const K_AUDIO: i32 = 0;
const K_INPUT: i32 = 0;
const K_OUTPUT: i32 = 1;
const K_STEREO: SpeakerArrangement = 3;
const K_MONO: SpeakerArrangement = 1;

/// Moitié « thread principal » d'un plugin.
pub struct Instance {
    pub name: String,
    component: ComPtr<IComponent>,
    processor: ComPtr<IAudioProcessor>,
    controller: Option<ComPtr<IEditController>>,
    /// La partie interface est un objet à part (à terminer séparément).
    separate: bool,
    connections: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
    pub edit: Arc<EditShared>,
    _handler: ComWrapper<ComponentHandler>,
    /// Valeurs que la partie audio renvoie à l'interface (vu-mètres du plugin…).
    pub out_values: Arc<Mutex<Vec<(ParamID, ParamValue)>>>,
    _module: Arc<Module>,
}

// Les objets COM d'un plugin sont faits pour être appelés depuis plusieurs threads
// (audio d'un côté, interface de l'autre), selon les règles du SDK.
unsafe impl Send for Instance {}

/// Moitié « thread audio » d'un plugin.
pub struct Processor {
    processor: ComPtr<IAudioProcessor>,
    /// Canaux de chaque bus d'entrée et de sortie (le bus 0 est le principal).
    in_channels: Vec<i32>,
    out_channels: Vec<i32>,
    in_buf: Vec<Vec<f32>>,
    out_buf: Vec<Vec<f32>>,
    in_ptrs: Vec<*mut f32>,
    out_ptrs: Vec<*mut f32>,
    in_abb: Vec<AudioBusBuffers>,
    out_abb: Vec<AudioBusBuffers>,
    params_in: ComWrapper<ParamChanges>,
    params_out: ComWrapper<ParamChanges>,
    edit: Arc<EditShared>,
    out_values: Arc<Mutex<Vec<(ParamID, ParamValue)>>>,
    scratch_values: Vec<(ParamID, ParamValue)>,
    ctx: ProcessContext,
    max_block: usize,
}

unsafe impl Send for Processor {}

fn channels_of(arr: SpeakerArrangement) -> i32 {
    arr.count_ones() as i32
}

unsafe fn bus_infos(component: &ComPtr<IComponent>, dir: i32) -> Vec<BusInfo> {
    let n = component.getBusCount(K_AUDIO, dir).max(0);
    (0..n)
        .map(|i| {
            let mut info = std::mem::zeroed::<BusInfo>();
            component.getBusInfo(K_AUDIO, dir, i, &mut info);
            info
        })
        .collect()
}

fn decode(b64: &str) -> Option<Vec<u8>> {
    if b64.is_empty() {
        return None;
    }
    base64::engine::general_purpose::STANDARD.decode(b64).ok()
}

fn encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn stream(bytes: Vec<u8>) -> (ComWrapper<MemoryStream>, ComPtr<IBStream>) {
    let s = ComWrapper::new(MemoryStream::from_bytes(bytes));
    let p = s.to_com_ptr::<IBStream>().expect("interface déclarée");
    (s, p)
}

impl Instance {
    /// Crée le plugin `cid` du fichier `module`, prêt à traiter du stéréo.
    pub fn create(
        module: Arc<Module>,
        cid_hex: &str,
        name: &str,
        host: &ComPtr<FUnknown>,
        sample_rate: f64,
        max_block: usize,
    ) -> Result<(Instance, Processor, u32), String> {
        let cid: TUID = cid_from_hex(cid_hex).ok_or("identifiant de plugin invalide")?;
        unsafe {
            let factory = module.factory();
            let mut obj = std::ptr::null_mut();
            if factory.createInstance(cid.as_ptr(), IComponent::IID.as_ptr() as *const _, &mut obj)
                != kResultOk
                || obj.is_null()
            {
                return Err("le plugin n'a pas pu être créé".into());
            }
            let component =
                ComPtr::<IComponent>::from_raw(obj as *mut IComponent).ok_or("plugin vide")?;
            if component.initialize(host.as_ptr()) != kResultOk {
                return Err("le plugin refuse de s'initialiser".into());
            }
            let Some(processor) = component.cast::<IAudioProcessor>() else {
                component.terminate();
                return Err("ce plugin ne traite pas de son".into());
            };

            // Partie interface : dans le même objet, ou une classe à créer à part.
            let mut separate = false;
            let controller = match component.cast::<IEditController>() {
                Some(c) => Some(c),
                None => {
                    let mut ccid: TUID = [0; 16];
                    if component.getControllerClassId(&mut ccid) == kResultOk
                        && ccid.iter().any(|b| *b != 0)
                    {
                        let mut obj = std::ptr::null_mut();
                        if factory.createInstance(
                            ccid.as_ptr(),
                            IEditController::IID.as_ptr() as *const _,
                            &mut obj,
                        ) == kResultOk
                            && !obj.is_null()
                        {
                            let c =
                                ComPtr::<IEditController>::from_raw(obj as *mut IEditController);
                            if let Some(c) = &c {
                                if c.initialize(host.as_ptr()) != kResultOk {
                                    c.terminate();
                                }
                            }
                            separate = c.is_some();
                            c
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
            };

            let edit = Arc::new(EditShared::default());
            let handler = ComWrapper::new(ComponentHandler {
                shared: edit.clone(),
            });
            let mut connections = None;
            if let Some(c) = &controller {
                if let Some(h) = handler.to_com_ptr::<IComponentHandler>() {
                    c.setComponentHandler(h.as_ptr());
                }
                if separate {
                    if let (Some(a), Some(b)) = (
                        component.cast::<IConnectionPoint>(),
                        c.cast::<IConnectionPoint>(),
                    ) {
                        a.connect(b.as_ptr());
                        b.connect(a.as_ptr());
                        connections = Some((a, b));
                    }
                }
            }

            // Bus : principal actif en stéréo (ou mono si le plugin l'impose), les autres coupés.
            let ins = bus_infos(&component, K_INPUT);
            let outs = bus_infos(&component, K_OUTPUT);
            if outs.is_empty() {
                Self::teardown(&component, &controller, separate, &connections);
                return Err("ce plugin n'a pas de sortie audio".into());
            }
            for (i, _) in ins.iter().enumerate() {
                component.activateBus(K_AUDIO, K_INPUT, i as i32, (i == 0) as u8);
            }
            for (i, _) in outs.iter().enumerate() {
                component.activateBus(K_AUDIO, K_OUTPUT, i as i32, (i == 0) as u8);
            }
            let mut in_arr: Vec<SpeakerArrangement> = (0..ins.len())
                .map(|i| arrangement(&processor, K_INPUT, i))
                .collect();
            let mut out_arr: Vec<SpeakerArrangement> = (0..outs.len())
                .map(|i| arrangement(&processor, K_OUTPUT, i))
                .collect();
            if let Some(a) = in_arr.first_mut() {
                *a = K_STEREO;
            }
            out_arr[0] = K_STEREO;
            let ok = processor.setBusArrangements(
                in_arr.as_mut_ptr(),
                in_arr.len() as i32,
                out_arr.as_mut_ptr(),
                out_arr.len() as i32,
            ) == kResultTrue;
            if !ok {
                // Le plugin garde sa configuration (souvent mono) : on lit ce qu'il a choisi.
                in_arr = (0..ins.len())
                    .map(|i| arrangement(&processor, K_INPUT, i))
                    .collect();
                out_arr = (0..outs.len())
                    .map(|i| arrangement(&processor, K_OUTPUT, i))
                    .collect();
                if out_arr[0] == 0 {
                    out_arr[0] = K_MONO;
                }
            }

            let mut setup = ProcessSetup {
                processMode: 0,        // temps réel
                symbolicSampleSize: 0, // 32 bits flottants
                maxSamplesPerBlock: max_block as i32,
                sampleRate: sample_rate,
            };
            if processor.setupProcessing(&mut setup) != kResultOk {
                Self::teardown(&component, &controller, separate, &connections);
                return Err("le plugin refuse cette fréquence ou cette taille de bloc".into());
            }
            if component.setActive(1) != kResultOk {
                Self::teardown(&component, &controller, separate, &connections);
                return Err("le plugin refuse de s'activer".into());
            }
            let latency = processor.getLatencySamples();

            let out_values = Arc::new(Mutex::new(Vec::new()));
            let in_channels: Vec<i32> = in_arr.iter().map(|a| channels_of(*a)).collect();
            let out_channels: Vec<i32> = out_arr
                .iter()
                .map(|a| channels_of(*a).max(if a == &out_arr[0] { 1 } else { 0 }))
                .collect();
            let mut ctx = std::mem::zeroed::<ProcessContext>();
            ctx.sampleRate = sample_rate;
            ctx.tempo = 120.0;
            ctx.timeSigNumerator = 4;
            ctx.timeSigDenominator = 4;
            ctx.state = 1024 | 8192; // tempo et signature valides
            let proc = Processor::new(
                processor.clone(),
                in_channels,
                out_channels,
                max_block,
                edit.clone(),
                out_values.clone(),
                ctx,
            );
            let inst = Instance {
                name: name.to_string(),
                component,
                processor,
                controller,
                separate,
                connections,
                edit,
                _handler: handler,
                out_values,
                _module: module,
            };
            Ok((inst, proc, latency))
        }
    }

    unsafe fn teardown(
        component: &ComPtr<IComponent>,
        controller: &Option<ComPtr<IEditController>>,
        separate: bool,
        connections: &Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
    ) {
        if let Some((a, b)) = connections {
            a.disconnect(b.as_ptr());
            b.disconnect(a.as_ptr());
        }
        if let Some(c) = controller {
            c.setComponentHandler(std::ptr::null_mut());
            if separate {
                c.terminate();
            }
        }
        component.terminate();
    }

    /// Remet l'état enregistré (préréglage) dans le plugin.
    pub fn set_state(&self, state: &SlotState) {
        unsafe {
            if let Some(bytes) = decode(&state.component) {
                let (s, p) = stream(bytes);
                self.component.setState(p.as_ptr());
                if let Some(c) = &self.controller {
                    s.rewind();
                    c.setComponentState(p.as_ptr());
                }
            } else {
                self.sync_controller();
            }
            if let (Some(c), Some(bytes)) = (&self.controller, decode(&state.controller)) {
                let (_s, p) = stream(bytes);
                c.setState(p.as_ptr());
            }
        }
    }

    /// Sans état enregistré : l'interface reprend les réglages de la partie audio.
    fn sync_controller(&self) {
        let Some(c) = &self.controller else { return };
        unsafe {
            let (s, p) = stream(Vec::new());
            if self.component.getState(p.as_ptr()) == kResultOk {
                s.rewind();
                c.setComponentState(p.as_ptr());
            }
        }
    }

    /// État actuel, à enregistrer dans le projet.
    pub fn state(&self) -> SlotState {
        unsafe {
            let (s, p) = stream(Vec::new());
            let component = if self.component.getState(p.as_ptr()) == kResultOk {
                encode(&s.bytes())
            } else {
                String::new()
            };
            let controller = match &self.controller {
                Some(c) => {
                    let (s, p) = stream(Vec::new());
                    if c.getState(p.as_ptr()) == kResultOk {
                        encode(&s.bytes())
                    } else {
                        String::new()
                    }
                }
                None => String::new(),
            };
            SlotState {
                component,
                controller,
            }
        }
    }

    pub fn latency(&self) -> u32 {
        unsafe { self.processor.getLatencySamples() }
    }

    /// Renvoie à l'interface les valeurs sorties par la partie audio.
    pub fn forward_output_values(&self) {
        let Some(c) = &self.controller else { return };
        let values = std::mem::take(&mut *self.out_values.lock().unwrap());
        for (id, v) in values {
            unsafe { c.setParamNormalized(id, v) };
        }
    }

    /// Vue d'édition du plugin, s'il en a une.
    pub fn create_view(&self) -> Option<ComPtr<IPlugView>> {
        let c = self.controller.as_ref()?;
        unsafe {
            let v = c.createView(c"editor".as_ptr());
            ComPtr::from_raw(v)
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            self.component.setActive(0);
            Self::teardown(
                &self.component,
                &self.controller,
                self.separate,
                &self.connections,
            );
        }
    }
}

unsafe fn arrangement(
    processor: &ComPtr<IAudioProcessor>,
    dir: i32,
    index: usize,
) -> SpeakerArrangement {
    let mut a: SpeakerArrangement = 0;
    processor.getBusArrangement(dir, index as i32, &mut a);
    a
}

impl Processor {
    fn new(
        processor: ComPtr<IAudioProcessor>,
        in_channels: Vec<i32>,
        out_channels: Vec<i32>,
        max_block: usize,
        edit: Arc<EditShared>,
        out_values: Arc<Mutex<Vec<(ParamID, ParamValue)>>>,
        ctx: ProcessContext,
    ) -> Self {
        let n_in: usize = in_channels.iter().map(|c| *c as usize).sum();
        let n_out: usize = out_channels.iter().map(|c| *c as usize).sum();
        let mut p = Self {
            processor,
            in_buf: (0..n_in).map(|_| vec![0.0; max_block]).collect(),
            out_buf: (0..n_out).map(|_| vec![0.0; max_block]).collect(),
            in_ptrs: Vec::with_capacity(n_in),
            out_ptrs: Vec::with_capacity(n_out),
            in_abb: Vec::new(),
            out_abb: Vec::new(),
            in_channels,
            out_channels,
            params_in: ComWrapper::new(ParamChanges::new()),
            params_out: ComWrapper::new(ParamChanges::new()),
            edit,
            out_values,
            scratch_values: Vec::with_capacity(256),
            ctx,
            max_block,
        };
        p.in_ptrs = p.in_buf.iter_mut().map(|b| b.as_mut_ptr()).collect();
        p.out_ptrs = p.out_buf.iter_mut().map(|b| b.as_mut_ptr()).collect();
        let mut off = 0;
        for c in &p.in_channels {
            p.in_abb.push(AudioBusBuffers {
                numChannels: *c,
                silenceFlags: 0,
                __field0: AudioBusBuffers__type0 {
                    channelBuffers32: unsafe { p.in_ptrs.as_mut_ptr().add(off) },
                },
            });
            off += *c as usize;
        }
        let mut off = 0;
        for c in &p.out_channels {
            p.out_abb.push(AudioBusBuffers {
                numChannels: *c,
                silenceFlags: 0,
                __field0: AudioBusBuffers__type0 {
                    channelBuffers32: unsafe { p.out_ptrs.as_mut_ptr().add(off) },
                },
            });
            off += *c as usize;
        }
        unsafe { p.processor.setProcessing(1) };
        p
    }

    /// Traite `l` et `r` sur place (au plus `max_block` images).
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(self.max_block);
        // Entrée principale : stéréo, ou mono mélangé.
        match self.in_channels.first().copied().unwrap_or(0) {
            0 => {}
            1 => {
                for i in 0..n {
                    self.in_buf[0][i] = (l[i] + r[i]) * 0.5;
                }
            }
            c => {
                self.in_buf[0][..n].copy_from_slice(&l[..n]);
                self.in_buf[1][..n].copy_from_slice(&r[..n]);
                for b in &mut self.in_buf[2..c as usize] {
                    b[..n].fill(0.0);
                }
            }
        }
        // Réglages faits dans la fenêtre du plugin depuis le bloc précédent.
        self.params_in.clear();
        if let Ok(mut pending) = self.edit.pending.try_lock() {
            for (id, v) in pending.drain(..) {
                self.params_in.push(id, v);
            }
        }
        self.params_out.clear();
        let mut data = ProcessData {
            processMode: 0,
            symbolicSampleSize: 0,
            numSamples: n as i32,
            numInputs: self.in_abb.len() as i32,
            numOutputs: self.out_abb.len() as i32,
            inputs: if self.in_abb.is_empty() {
                std::ptr::null_mut()
            } else {
                self.in_abb.as_mut_ptr()
            },
            outputs: self.out_abb.as_mut_ptr(),
            inputParameterChanges: self
                .params_in
                .as_com_ref::<IParameterChanges>()
                .map_or(std::ptr::null_mut(), |r| r.as_ptr()),
            outputParameterChanges: self
                .params_out
                .as_com_ref::<IParameterChanges>()
                .map_or(std::ptr::null_mut(), |r| r.as_ptr()),
            inputEvents: std::ptr::null_mut(),
            outputEvents: std::ptr::null_mut(),
            processContext: &mut self.ctx,
        };
        let ok = unsafe { self.processor.process(&mut data) } == kResultOk;
        self.ctx.projectTimeSamples += n as i64;
        self.ctx.continousTimeSamples += n as i64;
        if !ok {
            // Plugin en erreur sur ce bloc : le son passe tel quel.
            return;
        }
        match self.out_channels[0] {
            1 => {
                l[..n].copy_from_slice(&self.out_buf[0][..n]);
                r[..n].copy_from_slice(&self.out_buf[0][..n]);
            }
            _ => {
                l[..n].copy_from_slice(&self.out_buf[0][..n]);
                r[..n].copy_from_slice(&self.out_buf[1][..n]);
            }
        }
        self.scratch_values.clear();
        self.params_out.last_values(&mut self.scratch_values);
        if !self.scratch_values.is_empty() {
            if let Ok(mut v) = self.out_values.try_lock() {
                for (id, val) in self.scratch_values.drain(..) {
                    if let Some(e) = v.iter_mut().find(|(i, _)| *i == id) {
                        e.1 = val;
                    } else if v.len() < 1024 {
                        v.push((id, val));
                    }
                }
            }
        }
    }

    /// Arrête le traitement (avant de libérer l'instance).
    pub fn stop(&mut self) {
        unsafe { self.processor.setProcessing(0) };
    }
}
