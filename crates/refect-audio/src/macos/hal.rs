//! Core Audio properties, read and checked.

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectHasProperty, AudioObjectID, AudioObjectPropertyAddress,
    kAudioDevicePropertyDeviceIsAlive,
    AudioObjectPropertyScope, AudioObjectPropertySelector, AudioObjectSetPropertyData, kAudioHardwareBadDeviceError,
    kAudioHardwareBadObjectError, kAudioHardwareBadPropertySizeError, kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
};
use objc2_core_foundation::CFString;
use std::ffi::c_void;
use std::fmt;
use std::ptr::{NonNull, null};
use std::time::Duration;

/// A failed Core Audio call.
#[derive(Clone, Copy, Debug)]
pub(super) struct HalError {
    what: [u8; 4],
    status: i32,
}

impl fmt::Display for HalError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Core Audio {} returned {}", self.what.escape_ascii(), self.status)
    }
}

impl From<HalError> for String {
    fn from(e: HalError) -> String {
        e.to_string()
    }
}

/// Reads nothing from an object that disappeared after it was found.
pub(super) fn present<T>(read: Result<T, HalError>) -> Result<Option<T>, HalError> {
    match read {
        Ok(value) => Ok(Some(value)),
        Err(e) if [kAudioHardwareBadObjectError, kAudioHardwareBadDeviceError].contains(&e.status) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Waits for a newly created device to become ready before anything is attached to it.
/// Core Audio returns before a private aggregate device is live; starting an IOProc on it
/// too early gives silent callbacks with no error. Returns false when it never comes alive.
pub(super) fn wait_alive(object: AudioObjectID, attempts: u32) -> Result<bool, HalError> {
    for attempt in 0..attempts {
        if present(get::<u32>(object, kAudioDevicePropertyDeviceIsAlive))?.is_some_and(|alive| alive != 0) {
            return Ok(true);
        }
        if attempt + 1 < attempts {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    Ok(false)
}

/// Turns a status into a result; `what` is a property or a four-letter name for the call.
pub(super) fn check(what: u32, status: i32) -> Result<(), HalError> {
    if status == 0 { Ok(()) } else { Err(HalError { what: what.to_be_bytes(), status }) }
}

fn address(selector: AudioObjectPropertySelector, scope: AudioObjectPropertyScope) -> AudioObjectPropertyAddress {
    address_at(selector, scope, kAudioObjectPropertyElementMain)
}

fn address_at(selector: AudioObjectPropertySelector, scope: AudioObjectPropertyScope, element: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress { mSelector: selector, mScope: scope, mElement: element }
}

/// Whether an object has a scoped property on one channel element.
pub(super) fn has(object: AudioObjectID, selector: AudioObjectPropertySelector, scope: AudioObjectPropertyScope, element: u32) -> bool {
    let mut address = address_at(selector, scope, element);
    unsafe { AudioObjectHasProperty(object, NonNull::from(&mut address)) }
}

/// Reads a property on a channel element rather than the global main element.
pub(super) fn get_at<T: Plain>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: u32,
) -> Result<T, HalError> {
    let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
    let mut address = address_at(selector, scope, element);
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    check(selector, if status == 0 && size as usize != size_of::<T>() { kAudioHardwareBadPropertySizeError } else { status })?;
    Ok(value)
}

/// Writes an arbitrary property payload on a channel element.
pub(super) fn set_bytes(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: u32,
    bytes: &[u8],
) -> Result<(), HalError> {
    let mut address = address_at(selector, scope, element);
    let mut empty = 0u8;
    let data = NonNull::new(bytes.as_ptr().cast_mut().cast::<c_void>()).unwrap_or_else(|| NonNull::from(&mut empty).cast());
    let status = unsafe { AudioObjectSetPropertyData(object, NonNull::from(&mut address), 0, null(), bytes.len() as u32, data) };
    check(selector, status)
}

/// Writes a property on a channel element.
pub(super) fn set_at<T: Plain>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
    element: u32,
    value: T,
) -> Result<(), HalError> {
    let mut address = address_at(selector, scope, element);
    let mut value = value;
    let status = unsafe {
        AudioObjectSetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            null(),
            size_of::<T>() as u32,
            NonNull::from(&mut value).cast(),
        )
    };
    check(selector, status)
}

/// Values that Core Audio fills in as plain bytes.
pub(super) trait Plain: Copy + Default {}
impl Plain for u32 {}
impl Plain for i32 {}
impl Plain for f32 {}
impl Plain for f64 {}

pub(super) fn get<T: Plain>(object: AudioObjectID, selector: AudioObjectPropertySelector) -> Result<T, HalError> {
    translate(object, selector, &())
}

/// Reads a property that depends on a qualifier, such as a process id.
pub(super) fn translate<Q, T: Plain>(object: AudioObjectID, selector: AudioObjectPropertySelector, qualifier: &Q) -> Result<T, HalError> {
    let (mut value, mut size) = (T::default(), size_of::<T>() as u32);
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            size_of::<Q>() as u32,
            std::ptr::from_ref(qualifier).cast(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    check(selector, if status == 0 && size as usize != size_of::<T>() { kAudioHardwareBadPropertySizeError } else { status })?;
    Ok(value)
}

/// The objects in a list property.
pub(super) fn list(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
    scope: AudioObjectPropertyScope,
) -> Result<Vec<AudioObjectID>, HalError> {
    let (mut address, mut size) = (address(selector, scope), 0u32);
    check(selector, unsafe { AudioObjectGetPropertyDataSize(object, NonNull::from(&mut address), 0, null(), NonNull::from(&mut size)) })?;
    let room = size;
    let fits = |size: u32| check(selector, if size as usize % size_of::<AudioObjectID>() == 0 && size <= room { 0 } else { kAudioHardwareBadPropertySizeError });
    fits(size)?;
    let mut objects = vec![0; size as usize / size_of::<AudioObjectID>()];
    if let Some(data) = NonNull::new(objects.as_mut_ptr()).filter(|_| size > 0) {
        let status = unsafe {
            AudioObjectGetPropertyData(object, NonNull::from(&mut address), 0, null(), NonNull::from(&mut size), data.cast())
        };
        check(selector, status)?;
        fits(size)?;
        // The list may have become shorter since its size was read.
        objects.truncate(size as usize / size_of::<AudioObjectID>());
    }
    Ok(objects)
}

pub(super) fn string(object: AudioObjectID, selector: AudioObjectPropertySelector) -> Result<String, HalError> {
    let (mut value, mut size) = (std::ptr::null_mut::<CFString>(), size_of::<*mut c_void>() as u32);
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    let status = unsafe {
        AudioObjectGetPropertyData(object, NonNull::from(&mut address), 0, null(), NonNull::from(&mut size), NonNull::from(&mut value).cast())
    };
    let whole = size as usize == size_of::<*mut c_void>();
    check(selector, if status == 0 && !whole { kAudioHardwareBadPropertySizeError } else { status })?;
    // Core Audio hands over ownership of the string.
    let text = NonNull::new(value).map(|value| unsafe { objc2_core_foundation::CFRetained::from_raw(value) });
    Ok(text.map(|text| text.to_string()).unwrap_or_default())
}
