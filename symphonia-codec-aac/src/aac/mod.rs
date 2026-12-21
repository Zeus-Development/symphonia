// Symphonia
// Copyright (c) 2019-2026 The Project Symphonia Developers.
//
// Previous Author: Kostya Shishkov <kostya.shiskov@gmail.com>
//
// This source file includes code originally written for the NihAV
// project. With the author's permission, it has been relicensed for,
// and ported to the Symphonia project.
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use symphonia_core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioSpec, GenericAudioBufferRef,
};
use symphonia_core::codecs::CodecInfo;
use symphonia_core::codecs::audio::well_known::CODEC_ID_AAC;
use symphonia_core::codecs::audio::{AudioCodecParameters, AudioDecoderOptions};
use symphonia_core::codecs::audio::{AudioDecoder, FinalizeResult};
use symphonia_core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia_core::errors::{Result, decode_error, unsupported_error};
use symphonia_core::io::{BitReaderLtr, FiniteBitStream, ReadBitsLtr};
use symphonia_core::packet::PacketRef;
use symphonia_core::{codec_profile, support_audio_codec};

use symphonia_common::mpeg::audio::{AudioObjectType, AudioSpecificConfig};

mod codebooks;
mod common;
mod cpe;
mod dsp;
mod ics;
mod window;

use common::*;

/// Advanced Audio Coding (AAC) decoder.
///
/// Implements a decoder for Advanced Audio Decoding Low-Complexity (AAC-LC) as defined in
/// ISO/IEC 13818-7 and ISO/IEC 14496-3.
pub struct AacDecoder {
    // info: NACodecInfoRef,
    asc: AudioSpecificConfig,
    pairs: Vec<cpe::ChannelPair>,
    dsp: dsp::Dsp,
    sbinfo: GASubbandInfo,
    params: AudioCodecParameters,
    buf: AudioBuffer<f32>,
    // VIPER-PATCH(aac-element-tags): the program config element's channel elements in channel
    // order, as (element ID, element_instance_tag); empty for a channelConfiguration above 0.
    layout: Vec<(u32, u32)>,
}

impl AacDecoder {
    pub fn try_new(params: &AudioCodecParameters, _opts: &AudioDecoderOptions) -> Result<Self> {
        // This decoder only supports AAC.
        if params.codec != CODEC_ID_AAC {
            return unsupported_error("aac: invalid codec");
        }

        // If extra data present, parse the audio specific config
        let asc = if let Some(extra_data_buf) = &params.extra_data {
            validate!(extra_data_buf.len() >= 2);
            AudioSpecificConfig::read(extra_data_buf)?
        }
        else {
            // Otherwise, assume there is no ASC and use the codec parameters for ADTS.
            let mut asc = AudioSpecificConfig::default();

            asc.object_type = AudioObjectType::Lc;
            asc.samples = 1024;

            asc.sample_rate = match params.sample_rate {
                Some(rate) => rate,
                None => return unsupported_error("aac: sample rate is required"),
            };

            asc.channels = params.channels.clone();

            asc
        };

        // The channel configuration must be known.
        //
        // TODO: Support getting this from program configuration element (PCE). However, this would
        // require deferring the rest of the initialization until the PCE has been read.
        let channels = match &asc.channels {
            Some(channels) => channels.clone(),
            _ => return unsupported_error("aac: channels or channel layout is required"),
        };

        // Check complexity.
        if asc.object_type != AudioObjectType::Lc
            || asc.sbr_present
            || channels.count() > 2
            || asc.samples != 1024
        {
            return unsupported_error("aac: aac too complex");
        }

        // Clone and amend the codec parameters with information from the extra data.
        let mut params = params.clone();

        params.with_channels(channels.clone()).with_sample_rate(asc.sample_rate);

        let sbinfo = GASubbandInfo::find(asc.sample_rate);

        let buf = AudioBuffer::new(AudioSpec::new(asc.sample_rate, channels), asc.samples);

        // VIPER-PATCH(aac-element-tags): with a program config element, its elements have their
        // channels from the start, whatever order a raw data block sends them in.
        let layout = params.extra_data.as_deref().and_then(program_config_layout).unwrap_or_default();
        let mut pairs = Vec::new();
        let mut channel = 0;
        for &(id, _) in &layout {
            pairs.push(cpe::ChannelPair::new(id == 1, channel, sbinfo));
            channel += if id == 1 { 2 } else { 1 };
        }

        Ok(AacDecoder { asc, pairs, dsp: dsp::Dsp::new(), sbinfo, params, buf, layout })
    }

    fn set_pair(&mut self, pair_no: usize, channel: usize, pair: bool) -> Result<()> {
        if self.pairs.len() <= pair_no {
            self.pairs.push(cpe::ChannelPair::new(pair, channel, self.sbinfo));
        }
        else {
            validate!(self.pairs[pair_no].channel == channel);
            validate!(self.pairs[pair_no].is_pair == pair);
        }

        let max_channels = self.asc.channels.as_ref().map_or(0, |channels| channels.count());
        validate!(if pair { channel + 1 } else { channel } < max_channels);

        Ok(())
    }

