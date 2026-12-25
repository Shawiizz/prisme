//! What macOS tells of its devices: how each is reached.

use crate::devices::CardKind;
use objc2_core_audio::{
    kAudioDevicePropertyTransportType, kAudioDeviceTransportTypeAggregate,
    kAudioDeviceTransportTypeAutoAggregate, kAudioDeviceTransportTypeBuiltIn,
    kAudioDeviceTransportTypeDisplayPort, kAudioDeviceTransportTypeHDMI, kAudioDeviceTransportTypePCI,
    kAudioDeviceTransportTypeVirtual, kAudioHardwarePropertyTranslateUIDToDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
    AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress, AudioObjectPropertySelector,
};
use objc2_core_foundation::{CFRetained, CFString};
use std::ffi::c_void;
use std::ptr::{null, NonNull};

/// Where the device of cpal's id `id` ("coreaudio:BuiltInSpeakerDevice") is: in the computer, a screen
/// plugged into it included, or in a program, which a device made of others is taken for.
pub(crate) fn kind_of(id: &str) -> CardKind {
    let uid = CFString::from_str(id.split_once(':').map_or(id, |(_, uid)| uid));
    #[allow(non_upper_case_globals)]
    match device(&uid).and_then(transport) {
        Some(
            kAudioDeviceTransportTypeBuiltIn
            | kAudioDeviceTransportTypePCI
            | kAudioDeviceTransportTypeHDMI
            | kAudioDeviceTransportTypeDisplayPort,
        ) => CardKind::BuiltIn,
        Some(
            kAudioDeviceTransportTypeVirtual
            | kAudioDeviceTransportTypeAggregate
            | kAudioDeviceTransportTypeAutoAggregate,
        ) => CardKind::Virtual,
        _ => CardKind::Plugged,
    }
}

/// The device whose id, the same at each start, is `uid`.
fn device(uid: &CFRetained<CFString>) -> Option<AudioObjectID> {
    let uid: *const CFString = &**uid;
    let translated = kAudioHardwarePropertyTranslateUIDToDevice;
    let found = read(kAudioObjectSystemObject as AudioObjectID, translated, Some(NonNull::from(&uid).cast()));
    // no device has it: 0
    found.filter(|&device| device != 0)
}

fn transport(device: AudioObjectID) -> Option<u32> {
    read(device, kAudioDevicePropertyTransportType, None)
}

/// The property `property` of `object`, a number, `asked` the string it is asked about.
fn read(
    object: AudioObjectID,
    property: AudioObjectPropertySelector,
    asked: Option<NonNull<c_void>>,
) -> Option<u32> {
    let address = AudioObjectPropertyAddress {
        mSelector: property,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    };
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    let asked_size = asked.map_or(0, |_| size_of::<*const CFString>() as u32);
    // SAFETY: the pointers are to locals that outlive the call, of the sizes given; both properties
    // are of 32 bits
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address),
            asked_size,
            asked.map_or(null(), |asked| asked.as_ptr().cast_const()),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_that_is_not_there_is_taken_for_one_plugged_in() {
        assert_eq!(kind_of("coreaudio:nowhere"), CardKind::Plugged);
    }
}
