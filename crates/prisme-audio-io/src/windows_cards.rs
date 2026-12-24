//! The physical card an endpoint of Windows' audio belongs to. A card plugged in has a
//! container of its own, the id Windows gives every function of one device (its outputs, its
//! inputs, the MIDI ports of a controller); what is built into the computer shares the
//! computer's container, and is told apart by the adapter its endpoint is wired to.

use crate::devices::CardKind;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::Properties::DEVPKEY_Device_ContainerId;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{IDeviceTopology, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::StructuredStorage::PropVariantToGUID;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    STGM_READ,
};

/// The container of what is built into the computer, the same for all of it.
const COMPUTER: GUID = GUID::from_u128(0x00000000_0000_0000_ffff_ffffffffffff);

/// The card of the endpoint `endpoint` (its MMDevice id): its container, or for what is built
/// into the computer its adapter.
pub(crate) fn card_of(endpoint: &str) -> Option<String> {
    let _com = Com::enter();
    let device = mm_device(endpoint)?;
    match container(&device)? {
        COMPUTER => adapter(&device),
        container => Some(format!("{container:?}")),
    }
}

/// Where the card `card`, as [`card_of`] tells it, is: in the computer, its id that of an adapter
/// (`…\\?\hdaudio#…`), or in a program, under the root of the devices (`…\\?\root#media#…`).
pub(crate) fn kind_of(card: &str) -> CardKind {
    if card.contains(r"\\?\root#") {
        CardKind::Virtual
    } else if card.contains(r"\\?\") {
        CardKind::BuiltIn
    } else {
        CardKind::Plugged
    }
}

/// The endpoint of cpal's id `id` ("wasapi:{0.0.0.00000000}.{…}"): its MMDevice id.
pub(crate) fn endpoint_of(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, endpoint)| endpoint)
}

/// The device of the endpoint `endpoint` (its MMDevice id), COM entered on this thread.
pub(crate) fn mm_device(endpoint: &str) -> Option<IMMDevice> {
    let wide: Vec<u16> = endpoint.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the id is a terminated wide string that outlives the call
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        enumerator.GetDevice(PCWSTR(wide.as_ptr())).ok()
    }
}

fn container(device: &IMMDevice) -> Option<GUID> {
    // SAFETY: a DEVPROPKEY is laid out as the PROPERTYKEY the store reads, and the GUID is
    // read from the PROPVARIANT the store returns
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ).ok()?;
        let key = &DEVPKEY_Device_ContainerId as *const _ as *const PROPERTYKEY;
        PropVariantToGUID(&store.GetValue(key).ok()?).ok()
    }
}

/// The adapter `device` is wired to, its device's interface without the pin
/// (`\\?\hdaudio#func_01&ven_10ec…#{…}\elineouttopo` is of `\\?\hdaudio#func_01&ven_10ec…`).
fn adapter(device: &IMMDevice) -> Option<String> {
    // SAFETY: the string the connector returns is the caller's, freed once read
    let wired = unsafe {
        let topology: IDeviceTopology = device.Activate(CLSCTX_ALL, None).ok()?;
        let id = topology.GetConnector(0).ok()?.GetDeviceIdConnectedTo().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0 as *const _));
        text?
    };
    Some(wired.split_once("#{").map_or(wired.as_str(), |(device, _)| device).to_owned())
}

/// COM entered on this thread for the time it lives, if it was not already.
pub(crate) struct Com(bool);

impl Com {
    pub(crate) fn enter() -> Self {
        // SAFETY: balanced by CoUninitialize in drop when it succeeded; a thread already in
        // another apartment keeps it (RPC_E_CHANGED_MODE), which serves as well
        Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: entered by `enter` on this same thread
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_told_in_the_computer_in_a_program_or_plugged_in() {
        assert_eq!(kind_of(r"{2}.\\?\intelaudio#func_01&ven_10ec&dev_0245"), CardKind::BuiltIn);
        assert_eq!(kind_of(r"{2}.\\?\root#media#0001"), CardKind::Virtual);
        assert_eq!(kind_of("7D5F0BA1-5F1C-11F0-9C9B-0A0027000003"), CardKind::Plugged);
    }
}