    // VIPER-PATCH(aac-element-tags): the channel pair element `id` with `tag` decodes into: the
    // program config element's slot of that element (ISO/IEC 14496-3, 4.5.2.1), else the next one
    // in stream order, the channel configuration's.
    fn slot(&mut self, id: u32, tag: u32, next: (usize, usize)) -> Result<usize> {
        if self.layout.is_empty() {
            self.set_pair(next.0, next.1, id == 1)?;
            return Ok(next.0);
        }
        match self.layout.iter().position(|&element| element == (id, tag)) {
            Some(slot) => Ok(slot),
            None => decode_error("aac: an element the program config element does not name"),
        }
    }

    fn decode_ga<B: ReadBitsLtr + FiniteBitStream>(&mut self, bs: &mut B) -> Result<()> {
        let mut cur_pair = 0;
        let mut cur_ch = 0;
        // VIPER-PATCH(aac-element-tags): the slots this raw data block decoded.
        let mut decoded = Vec::new();
        while bs.bits_left() > 3 {
            let id = bs.read_bits_leq32(3)?;

            match id {
                0 => {
                    // ID_SCE
                    // VIPER-PATCH(aac-element-tags): its slot by its tag
                    let tag = bs.read_bits_leq32(4)?;
                    let slot = self.slot(id, tag, (cur_pair, cur_ch))?;
                    self.pairs[slot].decode_ga_sce(bs, self.asc.object_type)?;
                    decoded.push(slot);
                    cur_pair += 1;
                    cur_ch += 1;
                }
                1 => {
                    // ID_CPE
                    // VIPER-PATCH(aac-element-tags): its slot by its tag
                    let tag = bs.read_bits_leq32(4)?;
                    let slot = self.slot(id, tag, (cur_pair, cur_ch))?;
                    self.pairs[slot].decode_ga_cpe(bs, self.asc.object_type)?;
                    decoded.push(slot);
                    cur_pair += 1;
                    cur_ch += 2;
                }
                2 => {
                    // ID_CCE
                    return unsupported_error("aac: coupling channel element");
                }
                3 => {
                    // ID_LFE
                    // VIPER-PATCH(aac-element-tags): its slot by its tag
                    let tag = bs.read_bits_leq32(4)?;
                    let slot = self.slot(id, tag, (cur_pair, cur_ch))?;
                    self.pairs[slot].decode_ga_sce(bs, self.asc.object_type)?;
                    decoded.push(slot);
                    cur_pair += 1;
                    cur_ch += 1;
                }
                4 => {
                    // ID_DSE
                    let _id = bs.read_bits_leq32(4)?;
                    let align = bs.read_bool()?;
                    let mut count = bs.read_bits_leq32(8)?;
                    if count == 255 {
                        count += bs.read_bits_leq32(8)?;
                    }
                    if align {
                        bs.realign(); // ????
                    }
                    bs.ignore_bits(count * 8)?; // no SBR payload or such
                }
                5 => {
                    // ID_PCE
                    // VIPER-PATCH(aac-program-config-element): an in-band program config element
                    // is read past; the channels are the configuration's (ISO/IEC 14496-3, 4.4.2.1)
                    skip_program_config(bs)?;
                }
                6 => {
                    // ID_FIL
                    let mut count = bs.read_bits_leq32(4)? as usize;
                    if count == 15 {
                        count += bs.read_bits_leq32(8)? as usize;
                        count -= 1;
                    }

                    // Check if the ID_FIL element contains SBR data. Note that ID_FIL elements with
                    // SBR data may not contain other extension payloads.
                    if count > 0 {
                        let ext_type = bs.read_bits_leq32(4)?;

                        match ext_type {
                            // EXT_SBR_DATA (0xd)
                            // EXT_SBR_DATA_CRC (0xe)
                            0xd | 0xe => self.asc.sbr_present = true,
                            // EXT_FILL (0x0)
                            // EXT_FILL_DATA (0x1)
                            // EXT_DATA_ELEMENT (0x2)
                            // EXT_DYNAMIC_RANGE (0xb)
                            // EXT_SAC_DATA (0xc)
                            _ => (),
                        }

                        // Ignore extension payload(s).
                        bs.ignore_bits(4)?;
                        for _ in 0..count - 1 {
                            bs.ignore_bits(8)?;
                        }
                    }
                }
                7 => {
                    // ID_TERM
                    break;
                }
                _ => unreachable!(),
            };
        }
        let rate_idx = GASubbandInfo::find_idx(self.asc.sample_rate);
        // VIPER-PATCH(aac-element-tags): each slot decoded, once.
        decoded.sort_unstable();
        decoded.dedup();
        for pair in decoded {
            self.pairs[pair].synth_audio(&mut self.dsp, &mut self.buf, rate_idx);
        }
        Ok(())
    }

