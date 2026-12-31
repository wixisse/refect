//! Outputs, app sessions and their volume, through Core Audio.

use crate::devices::{AppStream, OutputDevice, Snapshot, app_failed, unreadable, unrouted};
use refect_core::paths::{cache_dir, write_atomic};
use std::path::{Path, PathBuf};
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_DeviceDesc, PKEY_Device_EnumeratorName, PKEY_Device_FriendlyName, PKEY_Device_InstanceId,
    PKEY_DeviceInterface_FriendlyName,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, ERROR_NOT_FOUND, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, ENDPOINT_HARDWARE_SUPPORT_MUTE, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eCommunications, eConsole, eMultimedia, eRender, ERole,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear, PropVariantToUInt32};
use windows::Win32::System::Com::{CLSCTX_ALL, CO_MTA_USAGE_COOKIE, CoCreateInstance, CoDecrementMTAUsage, CoIncrementMTAUsage, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Result as WinResult};

/// The endpoint form-factor property (PKEY_AudioEndpoint_FormFactor).
const PKEY_AUDIO_ENDPOINT_FORM_FACTOR: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e), pid: 0 };

/// CLSID_PolicyConfigClient, the COM class Windows uses to choose default audio endpoints.
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Lets a thread without COM use it; declared first, so that it outlives every COM object.
pub(super) struct Com(CO_MTA_USAGE_COOKIE);

impl Com {
    pub(super) fn enter() -> WinResult<Com> {
        unsafe { CoIncrementMTAUsage() }.map(Com)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if let Err(e) = unsafe { CoDecrementMTAUsage(self.0) } {
            eprintln!("refect: COM was not released: {e}");
        }
    }
}

fn devices() -> WinResult<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

pub(super) fn device(id: &str) -> WinResult<IMMDevice> {
    unsafe { devices()?.GetDevice(&HSTRING::from(id)) }
}

/// The system's default output, or an empty name when there is none.
pub(super) fn default_output() -> WinResult<String> {
    match unsafe { devices()?.GetDefaultAudioEndpoint(eRender, eConsole) } {
        Ok(device) => id_of(&device),
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(String::new()),
        Err(e) => Err(e),
    }
}

fn id_of(device: &IMMDevice) -> WinResult<String> {
    Ok(owned(unsafe { device.GetId() }?))
}

