//! Lecture des sons de clavier avec XAudio2, dans un thread à part : le hook ne
//! fait qu'envoyer une demande. Rien n'est ouvert tant qu'aucun son n'est joué.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use lb_core::sounds::{self, SAMPLE_RATE, VARIANTS};
use windows::Win32::Media::Audio::XAudio2::{
    IXAudio2, IXAudio2MasteringVoice, IXAudio2SourceVoice, XAUDIO2_BUFFER, XAUDIO2_COMMIT_NOW,
    XAUDIO2_DEFAULT_FREQ_RATIO, XAUDIO2_DEFAULT_PROCESSOR, XAUDIO2_END_OF_STREAM,
    XAudio2CreateWithVersionInfo,
};
use windows::Win32::Media::Audio::{AudioCategory_SoundEffects, WAVE_FORMAT_PCM, WAVEFORMATEX};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{PCWSTR, Result};

/// Sons pouvant se chevaucher (frappe rapide).
const VOICES: usize = 8;
/// Silence après lequel le moteur audio est mis en pause.
const PAUSE_AFTER: Duration = Duration::from_secs(5);
/// Silence après lequel tout est libéré. La sortie audio est alors rouverte au
/// son suivant, sur le périphérique par défaut du moment.
const CLOSE_AFTER: Duration = Duration::from_secs(60);
const NTDDI_WIN10: u32 = 0x0A00_0000;

enum Command {
    /// Son et volume (0 à 100) des prochaines frappes.
    Select(String, u32),
    Key {
        release: bool,
    },
    Preview(String, u32),
    /// Échantillons du son importé.
    Custom(Vec<i16>),
}

/// Poignée du thread audio. La dernière copie détruite l'arrête.
#[derive(Clone)]
pub struct Player(Sender<Command>);

impl Player {
    pub fn spawn() -> Self {
        let (sender, receiver) = channel();
        // Sans thread, les envois échouent en silence : pas de son, rien d'autre.
        let _ = std::thread::Builder::new()
            .name("lb-audio".into())
            .spawn(move || run(receiver));
        Self(sender)
    }

    pub fn select(&self, sound: &str, volume: u32) {
        let _ = self.0.send(Command::Select(sound.into(), volume));
    }

    pub fn custom(&self, samples: Vec<i16>) {
        let _ = self.0.send(Command::Custom(samples));
    }

    pub fn key(&self, release: bool) {
        let _ = self.0.send(Command::Key { release });
    }

    /// Écoute d'un son avant de le choisir.
    pub fn preview(&self, sound: &str, volume: u32) {
        let _ = self.0.send(Command::Preview(sound.into(), volume));
    }
}

/// Échantillons d'un son : variantes à l'appui puis au relâchement.
struct Bank {
    sound: String,
    press: Vec<Vec<i16>>,
    release: Vec<Vec<i16>>,
}

impl Bank {
    /// Le son importé : tel quel à l'appui, atténué au relâchement.
    fn custom(samples: Vec<i16>) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let soft = samples.iter().map(|&s| s / 2).collect();
        Some(Self {
            sound: sounds::CUSTOM.into(),
            press: vec![samples],
            release: vec![soft],
        })
    }

    fn new(sound: &str) -> Option<Self> {
        let render = |release| {
            (0..VARIANTS)
                .map(|variant| sounds::render(sound, variant, release))
                .collect::<Option<Vec<_>>>()
        };
        Some(Self {
            sound: sound.into(),
            press: render(false)?,
            release: render(true)?,
        })
    }
}

struct Output {
    engine: IXAudio2,
    master: IXAudio2MasteringVoice,
    voices: Vec<IXAudio2SourceVoice>,
    next: usize,
    paused: bool,
}

impl Output {
    fn open() -> Result<Self> {
        unsafe {
            let mut engine = None;
            XAudio2CreateWithVersionInfo(&mut engine, 0, XAUDIO2_DEFAULT_PROCESSOR, NTDDI_WIN10)?;
            let engine = engine.ok_or_else(windows::core::Error::from_thread)?;
            let mut master = None;
            engine.CreateMasteringVoice(
                &mut master,
                0,
                0,
                0,
                PCWSTR::null(),
                None,
                AudioCategory_SoundEffects,
            )?;
            let master = master.ok_or_else(windows::core::Error::from_thread)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 1,
                nSamplesPerSec: SAMPLE_RATE,
                nAvgBytesPerSec: SAMPLE_RATE * 2,
                nBlockAlign: 2,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let mut voices = Vec::with_capacity(VOICES);
            for _ in 0..VOICES {
                let mut voice = None;
                engine.CreateSourceVoice(
                    &mut voice,
                    &format,
                    0,
                    XAUDIO2_DEFAULT_FREQ_RATIO,
                    None,
                    None,
                    None,
                )?;
                voices.push(voice.ok_or_else(windows::core::Error::from_thread)?);
            }
            Ok(Self {
                engine,
                master,
                voices,
                next: 0,
                paused: false,
            })
        }
    }