    // fn flush(&mut self) {
    //     for pair in self.pairs.iter_mut() {
    //         pair.ics[0].delay = [0.0; 1024];
    //         pair.ics[1].delay = [0.0; 1024];
    //     }
    // }

    fn decode_inner(&mut self, packet: &PacketRef<'_>) -> Result<()> {
        // Clear the audio output buffer.
        self.buf.clear();
        self.buf.render_uninit(None);

        let mut bs = BitReaderLtr::new(packet.data);

        // Choose decode step based on the object type.
        match self.asc.object_type {
            AudioObjectType::Lc => self.decode_ga(&mut bs)?,
            _ => return unsupported_error("aac: object type"),
        }

        Ok(())
    }
}

impl AudioDecoder for AacDecoder {
    fn reset(&mut self) {
        for pair in self.pairs.iter_mut() {
            pair.reset();
        }
    }

    fn codec_info(&self) -> &CodecInfo {
        // Only one codec is supported.
        &Self::supported_codecs().first().expect("at least one codec registered").info
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        if let Err(e) = self.decode_inner(packet) {
            self.buf.clear();
            Err(e)
        }
        else {
            Ok(self.buf.as_generic_audio_buffer_ref())
        }
    }

    fn finalize(&mut self) -> FinalizeResult {
        Default::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.buf.as_generic_audio_buffer_ref()
    }
}

impl RegisterableAudioDecoder for AacDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>>
    where
        Self: Sized,
    {
        Ok(Box::new(AacDecoder::try_new(params, opts)?))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        use symphonia_core::codecs::audio::well_known::profiles::CODEC_PROFILE_AAC_LC;

        &[support_audio_codec!(
            CODEC_ID_AAC,
            "aac",
            "Advanced Audio Coding",
            &[codec_profile!(CODEC_PROFILE_AAC_LC, "aac-lc", "Low Complexity"),]
        )]
    }
}

// VIPER-PATCH(aac-program-config-element): a program config element read past (ISO/IEC 14496-3,
// Table 4.2), after its element ID; its byte alignment is relative to the raw data block's start,
// the packet's.
fn skip_program_config<B: ReadBitsLtr>(bs: &mut B) -> Result<()> {
    read_program_config(bs).map(|_| ())
}

// VIPER-PATCH(aac-element-tags): a program config element read whole, its channel elements in
// channel order (front, side, back, then LFE) as (element ID, element_instance_tag).
fn read_program_config<B: ReadBitsLtr>(bs: &mut B) -> Result<Vec<(u32, u32)>> {
    // element_instance_tag, object_type and sampling_frequency_index.
    bs.ignore_bits(10)?;
    let front = bs.read_bits_leq32(4)?;
    let side = bs.read_bits_leq32(4)?;
    let back = bs.read_bits_leq32(4)?;
    let lfe = bs.read_bits_leq32(2)?;
    let assoc = bs.read_bits_leq32(3)?;
    let cc = bs.read_bits_leq32(4)?;
    for skipped in [4, 4, 3] {
        if bs.read_bool()? {
            bs.ignore_bits(skipped)?;
        }
    }
    let mut layout = Vec::new();
    for _ in 0..front + side + back {
        let id = u32::from(bs.read_bool()?);
        layout.push((id, bs.read_bits_leq32(4)?));
    }
    for _ in 0..lfe {
        layout.push((3, bs.read_bits_leq32(4)?));
    }
    bs.ignore_bits(4 * assoc + 5 * cc)?;
    bs.realign();
    let comment = bs.read_bits_leq32(8)?;
    bs.ignore_bits(8 * comment)?;
    Ok(layout)
}

// VIPER-PATCH(aac-element-tags): the program config element's channel elements of an AAC-LC
// AudioSpecificConfig whose channelConfiguration is 0 (ISO/IEC 14496-3, 1.6.2.1 and 4.4.1),
// `None` for any other configuration.
fn program_config_layout(asc: &[u8]) -> Option<Vec<(u32, u32)>> {
    let mut bs = BitReaderLtr::new(asc);
    let object_type = bs.read_bits_leq32(5).ok()?;
    if object_type != 2 {
        return None;
    }
    if bs.read_bits_leq32(4).ok()? == 15 {
        bs.ignore_bits(24).ok()?;
    }
    if bs.read_bits_leq32(4).ok()? != 0 {
        return None;
    }
    // GASpecificConfig: frameLengthFlag, dependsOnCoreCoder (and coreCoderDelay), extensionFlag.
    bs.ignore_bits(1).ok()?;
    if bs.read_bool().ok()? {
        bs.ignore_bits(14).ok()?;
    }
    bs.ignore_bits(1).ok()?;
    read_program_config(&mut bs).ok()
}
