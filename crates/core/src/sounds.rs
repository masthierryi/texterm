//! The sounds of the interface: the end of a build, an error, a notice.
//!
//! The idea: a sound is a list of notes `(frequency, start)`, and not a file. Each note
//! is a sine that fades; the sum becomes a WAV of 0.3 s in memory, made once. So there is
//! no audio file and no library, and with the module sleeping nothing is computed.
//!
//! Who plays is the system: `PlaySoundW` on Windows and, on Linux, the first of
//! `pw-play`, `paplay` and `aplay` there is. Without any, there is no sound and no error.
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    Done,
    Failed,
    News,
}

const RATE: usize = 22_050;
/// Low: it is a notice, not an alarm.
const VOLUME: f32 = 0.16;

static WAVES: LazyLock<[Vec<u8>; 3]> = LazyLock::new(|| {
    [
        wave(&[(659.3, 0.), (987.8, 0.09)]),
        wave(&[(311.1, 0.), (233.1, 0.12)]),
        wave(&[(880., 0.)]),
    ]
});

fn wave(notes: &[(f32, f32)]) -> Vec<u8> {
    let last = notes.last().map_or(0., |note| note.1);
    let count = ((last + 0.22) * RATE as f32) as usize;
    let samples = (0..count).map(|i| {
        let time = i as f32 / RATE as f32;
        let sum: f32 = notes
            .iter()
            .filter(|(_, start)| time >= *start)
            .map(|(pitch, start)| {
                let age = time - start;
                // Rises in 4 ms, so as not to click, and fades.
                let level = (age / 0.004).min(1.) * (-age * 22.).exp();
                (age * pitch * std::f32::consts::TAU).sin() * level
            })
            .sum();
        ((sum * VOLUME).clamp(-1., 1.) * f32::from(i16::MAX)) as i16
    });
    let data: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let size = data.len() as u32;
    let rate = RATE as u32;
    let mut file = Vec::with_capacity(data.len() + 44);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16_u32.to_le_bytes());
    // PCM, one channel, bytes per second, bytes per sample, bits.
    for value in [1_u16, 1] {
        file.extend(value.to_le_bytes());
    }
    file.extend(rate.to_le_bytes());
    file.extend((rate * 2).to_le_bytes());
    for value in [2_u16, 16] {
        file.extend(value.to_le_bytes());
    }
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(data);
    file
}

#[cfg(windows)]
pub fn play(sound: Sound) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let wave = &WAVES[sound as usize];
    // SAFETY: the WAV is static, so it is still there while the system plays it.
    unsafe {
        PlaySoundW(
            wave.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(not(windows))]
pub fn play(sound: Sound) {
    use std::process::{Command, Stdio};
    std::thread::spawn(move || {
        let path = std::env::temp_dir().join(format!("texterm-{sound:?}.wav"));
        if std::fs::write(&path, &WAVES[sound as usize]).is_err() {
            return;
        }
        for player in ["pw-play", "paplay", "aplay", "afplay"] {
            let mut command = Command::new(player);
            command.arg(&path).stdin(Stdio::null());
            let command = command.stdout(Stdio::null()).stderr(Stdio::null());
            if command.status().is_ok_and(|status| status.success()) {
                break;
            }
        }
    });
}

#[test]
fn a_sound_is_a_short_quiet_wav() {
    for wave in WAVES.iter() {
        assert_eq!((&wave[..4], &wave[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
        let size = u32::from_le_bytes(wave[4..8].try_into().unwrap());
        assert_eq!(size as usize + 8, wave.len());
        let samples: Vec<i16> = wave[44..]
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert!(samples.len() < RATE / 2);
        let loudest = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((1_000..12_000).contains(&loudest));
        // Starts and ends in silence.
        assert!(samples[0] == 0 && samples.last().unwrap().unsigned_abs() < 60);
    }
}
