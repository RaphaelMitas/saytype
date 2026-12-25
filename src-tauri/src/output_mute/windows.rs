use std::ptr::null;

use windows::core::{Error, HSTRING};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};

fn devices() -> Result<IMMDeviceEnumerator, Error> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }
}

fn default_output_id() -> Result<HSTRING, Error> {
    unsafe {
        let id = devices()?
            .GetDefaultAudioEndpoint(eRender, eConsole)?
            .GetId()?;
        let owned = id.to_hstring();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Ok(owned)
    }
}

pub struct Output(HSTRING);

impl Output {
    pub fn current_default() -> Result<Self, String> {
        default_output_id().map(Self).map_err(|e| e.to_string())
    }

    fn volume(&self) -> Result<IAudioEndpointVolume, Error> {
        unsafe { devices()?.GetDevice(&self.0)?.Activate(CLSCTX_ALL, None) }
    }

    pub fn is_muted(&self) -> Result<bool, String> {
        self.volume()
            .and_then(|volume| unsafe { volume.GetMute() })
            .map(|muted| muted.as_bool())
            .map_err(|e| e.to_string())
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), String> {
        self.volume()
            .and_then(|volume| unsafe { volume.SetMute(muted, null()) })
            .map_err(|e| e.to_string())
    }
}