/// Copies a string that Core Audio allocated, and frees it.
fn owned(text: PWSTR) -> String {
    unsafe {
        let copy = String::from_utf16_lossy(text.as_wide());
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

fn property_value(device: &IMMDevice, key: &PROPERTYKEY) -> WinResult<PROPVARIANT> {
    unsafe { device.OpenPropertyStore(STGM_READ)?.GetValue(key) }
}

fn property_text(device: &IMMDevice, key: &PROPERTYKEY) -> String {
    unsafe {
        let mut value = match property_value(device, key) {
            Ok(value) => value,
            Err(_) => return String::new(),
        };
        let text = value.to_string().trim().to_string();
        let _ = PropVariantClear(&mut value);
        text
    }
}

fn property_u32(device: &IMMDevice, key: &PROPERTYKEY) -> Option<u32> {
    unsafe {
        let mut value = property_value(device, key).ok()?;
        let parsed = PropVariantToUInt32(&value).ok();
        let _ = PropVariantClear(&mut value);
        parsed
    }
}

fn label_of(device: &IMMDevice, id: &str) -> String {
    let friendly = property_text(device, &PKEY_Device_FriendlyName);
    if !friendly.is_empty() && !friendly.starts_with('@') {
        return friendly;
    }
    let desc = property_text(device, &PKEY_Device_DeviceDesc);
    if !desc.is_empty() && !desc.starts_with('@') {
        return desc;
    }
    id.to_string()
}

pub(super) fn label(id: &str) -> WinResult<String> {
    let device = device(id)?;
    Ok(label_of(&device, id))
}

/// The connection bus of an endpoint, when Windows names it ("Bluetooth", "USB"), so a
/// Bluetooth speaker is not mistaken for a built-in one merely because both are speakers.
fn transport(device: &IMMDevice) -> &'static str {
    let names = [
        property_text(device, &PKEY_Device_EnumeratorName),
        property_text(device, &PKEY_Device_InstanceId),
        property_text(device, &PKEY_DeviceInterface_FriendlyName),
    ];
    for name in names {
        let lower = name.to_ascii_lowercase();
        if lower.contains("bth") || lower.contains("bluetooth") {
            return "Bluetooth";
        }
        if lower.contains("usb") {
            return "USB";
        }
    }
    ""
}

fn form_factor(value: u32) -> (&'static str, &'static str) {
    // EndpointFormFactor values from mmdeviceapi.h.
    match value {
        1 => ("speaker", "audio-speakers"),
        3 => ("headphones", "audio-headphones"),
        5 => ("headset", "audio-headset"),
        6 => ("handset", "audio-headset"),
        8 => ("spdif", "audio-card"),
        9 => ("display", "video-display"),
        _ => ("", ""),
    }
}

/// One active output as both a UI entry and a candidate capture or playback endpoint.
#[derive(Clone)]
pub(super) struct Endpoint {
    pub id: String,
    pub output: OutputDevice,
    /// Whether the endpoint can be muted in hardware, so its loopback still carries sound.
    pub can_capture: bool,
}

fn endpoint_info(device: &IMMDevice, id: &str) -> OutputDevice {
    let desc = property_text(device, &PKEY_Device_DeviceDesc);
    let label = label_of(device, id);
    let detail = {
        let bus = transport(device);
        if !bus.is_empty() {
            bus.to_string()
        } else if !desc.is_empty() && !desc.starts_with('@') && !label.to_ascii_lowercase().contains(&desc.to_ascii_lowercase()) {
            desc
        } else {
            String::new()
        }
    };
    let (factor, icon) = form_factor(property_u32(device, &PKEY_AUDIO_ENDPOINT_FORM_FACTOR).unwrap_or(0));
    OutputDevice {
        name: id.to_string(),
        label,
        detail,
        running: false,
        form_factor: factor.to_string(),
        icon: icon.to_string(),
    }
}

/// Whether muting this endpoint is done in hardware, which keeps loopback audio intact on
/// drivers that apply a software mute before the loopback tap.
fn supports_hardware_mute(device: &IMMDevice) -> bool {
    let volume: WinResult<IAudioEndpointVolume> = unsafe { device.Activate(CLSCTX_ALL, None) };
    volume
        .ok()
        .and_then(|volume| unsafe { volume.QueryHardwareSupport() }.ok())
        .is_some_and(|mask| mask & ENDPOINT_HARDWARE_SUPPORT_MUTE != 0)
}

fn active_outputs() -> WinResult<Vec<IMMDevice>> {
    unsafe {
        let list = devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let count = list.GetCount()?;
        let mut devices = Vec::with_capacity(count as usize);
        for i in 0..count {
            match list.Item(i) {
                Ok(device) => devices.push(device),
                Err(e) => eprintln!("refect: an audio output could not be listed: {e}"),
            }
        }
        Ok(devices)
    }
}

/// Every active output, including the system default, with the properties needed to arrange them.
fn all_endpoints() -> WinResult<Vec<(Endpoint, IMMDevice)>> {
    let mut endpoints = Vec::new();
    for device in active_outputs()? {
        match id_of(&device) {
            Ok(id) => {
                let output = endpoint_info(&device, &id);
                let can_capture = supports_hardware_mute(&device);
                endpoints.push((Endpoint { id, output, can_capture }, device));
            }
            Err(e) => eprintln!("refect: an audio output could not be read: {e}"),
        }
    }
    Ok(endpoints)
}

/// The active outputs with their roles, used to arrange capture and playback endpoints.
pub(super) fn endpoints() -> Result<Vec<Endpoint>, String> {
    let _com = Com::enter().map_err(unreadable)?;
    all_endpoints().map(|all| all.into_iter().map(|(endpoint, _)| endpoint).collect()).map_err(unreadable)
}

/// The app sessions on an output; a bad session or endpoint is skipped instead of hiding the rest.
fn sessions(device: &IMMDevice) -> Vec<IAudioSessionControl2> {
    let mut sessions = Vec::new();
    let manager: WinResult<IAudioSessionManager2> = unsafe { device.Activate(CLSCTX_ALL, None) };
    let manager = match manager {
        Ok(manager) => manager,
        Err(_) => return sessions,
    };
    let list = match unsafe { manager.GetSessionEnumerator() } {
        Ok(list) => list,
        Err(_) => return sessions,
    };
    let count = match unsafe { list.GetCount() } {
        Ok(count) => count,
        Err(_) => return sessions,
    };
    for i in 0..count {
        let session: IAudioSessionControl2 = match unsafe { list.GetSession(i).and_then(|session| session.cast()) } {
            Ok(session) => session,
            Err(_) => continue,
        };
        let kind = unsafe { session.IsSystemSoundsSession() };
        if kind == S_OK || kind.ok().is_err() {
            continue;
        }
        match unsafe { session.GetState() } {
            Ok(state) if state != AudioSessionStateExpired => sessions.push(session),
            _ => {}
        }
    }
    sessions
}

fn app_name(session: &IAudioSessionControl2, process: u32) -> WinResult<String> {
    let name = owned(unsafe { session.GetDisplayName() }?);
    // A name that starts with @ points into a resource file.
    if !name.trim().is_empty() && !name.starts_with('@') {
        return Ok(name.trim().to_string());
    }
    match program(process) {
        Ok(path) => Ok(Path::new(&path).file_stem().map_or(path.clone(), |stem| stem.to_string_lossy().into_owned())),
        // The process is protected, or has just ended.
        Err(e) if [ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER].iter().any(|known| e.code() == known.to_hresult()) => Ok(format!("Process {process}")),
        Err(e) => Err(e),
    }
}

fn program(process: u32) -> WinResult<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process)?;
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        CloseHandle(handle)?;
        read.map(|()| String::from_utf16_lossy(&path[..len as usize]))
    }
}

