use std::ffi::c_void;
use std::ptr::{null, NonNull};

use objc2_core_audio::{
    kAudioDevicePropertyMute, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, AudioObjectGetPropertyData,
    AudioObjectID, AudioObjectPropertyAddress, AudioObjectSetPropertyData,
};

const DEFAULT_OUTPUT: AudioObjectPropertyAddress = AudioObjectPropertyAddress {
    mSelector: kAudioHardwarePropertyDefaultOutputDevice,
    mScope: kAudioObjectPropertyScopeGlobal,
    mElement: kAudioObjectPropertyElementMain,
};

const MUTE: AudioObjectPropertyAddress = AudioObjectPropertyAddress {
    mSelector: kAudioDevicePropertyMute,
    mScope: kAudioObjectPropertyScopeOutput,
    mElement: kAudioObjectPropertyElementMain,
};

const U32_SIZE: u32 = size_of::<u32>() as u32;

fn check(status: i32) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("Core Audio error {status}"))
    }
}

fn read(object: AudioObjectID, mut address: AudioObjectPropertyAddress) -> Result<u32, String> {
    let mut value = 0u32;
    let mut size = U32_SIZE;
    check(unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    })?;
    Ok(value)
}

pub struct Output(AudioObjectID);

impl Output {
    pub fn current_default() -> Result<Self, String> {
        read(kAudioObjectSystemObject as AudioObjectID, DEFAULT_OUTPUT).map(Self)
    }

    pub fn is_muted(&self) -> Result<bool, String> {
        Ok(read(self.0, MUTE)? != 0)
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), String> {
        let mut address = MUTE;
        let mut value = u32::from(muted);
        check(unsafe {
            AudioObjectSetPropertyData(
                self.0,
                NonNull::from(&mut address),
                0,
                null(),
                U32_SIZE,
                NonNull::from(&mut value).cast::<c_void>(),
            )
        })
    }
}
