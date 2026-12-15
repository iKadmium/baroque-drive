// SPDX-License-Identifier: GPL-3.0-only
use crate::dsp::{Analyzer, Profile};
use std::{fs::File, path::Path};
use symphonia::core::{audio::SampleBuffer, errors::Error, probe::Hint};

pub fn read(path: &Path) -> Result<Profile, String> {
    let stream = Box::new(File::open(path).map_err(|e| e.to_string())?);
    let mut reader = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            symphonia::core::io::MediaSourceStream::new(stream, Default::default()),
            &Default::default(),
            &Default::default(),
        )
        .map_err(|e| e.to_string())?
        .format;
    let track = reader.default_track().ok_or("Missing audio track")?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .map_err(|e| e.to_string())?;
    let rate = track
        .codec_params
        .sample_rate
        .ok_or("Missing sample rate")?;
    let mut analyzer = Analyzer::new(rate as f32);
    loop {
        let packet = match reader.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = decoder.decode(&packet).map_err(|e| e.to_string())?;
        let channels = audio.spec().channels.count();
        if !(1..=2).contains(&channels) || audio.spec().rate != rate {
            return Err("Choose mono or stereo audio at a constant sample rate".into());
        }
        let mut buffer = SampleBuffer::<f32>::new(audio.capacity() as u64, *audio.spec());
        buffer.copy_interleaved_ref(audio);
        for frame in buffer.samples().chunks_exact(channels) {
            analyzer.push(frame[0], frame[channels - 1])
        }
    }
    analyzer.profile()
}