/// The outputs Refect can play into, the apps, and the output it plays into now.
pub fn snapshot() -> Result<Snapshot, String> {
    let _com = Com::enter().map_err(unreadable)?;
    read().map(|(snapshot, _)| snapshot).map_err(unreadable)
}

/// Reads a snapshot that also names an app playing around Refect; Windows offers no way to move it.
pub fn sync_snapshot() -> Result<Snapshot, String> {
    let _com = Com::enter().map_err(unreadable)?;
    let (mut snapshot, stray) = read().map_err(unreadable)?;
    snapshot.route_error = stray.map(unrouted);
    Ok(snapshot)
}

fn read() -> WinResult<(Snapshot, Option<String>)> {
    let default_sink = default_output()?;
    let mut entries = all_endpoints()?;
    // An app on several outputs is listed once: where it plays, or else on the default one.
    entries.sort_by_key(|(endpoint, _)| endpoint.id != default_sink);
    let (mut outputs, mut apps) = (Vec::new(), Vec::<(bool, AppStream)>::new());
    let (mut playback_sink, mut stray) = (None, None);
    for (endpoint, device) in entries {
        let id = endpoint.id;
        let label = endpoint.output.label.clone();
        let mut running = false;
        for session in sessions(&device) {
            let process = match unsafe { session.GetProcessId() } {
                Ok(process) => process,
                Err(_) => continue,
            };
            let active = unsafe { session.GetState() }.is_ok_and(|state| state == AudioSessionStateActive);
            running |= active;
            if process == std::process::id() {
                if active && id != default_sink {
                    playback_sink = Some(id.clone());
                }
                continue;
            }
            let name = app_name(&session, process).unwrap_or_else(|_| format!("Process {process}"));
            if active && id != default_sink && stray.is_none() {
                stray = Some(format!("{name}: it plays into {label}"));
            }
            let listed = apps.iter().position(|(_, a)| a.id == process);
            if listed.is_some_and(|i| apps[i].0 || !active) {
                continue;
            }
            let volume: ISimpleAudioVolume = match session.cast() {
                Ok(volume) => volume,
                Err(_) => continue,
            };
            let (volume, mute) = match unsafe { (volume.GetMasterVolume(), volume.GetMute()) } {
                (Ok(volume), Ok(mute)) => (volume, mute.as_bool()),
                _ => continue,
            };
            let app = (active, AppStream { id: process, name, detail: String::new(), volume, mute, sink: id.clone() });
            match listed {
                Some(i) => apps[i] = app,
                None => apps.push(app),
            }
        }
        if id != default_sink {
            let mut output = endpoint.output;
            output.running = running;
            outputs.push(output);
        }
    }
    outputs.sort_by(|a, b| a.label.to_ascii_lowercase().cmp(&b.label.to_ascii_lowercase()).then_with(|| a.name.cmp(&b.name)));
    let mut apps: Vec<AppStream> = apps.into_iter().map(|(_, app)| app).collect();
    apps.sort_by_key(|a| a.id);
    Ok((Snapshot { outputs, apps, playback_sink, default_sink, route_error: None }, stray))
}

