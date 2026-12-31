use std::{fmt, io::Cursor, sync::Arc, time::Duration};

#[derive(Clone)]
pub struct SharedAudioBytes(Arc<[u8]>);

impl AsRef<[u8]> for SharedAudioBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

pub type AudioDecoder = rodio::Decoder<Cursor<SharedAudioBytes>>;

pub fn decoder_from_audio_bytes(
    bytes: Arc<[u8]>,
) -> Result<AudioDecoder, rodio::decoder::DecoderError> {
    rodio::Decoder::try_from(Cursor::new(SharedAudioBytes(bytes)))
}

pub struct AudioPlayback {
    output: rodio::MixerDeviceSink,
    player: rodio::Player,
}

impl AudioPlayback {
    pub fn new() -> Result<Self, rodio::DeviceSinkError> {
        let output = crate::media::audio_output::open_default_sink()?;
        let player = rodio::Player::connect_new(output.mixer());
        Ok(Self { output, player })
    }

    pub fn play(
        &mut self,
        bytes: Arc<[u8]>,
        resume_at: f32,
    ) -> Result<(), rodio::decoder::DecoderError> {
        let decoder = decoder_from_audio_bytes(bytes)?;
        self.player.stop();
        self.player = rodio::Player::connect_new(self.output.mixer());
        self.player.append(decoder);
        if resume_at.is_finite()
            && resume_at > 0.0
            && let Err(error) = self
                .player
                .try_seek(Duration::from_secs_f32(resume_at.max(0.0)))
        {
            log::debug!("file preview audio seek to {resume_at}s failed: {error}");
        }
        self.player.play();
        Ok(())
    }

    pub fn pause(&self) {
        self.player.pause();
    }

    pub fn position_secs(&self) -> f32 {
        self.player.get_pos().as_secs_f32()
    }

    pub fn empty(&self) -> bool {
        self.player.empty()
    }
}
impl fmt::Debug for AudioPlayback {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AudioPlayback")
            .field("output", &self.output)
            .field("empty", &self.player.empty())
            .finish()
    }
}
