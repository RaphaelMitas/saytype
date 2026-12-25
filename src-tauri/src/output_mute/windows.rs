use std::ptr::null;

use windows::core::{Error, HSTRING};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eRender, ERole, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};

fn devices() -> Result<IMMDeviceEnumerator, Error> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }
}

pub struct Output {
    id: HSTRING,
}

impl Output {
    pub fn defaults() -> Vec<Self> {
        [eConsole, eCommunications]
            .into_iter()
            .filter_map(|role| Self::default_for(role).ok())
            .collect()
    }

    fn default_for(role: ERole) -> Result<Self, Error> {
        unsafe {
            let raw = devices()?.GetDefaultAudioEndpoint(eRender, role)?.GetId()?;
            let id = raw.to_hstring();
            CoTaskMemFree(Some(raw.as_ptr().cast()));
            Ok(Self { id })
        }
    }

    fn volume(&self) -> Result<IAudioEndpointVolume, Error> {
        unsafe { devices()?.GetDevice(&self.id)?.Activate(CLSCTX_ALL, None) }
    }

    pub fn is_muted(&self) -> Result<bool, Error> {
        Ok(unsafe { self.volume()?.GetMute()? }.as_bool())
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), Error> {
        unsafe { self.volume()?.SetMute(muted, null()) }
    }
}
