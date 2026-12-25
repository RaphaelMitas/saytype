use std::ffi::c_void;
use std::ptr::{null, NonNull};

use core_foundation::base::TCFType;
use core_foundation::string::{CFString, CFStringRef};
use cpal::traits::{DeviceTrait, HostTrait};
use objc2_core_audio::{
    kAudioDevicePropertyMute, kAudioHardwarePropertyTranslateUIDToDevice,
    kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, AudioObjectGetPropertyData,
    AudioObjectID, AudioObjectPropertyAddress, AudioObjectSetPropertyData,
};

const DEVICE_FOR_UID: AudioObjectPropertyAddress = AudioObjectPropertyAddress {
    mSelector: kAudioHardwarePropertyTranslateUIDToDevice,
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

pub struct Output {
    uid: String,
}

impl Output {
    pub fn defaults() -> Vec<Self> {
        cpal::default_host()
            .default_output_device()
            .and_then(|device| device.id().ok())
            .map(|id| Self {
                uid: id.id().to_string(),
            })
            .into_iter()
            .collect()
    }

    fn device(&self) -> Result<AudioObjectID, String> {
        let uid = CFString::new(&self.uid);
        let uid_ref = uid.as_concrete_TypeRef();
        let mut device: AudioObjectID = 0;
        let mut size = U32_SIZE;
        check(unsafe {
            AudioObjectGetPropertyData(
                kAudioObjectSystemObject as AudioObjectID,
                NonNull::from(&DEVICE_FOR_UID),
                size_of::<CFStringRef>() as u32,
                (&raw const uid_ref).cast::<c_void>(),
                NonNull::from(&mut size),
                NonNull::from(&mut device).cast(),
            )
        })?;
        Ok(device)
    }

    pub fn is_muted(&self) -> Result<bool, String> {
        let mut muted = 0u32;
        let mut size = U32_SIZE;
        check(unsafe {
            AudioObjectGetPropertyData(
                self.device()?,
                NonNull::from(&MUTE),
                0,
                null(),
                NonNull::from(&mut size),
                NonNull::from(&mut muted).cast(),
            )
        })?;
        Ok(muted != 0)
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), String> {
        check(unsafe {
            AudioObjectSetPropertyData(
                self.device()?,
                NonNull::from(&MUTE),
                0,
                null(),
                U32_SIZE,
                NonNull::from(&u32::from(muted)).cast(),
            )
        })
    }
}
