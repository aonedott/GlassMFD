//! The sounds of the warnings. The tones are made here, because the game's own sounds can't be shared, and the voice is Windows' own.
//! The notes are the same as TONES in src/warnings.js.

const RATE: f32 = 22050.;

/// A note as (hertz, start, length, hertz at the end), times in seconds.
type Note = (f32, f32, f32, f32);

fn notes(tone: &str) -> Vec<Note> {
    let flat = |list: &[(f32, f32, f32)]| list.iter().map(|&(f, at, long)| (f, at, long, f)).collect();
    match tone {
        "1" => flat(&[(660., 0., 0.16), (880., 0.17, 0.34)]),
        "2" => flat(&[(620., 0., 0.14), (620., 0.22, 0.24)]),
        "missile" => (0..10).map(|i| if i % 2 == 0 { 1400. } else { 1050. }).enumerate().map(|(i, f)| (f, i as f32 * 0.07, 0.06, f)).collect(),
        "terrain" => vec![(420., 0., 0.32, 980.), (420., 0.4, 0.32, 980.)],
        _ => flat(&[(920., 0., 0.16), (690., 0.18, 0.16), (920., 0.36, 0.16), (690., 0.54, 0.16)]),
    }
}

/// The samples of a tone, at 22050 a second.
pub fn tone(name: &str, volume: f32) -> Vec<i16> {
    let notes = notes(name);
    let end = notes.iter().map(|n| n.1 + n.2).fold(0., f32::max);
    let mut out = vec![0i16; (end * RATE) as usize];
    for (from, start, long, to) in notes {
        let mut turn = 0f32;
        for i in 0..(long * RATE) as usize {
            let t = i as f32 / RATE;
            turn = (turn + from * (to / from).powf(t / long) / RATE).fract();
            // A sine for the calm ones, a triangle for the others, with soft ends so that nothing clicks.
            let wave = if name == "1" { (turn * std::f32::consts::TAU).sin() } else { 1. - 4. * ((turn + 0.25).fract() - 0.5).abs() };
            let soft = (t / 0.008).min((long - t) / 0.02).clamp(0., 1.);
            if let Some(s) = out.get_mut((start * RATE) as usize + i) {
                *s = (wave * soft * volume * volume * 0.9 * 32767.) as i16;
            }
        }
    }
    out
}

/// A WAV file as Windows plays it from memory.
fn wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let long = samples.len() as u32 * 2;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + long).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(long.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// The samples in a WAV file, if it holds them the plain way, and how many a second.
fn samples(file: &[u8]) -> Option<(Vec<i16>, u32)> {
    let (mut at, mut rate) = (12, 0);
    loop {
        let long = u32::from_le_bytes(file.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let part = &file[at + 8..file.len().min(at + 8 + long)];
        match &file[at..at + 4] {
            b"fmt " if part.len() >= 16 && part[..4] == [1, 0, 1, 0] && part[14] == 16 => rate = u32::from_le_bytes(part[4..8].try_into().ok()?),
            b"data" if rate > 0 => return Some((part.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect(), rate)),
            _ => {}
        }
        at += 8 + long + long % 2;
    }
}

#[cfg(windows)]
mod play {
    use super::*;
    use std::sync::Mutex;
    use std::sync::mpsc::{Sender, channel};
    use std::thread;
    use std::time::{Duration, Instant};
    use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation};
    use windows::Storage::Streams::DataReader;
    use windows::Win32::Media::Audio::*;
    use windows::core::{HSTRING, PCWSTR};

    struct Job {
        tone: String,
        volume: f32,
        say: Option<String>,
    }
    static QUEUE: Mutex<Option<Sender<Job>>> = Mutex::new(None);
    static LAST: Mutex<Option<(Instant, String)>> = Mutex::new(None);

    /// Plays a warning's tone, and says its name after it if there is something to say. Several windows ask for the same one at once,
    /// and then it sounds once.
    pub fn play(tone: String, volume: f32, say: Option<String>) {
        let key = format!("{tone} {say:?}");
        let mut last = LAST.lock().unwrap();
        if last.as_ref().is_some_and(|l| l.1 == key && l.0.elapsed() < Duration::from_millis(900)) {
            return;
        }
        *last = Some((Instant::now(), key));
        hush();
        let mut queue = QUEUE.lock().unwrap();
        let to = queue.get_or_insert_with(|| {
            let (to, jobs) = channel();
            thread::spawn(move || jobs.into_iter().for_each(run));
            to
        });
        let _ = to.send(Job { tone, volume, say });
    }
    /// Stops what is sounding.
    pub fn hush() {
        let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)) };
    }

    fn run(j: Job) {
        out(&wav(&super::tone(&j.tone, j.volume), RATE as u32));
        if let Some(text) = j.say
            && let Some((mut s, rate)) = speak(&text).ok().and_then(|f| samples(&f))
        {
            let loud = (j.volume * 1.3).min(1.);
            s.iter_mut().for_each(|s| *s = (*s as f32 * loud) as i16);
            out(&wav(&s, rate));
        }
    }
    fn out(file: &[u8]) {
        // Returns when the sound is over, so the samples stay for as long as they are needed.
        let _ = unsafe { PlaySoundW(PCWSTR(file.as_ptr().cast()), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT) };
    }

    /// Windows' voices are all on the PC itself, so nothing about the flight leaves it.
    fn english() -> windows::core::Result<Option<VoiceInformation>> {
        let all = SpeechSynthesizer::AllVoices()?;
        for i in 0..all.Size()? {
            let v = all.GetAt(i)?;
            if v.Language()?.to_string_lossy().to_lowercase().starts_with("en") {
                return Ok(Some(v));
            }
        }
        Ok(None)
    }
    fn speak(text: &str) -> windows::core::Result<Vec<u8>> {
        let s = SpeechSynthesizer::new()?;
        let now = s.Voice()?.Language()?.to_string_lossy().to_lowercase();
        if !now.starts_with("en") {
            match english()? {
                Some(v) => s.SetVoice(&v)?,
                None => return Ok(vec![]),
            }
        }
        let _ = s.Options().and_then(|o| o.SetSpeakingRate(1.1));
        let stream = s.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
        let size = stream.Size()? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.join()?;
        let mut all = vec![0; size as usize];
        reader.ReadBytes(&mut all)?;
        Ok(all)
    }
}
#[cfg(windows)]
pub use play::{hush, play};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones() {
        for name in ["1", "2", "3", "missile", "terrain"] {
            let s = tone(name, 1.);
            assert!(s.len() > 8000 && s.iter().any(|v| v.unsigned_abs() > 25000), "{name}");
            assert_eq!(samples(&wav(&s, 22050)), Some((s, 22050)));
        }
        assert!(tone("3", 0.5).iter().all(|v| v.unsigned_abs() < 7400));
    }
}
