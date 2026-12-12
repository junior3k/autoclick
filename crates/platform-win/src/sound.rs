//! Async WAV playback keeping the active buffer alive across `PlaySoundW`.

use std::sync::Mutex;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

static SOUND_BUFFER: Mutex<Option<Vec<u8>>> = Mutex::new(None);

pub fn play_wav_bytes(wav: &[u8]) {
    let mut guard = match SOUND_BUFFER.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    // SAFETY: Stop any active playback before replacing `SOUND_BUFFER` so `PlaySoundW`
    // never reads from freed memory, then keep the new `Vec<u8>` alive until the next call.
    unsafe {
        PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        *guard = Some(wav.to_vec());
        if let Some(ref data) = *guard {
            #[allow(clippy::cast_ptr_alignment)]
            PlaySoundW(
                data.as_ptr().cast::<u16>(),
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            );
        }
    }
}