/// Vtable prefix of the undocumented IPolicyConfig interface Windows exposes for changing the
/// default endpoint. Only SetDefaultEndpoint is called.
#[repr(C)]
struct PolicyConfigVtbl {
    query_interface: unsafe extern "system" fn(*mut core::ffi::c_void, *const GUID, *mut *mut core::ffi::c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    get_mix_format: unsafe extern "system" fn(),
    get_device_format: unsafe extern "system" fn(),
    reset_device_format: unsafe extern "system" fn(),
    set_device_format: unsafe extern "system" fn(),
    get_processing_period: unsafe extern "system" fn(),
    set_processing_period: unsafe extern "system" fn(),
    get_share_mode: unsafe extern "system" fn(),
    set_share_mode: unsafe extern "system" fn(),
    get_property_value: unsafe extern "system" fn(),
    set_property_value: unsafe extern "system" fn(),
    set_default_endpoint: unsafe extern "system" fn(*mut core::ffi::c_void, PCWSTR, ERole) -> HRESULT,
    set_endpoint_visibility: unsafe extern "system" fn(),
}

/// Makes id the default Windows output for apps, music and communications.
pub(super) fn set_default_output(id: &str) -> WinResult<()> {
    const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    let _com = Com::enter()?;
    unsafe {
        let unknown: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
        let raw_unknown = Interface::as_raw(&unknown);
        let unknown_table = *(raw_unknown as *const *const PolicyConfigVtbl);
        let mut raw = std::ptr::null_mut();
        ((*unknown_table).query_interface)(raw_unknown, &IID_IPOLICY_CONFIG, &mut raw).ok()?;
        if raw.is_null() {
            return Err(windows::core::Error::from(HRESULT(0x80004003u32 as i32)));
        }
        let table = *(raw as *const *const PolicyConfigVtbl);
        let wide = HSTRING::from(id);
        let call = |role| ((*table).set_default_endpoint)(raw, PCWSTR(wide.as_ptr()), role);
        let mut result = Ok(());
        for role in [eConsole, eMultimedia] {
            if let Err(e) = call(role).ok() {
                result = Err(e);
                break;
            }
        }
        if result.is_ok() {
            // Communications is best effort; some machines have no separate communication endpoint.
            let _ = call(eCommunications).ok();
        }
        ((*table).release)(raw);
        result
    }
}

/// Whether an output is connected and enabled now.
pub(super) fn is_active_output(id: &str) -> bool {
    let Ok(device) = device(id) else { return false };
    unsafe { device.GetState().is_ok_and(|state| state == DEVICE_STATE_ACTIVE) }
}

/// Copies the old default output's level and mute to the output that will capture in its place,
/// so taking over does not jump the user's volume.
pub(super) fn copy_controls(from_id: &str, to_id: &str) {
    let operate = || -> WinResult<()> {
        unsafe {
            let from: IAudioEndpointVolume = device(from_id)?.Activate(CLSCTX_ALL, None)?;
            let to: IAudioEndpointVolume = device(to_id)?.Activate(CLSCTX_ALL, None)?;
            if let Ok(level) = from.GetMasterVolumeLevelScalar() {
                let _ = to.SetMasterVolumeLevelScalar(level, std::ptr::null());
            }
            if let Ok(muted) = from.GetMute() {
                let _ = to.SetMute(muted.as_bool(), std::ptr::null());
            }
            Ok(())
        }
    };
    let _ = operate();
}

fn default_file() -> Option<PathBuf> {
    cache_dir().ok().map(|dir| dir.join("windows-default.txt"))
}

/// The Windows default output that Refect changed before it started capturing, kept on disk so
/// that a crash cannot leave the swapped endpoint as the system default permanently.
pub(super) fn saved_original_default() -> Option<String> {
    let text = std::fs::read_to_string(default_file()?).ok()?;
    let id = text.trim();
    (!id.is_empty()).then(|| id.to_string())
}

pub(super) fn remember_original_default(id: &str) -> Result<(), String> {
    let file: PathBuf = default_file().ok_or("the cache folder is unavailable")?;
    if saved_original_default().as_deref() == Some(id) {
        return Ok(());
    }
    write_atomic(&file, id).map_err(|e| format!("{}: {e}", file.display()))
}

pub(super) fn forget_original_default() {
    if let Some(file) = default_file() {
        let _ = std::fs::remove_file(file);
    }
}

/// Applies a change to every session of an app.
fn change_app(id: u32, change: impl Fn(&ISimpleAudioVolume) -> WinResult<()>) -> Result<(), String> {
    let _com = Com::enter().map_err(app_failed)?;
    let changed = || -> WinResult<usize> {
        let mut changed = 0;
        for device in active_outputs()? {
            for session in sessions(&device) {
                let process = match unsafe { session.GetProcessId() } {
                    Ok(process) => process,
                    Err(_) => continue,
                };
                if process == id {
                    change(&session.cast()?)?;
                    changed += 1;
                }
            }
        }
        Ok(changed)
    };
    match changed() {
        Ok(0) => Err(app_failed(format!("process {id} plays no audio"))),
        Ok(_) => Ok(()),
        Err(e) => Err(app_failed(e)),
    }
}

pub fn set_app_volume(id: u32, volume: f32) -> Result<(), String> {
    change_app(id, |app| unsafe { app.SetMasterVolume(volume.clamp(0.0, 1.0), std::ptr::null()) })
}

pub fn set_app_mute(id: u32, mute: bool) -> Result<(), String> {
    change_app(id, |app| unsafe { app.SetMute(mute, std::ptr::null()) })
}