    /// `samples` doit vivre aussi longtemps que `self`.
    fn play(&mut self, samples: &[i16], volume: u32) -> Result<()> {
        let voice = &self.voices[self.next];
        self.next = (self.next + 1) % self.voices.len();
        // Courbe quadratique : plus naturelle à l'oreille qu'un volume linéaire.
        let level = (volume.min(100) as f32 / 100.0).powi(2);
        let buffer = XAUDIO2_BUFFER {
            Flags: XAUDIO2_END_OF_STREAM,
            AudioBytes: size_of_val(samples) as u32,
            pAudioData: samples.as_ptr().cast(),
            ..Default::default()
        };
        unsafe {
            if self.paused {
                self.engine.StartEngine()?;
                self.paused = false;
            }
            voice.Stop(0, XAUDIO2_COMMIT_NOW)?;
            voice.FlushSourceBuffers()?;
            voice.SetVolume(level, XAUDIO2_COMMIT_NOW)?;
            voice.SubmitSourceBuffer(&buffer, None)?;
            voice.Start(0, XAUDIO2_COMMIT_NOW)
        }
    }

    fn pause(&mut self) {
        if !self.paused {
            unsafe { self.engine.StopEngine() };
            self.paused = true;
        }
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        // DestroyVoice attend que la voix n'utilise plus ses échantillons.
        unsafe {
            for voice in self.voices.drain(..) {
                voice.DestroyVoice();
            }
            self.master.DestroyVoice();
        }
    }
}

struct State {
    sound: String,
    volume: u32,
    // L'ordre compte : la sortie est détruite avant les échantillons qu'elle lit.
    output: Option<Output>,
    banks: Vec<Bank>,
    custom: Option<Bank>,
    count: usize,
}

impl State {
    fn play(&mut self, sound: &str, volume: u32, release: bool) {
        let index = match self.banks.iter().position(|bank| bank.sound == sound) {
            _ if sound == sounds::CUSTOM => usize::MAX,
            Some(index) => index,
            None => {
                let Some(bank) = Bank::new(sound) else {
                    return;
                };
                // Deux sons au plus en mémoire : le choisi et le dernier écouté.
                if self.banks.len() >= 2 {
                    self.output = None;
                    self.banks.remove(0);
                }
                self.banks.push(bank);
                self.banks.len() - 1
            }
        };
        if self.output.is_none() {
            self.output = Output::open()
                .inspect_err(|error| eprintln!("Sortie audio : {error}"))
                .ok();
        }
        let Some(output) = &mut self.output else {
            return;
        };
        let Some(bank) = self.banks.get(index).or(self.custom.as_ref()) else {
            return;
        };
        let list = if release { &bank.release } else { &bank.press };
        self.count = self.count.wrapping_add(1);
        if let Err(error) = output.play(&list[self.count % list.len()], volume) {
            eprintln!("Son : {error}");
            // Périphérique retiré, par exemple : on rouvrira au prochain son.
            self.output = None;
        }
    }
}

fn run(commands: Receiver<Command>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut state = State {
        sound: sounds::DEFAULT_SOUND.into(),
        volume: 0,
        output: None,
        banks: Vec::new(),
        custom: None,
        count: 0,
    };
    let mut last = Instant::now();
    loop {
        let command = match &state.output {
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(output) => {
                let limit = if output.paused {
                    CLOSE_AFTER
                } else {
                    PAUSE_AFTER
                };
                commands.recv_timeout(limit.saturating_sub(last.elapsed()))
            }
        };
        match command {
            Ok(Command::Select(sound, volume)) => {
                state.sound = sound;
                state.volume = volume;
                continue;
            }
            Ok(Command::Key { release }) => {
                let sound = state.sound.clone();
                state.play(&sound, state.volume, release);
            }
            Ok(Command::Preview(sound, volume)) => state.play(&sound, volume, false),
            Ok(Command::Custom(samples)) => {
                // La sortie lit peut-être l'ancien son : on la ferme d'abord.
                state.output = None;
                state.custom = Bank::custom(samples);
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                match &mut state.output {
                    Some(output) if !output.paused => output.pause(),
                    _ => state.output = None,
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
        last = Instant::now();
    }
}
