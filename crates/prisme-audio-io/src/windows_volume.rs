//! Whether Windows lets be heard what is played on an output.

use crate::windows_cards::{endpoint_of, mm_device, Com};
use windows::core::BOOL;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::IAudioSessionManager;
use windows::Win32::System::Com::CLSCTX_ALL;

/// The volumes below it are shown as 0 %.
const ZERO: f32 = 0.005;

/// Whether the output of cpal's id `id` is muted or at 0 %, or this application is on it.
pub(crate) fn is_silenced(id: &str) -> Option<bool> {
    let _com = Com::enter();
    let device = mm_device(endpoint_of(id))?;
    let silent = |muted: BOOL, volume: f32| muted.as_bool() || volume < ZERO;
    // SAFETY: plain calls on interfaces released before COM is left
    unsafe {
        let output: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let sessions: IAudioSessionManager = device.Activate(CLSCTX_ALL, None).ok()?;
        let ours = sessions.GetSimpleAudioVolume(None, 0).ok()?;
        let output = silent(output.GetMute().ok()?, output.GetMasterVolumeLevelScalar().ok()?);
        Some(output || silent(ours.GetMute().ok()?, ours.GetMasterVolume().ok()?))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_output_that_is_not_there_tells_nothing() {
        assert_eq!(super::is_silenced("wasapi:{0.0.0.00000000}.{nowhere}"), None);
    }
}
