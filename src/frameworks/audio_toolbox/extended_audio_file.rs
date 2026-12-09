/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `ExtendedAudioFile.h` (Extended Audio File Services)
//!
//! Currently implemented as a wrapper around Audio File Services.

// TODO: Audio format conversion, beyond changing the sample type of PCM

use super::audio_file::{
    kAudioFileBadPropertySizeError, kAudioFilePropertyDataFormat, kAudioFileReadPermission,
    property_size, AudioFileClose, AudioFileGetProperty, AudioFileID, AudioFileOpenURL,
    AudioFileReadBytes,
};
use super::audio_queue::is_supported_audio_format;
use super::audio_unit::AudioBufferList;
use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::carbon_core::{eofErr, OSStatus};
use crate::frameworks::core_audio_types::{
    debug_fourcc, fourcc, kAudioFormatFlagIsSignedInteger, kAudioFormatLinearPCM,
    AudioStreamBasicDescription,
};
use crate::frameworks::core_foundation::cf_url::CFURLRef;
use crate::frameworks::foundation::ns_url::to_rust_path;
use crate::mem::{guest_size_of, ConstPtr, ConstVoidPtr, MutPtr, MutVoidPtr, SafeRead};
use crate::Environment;
use std::collections::HashMap;

#[derive(Default)]
pub struct State {
    pub extended_audio_files: HashMap<ExtAudioFileRef, ExtAudioFileHostObject>,
}
impl State {
    pub fn get(framework_state: &mut crate::frameworks::State) -> &mut Self {
        &mut framework_state.audio_toolbox.extended_audio_file
    }
}

pub struct ExtAudioFileHostObject {
    guest_audio_file: AudioFileID,
    /// False for a wrapped file, which its caller closes.
    owns_audio_file: bool,
    client_data_format: Option<AudioStreamBasicDescription>,
    current_bytes_read: i64,
}

#[repr(C, packed)]
pub struct OpaqueExtAudioFile {
    _filler: u8,
}
unsafe impl SafeRead for OpaqueExtAudioFile {}

type ExtAudioFileRef = MutPtr<OpaqueExtAudioFile>;

/// Usually a FourCC.
type ExtAudioFilePropertyID = u32;
const kExtAudioFileProperty_FileDataFormat: ExtAudioFilePropertyID = fourcc(b"ffmt");
const kExtAudioFileProperty_ClientDataFormat: ExtAudioFilePropertyID = fourcc(b"cfmt");
const kExtAudioFileProperty_FileLengthFrames: ExtAudioFilePropertyID = fourcc(b"#frm");
const kExtAudioFileProperty_AudioFile: ExtAudioFilePropertyID = fourcc(b"afil");

fn ExtAudioFileOpenURL(
    env: &mut Environment,
    in_url: CFURLRef,
    out_ext_audio_file: MutPtr<ExtAudioFileRef>,
) -> OSStatus {
    return_if_null!(in_url);

    let path = to_rust_path(env, in_url);
    log_dbg!(
        "ExtAudioFileOpenURL({:?} '{:?}', {:?})",
        in_url,
        path,
        out_ext_audio_file
    );

    let audio_file_ptr: MutPtr<AudioFileID> = env.mem.alloc(guest_size_of::<AudioFileID>()).cast();
    let res = AudioFileOpenURL(env, in_url, kAudioFileReadPermission, 0, audio_file_ptr);
    let guest_audio_file = env.mem.read(audio_file_ptr);
    env.mem.free(audio_file_ptr.cast());
    if res != 0 {
        log!(
            "ExtAudioFileOpenURL({:?} '{:?}', {:?}) failed, error: {:?}",
            in_url,
            path,
            out_ext_audio_file,
            res
        );
        return res;
    }

    let host_object = ExtAudioFileHostObject {
        guest_audio_file,
        owns_audio_file: true,
        client_data_format: None,
        current_bytes_read: 0,
    };
    new_ext_audio_file(env, host_object, out_ext_audio_file);

    0 // success
}

fn ExtAudioFileWrapAudioFileID(
    env: &mut Environment,
    in_file_id: AudioFileID,
    in_for_writing: bool,
    out_ext_audio_file: MutPtr<ExtAudioFileRef>,
) -> OSStatus {
    return_if_null!(in_file_id);
    // TODO: writing
    assert!(!in_for_writing, "ExtAudioFile writing is unimplemented");
    let host_object = ExtAudioFileHostObject {
        guest_audio_file: in_file_id,
        owns_audio_file: false,
        client_data_format: None,
        current_bytes_read: 0,
    };
    new_ext_audio_file(env, host_object, out_ext_audio_file);
    0 // success
}

fn new_ext_audio_file(
    env: &mut Environment,
    host_object: ExtAudioFileHostObject,
    out_ext_audio_file: MutPtr<ExtAudioFileRef>,
) {
    let guest_extended_audio_file = env.mem.alloc_and_write(OpaqueExtAudioFile { _filler: 0 });
    State::get(&mut env.framework_state)
        .extended_audio_files
        .insert(guest_extended_audio_file, host_object);

    env.mem.write(out_ext_audio_file, guest_extended_audio_file);
}

fn ExtAudioFileGetProperty(
    env: &mut Environment,
    in_ext_audio_file: ExtAudioFileRef,
    in_property_id: ExtAudioFilePropertyID,
    io_property_data_size: MutPtr<u32>,
    out_property_data: MutVoidPtr,
) -> OSStatus {
    return_if_null!(in_ext_audio_file);

    if in_property_id == kExtAudioFileProperty_FileLengthFrames {
        if env.mem.read(io_property_data_size) != guest_size_of::<i64>() {
            log!("Warning: ExtAudioFileGetProperty() failed");
            return kAudioFileBadPropertySizeError;
        }
        let guest_audio_file = State::get(&mut env.framework_state)
            .extended_audio_files
            .get(&in_ext_audio_file)
            .unwrap()
            .guest_audio_file;
        let audio_file = &env
            .framework_state
            .audio_toolbox
            .audio_file
            .audio_files
            .get(&guest_audio_file)
            .unwrap()
            .audio_file;
        let frames_per_packet =
            AudioStreamBasicDescription::from_audio_description(audio_file.audio_description())
                .frames_per_packet;
        let length_frames = (audio_file.packet_count() * u64::from(frames_per_packet)) as i64;
        log_dbg!(
            "ExtAudioFileGetProperty({:?}, kExtAudioFileProperty_FileLengthFrames) => {}",
            in_ext_audio_file,
            length_frames
        );
        env.mem.write(out_property_data.cast(), length_frames);
        return 0; // success
    }

    if in_property_id == kExtAudioFileProperty_AudioFile {
        if env.mem.read(io_property_data_size) != guest_size_of::<AudioFileID>() {
            log!("Warning: ExtAudioFileGetProperty() failed");
            return kAudioFileBadPropertySizeError;
        }
        let guest_audio_file = State::get(&mut env.framework_state)
            .extended_audio_files
            .get(&in_ext_audio_file)
            .unwrap()
            .guest_audio_file;
        env.mem.write(out_property_data.cast(), guest_audio_file);
        return 0; // success
    }

    let audio_file_property_id = match in_property_id {
        kExtAudioFileProperty_FileDataFormat => kAudioFilePropertyDataFormat,
        _ => unimplemented!(
            "Unimplemented property ID: {}",
            debug_fourcc(in_property_id)
        ),
    };

    let required_size = property_size(audio_file_property_id).unwrap();
    if env.mem.read(io_property_data_size) != required_size {
        log!("Warning: ExtAudioFileGetProperty() failed");
        return kAudioFileBadPropertySizeError;
    }

    let host_object = env
        .framework_state
        .audio_toolbox
        .extended_audio_file
        .extended_audio_files
        .get(&in_ext_audio_file)
        .unwrap();

    AudioFileGetProperty(
        env,
        host_object.guest_audio_file,
        audio_file_property_id,
        io_property_data_size,
        out_property_data,
    )
}

fn ExtAudioFileSetProperty(
    env: &mut Environment,
    in_ext_audio_file: ExtAudioFileRef,
    in_property_id: ExtAudioFilePropertyID,
    in_property_data_size: u32,
    in_property_data: ConstVoidPtr,
) -> OSStatus {
    return_if_null!(in_ext_audio_file);

    assert_eq!(in_property_id, kExtAudioFileProperty_ClientDataFormat);
    assert_eq!(
        in_property_data_size,
        guest_size_of::<AudioStreamBasicDescription>()
    );

    let audio_desc_ptr: ConstPtr<AudioStreamBasicDescription> = in_property_data.cast();
    let client_audio_desc = env.mem.read(audio_desc_ptr);
    log_dbg!("ExtAudioFileSetProperty {:?}", client_audio_desc);
    let format_id = client_audio_desc.format_id;
    assert_eq!(format_id, kAudioFormatLinearPCM);
    assert!(is_supported_audio_format(&client_audio_desc));

    let host_object = env
        .framework_state
        .audio_toolbox
        .extended_audio_file
        .extended_audio_files
        .get_mut(&in_ext_audio_file)
        .unwrap();
    assert!(host_object.client_data_format.is_none());
    host_object.client_data_format = Some(client_audio_desc);

    let host_object = env
        .framework_state
        .audio_toolbox
        .extended_audio_file
        .extended_audio_files
        .get(&in_ext_audio_file)
        .unwrap();
    let other_host_object = env
        .framework_state
        .audio_toolbox
        .audio_file
        .audio_files
        .get(&host_object.guest_audio_file)
        .unwrap();
    let audio_desc = AudioStreamBasicDescription::from_audio_description(
        other_host_object.audio_file.audio_description(),
    );
    // TODO: support other audio format conversions
    if audio_desc != client_audio_desc {
        assert!(
            is_sample_type_change(&audio_desc, &client_audio_desc),
            "Unsupported conversion from {:?} to {:?}",
            audio_desc,
            client_audio_desc,
        );
    }

    0 // success
}

fn ExtAudioFileRead(
    env: &mut Environment,
    in_ext_audio_file: ExtAudioFileRef,
    io_number_frames: MutPtr<u32>,
    io_data: MutPtr<AudioBufferList<1>>,
) -> OSStatus {
    return_if_null!(in_ext_audio_file);

    let mut audio_buffer_list = env.mem.read(io_data);
    let num_buffers = audio_buffer_list.number_buffers;
    assert_eq!(num_buffers, 1);

    let host_object = env
        .framework_state
        .audio_toolbox
        .extended_audio_file
        .extended_audio_files
        .get(&in_ext_audio_file)
        .unwrap();

    audio_buffer_list.buffers[0].number_channels =
        host_object.client_data_format.unwrap().channels_per_frame;

    let number_frames = env.mem.read(io_number_frames);
    let client_format = host_object.client_data_format.unwrap();
    let guest_audio_file = host_object.guest_audio_file;
    let current_bytes_read = host_object.current_bytes_read;
    let file_format = file_data_format(env, guest_audio_file);
    let convert = file_format != client_format;
    // Reading is in the file's format, into a temporary buffer if the
    // samples need converting.
    let bytes_per_frame = file_format.bytes_per_frame;
    let number_of_bytes = number_frames.checked_mul(bytes_per_frame).unwrap();
    let buffer = if convert {
        env.mem.alloc(number_of_bytes)
    } else {
        audio_buffer_list.buffers[0].data
    };
    let number_of_bytes_ptr = env.mem.alloc_and_write(number_of_bytes);
    let res = AudioFileReadBytes(
        env,
        guest_audio_file,
        false,
        current_bytes_read,
        number_of_bytes_ptr,
        buffer,
    );
    let number_of_bytes_read = env.mem.read(number_of_bytes_ptr);
    env.mem.free(number_of_bytes_ptr.cast());
    if convert {
        let frames_read = number_of_bytes_read / bytes_per_frame;
        let samples = env
            .mem
            .bytes_at(buffer.cast(), frames_read * bytes_per_frame)
            .to_vec();
        let converted = convert_samples(&samples, &file_format, &client_format);
        env.mem
            .bytes_at_mut(
                audio_buffer_list.buffers[0].data.cast(),
                converted.len() as u32,
            )
            .copy_from_slice(&converted);
        env.mem.free(buffer);
    }
    if res != 0 {
        if res == eofErr {
            env.mem.write(io_number_frames, 0);
            return 0;
        }
        log!(
            "ExtAudioFileRead({:?}, {:?}, {:?}) failed, error: {:?}",
            in_ext_audio_file,
            io_number_frames,
            io_data,
            res
        );
        return res;
    }
    let frames_read = number_of_bytes_read.checked_div(bytes_per_frame).unwrap();
    env.mem.write(io_number_frames, frames_read);
    audio_buffer_list.buffers[0].data_byte_size = frames_read * client_format.bytes_per_frame;

    let host_object = env
        .framework_state
        .audio_toolbox
        .extended_audio_file
        .extended_audio_files
        .get_mut(&in_ext_audio_file)
        .unwrap();
    host_object.current_bytes_read += number_of_bytes_read as i64;

    env.mem.write(io_data, audio_buffer_list);

    0 // success
}

fn ExtAudioFileSeek(
    env: &mut Environment,
    in_ext_audio_file: ExtAudioFileRef,
    in_frame_offset: i64,
) -> OSStatus {
    return_if_null!(in_ext_audio_file);

    let host_object = State::get(&mut env.framework_state)
        .extended_audio_files
        .get(&in_ext_audio_file)
        .unwrap();
    let guest_audio_file = host_object.guest_audio_file;
    // Reading is by byte, in the file's format.
    let bytes_per_frame = file_data_format(env, guest_audio_file).bytes_per_frame;
    assert!(
        bytes_per_frame != 0,
        "Can't seek in a compressed audio file"
    );

    log_dbg!(
        "ExtAudioFileSeek({:?}, {})",
        in_ext_audio_file,
        in_frame_offset
    );
    State::get(&mut env.framework_state)
        .extended_audio_files
        .get_mut(&in_ext_audio_file)
        .unwrap()
        .current_bytes_read = in_frame_offset * i64::from(bytes_per_frame);

    0 // success
}

fn ExtAudioFileTell(
    env: &mut Environment,
    in_ext_audio_file: ExtAudioFileRef,
    out_frame_offset: MutPtr<i64>,
) -> OSStatus {
    return_if_null!(in_ext_audio_file);

    let host_object = State::get(&mut env.framework_state)
        .extended_audio_files
        .get(&in_ext_audio_file)
        .unwrap();
    let current_bytes_read = host_object.current_bytes_read;
    let guest_audio_file = host_object.guest_audio_file;
    // In the file's frames, as for ExtAudioFileSeek.
    let bytes_per_frame = file_data_format(env, guest_audio_file).bytes_per_frame;
    assert!(
        bytes_per_frame != 0,
        "Can't tell in a compressed audio file"
    );
    let frame_offset = current_bytes_read / i64::from(bytes_per_frame);
    log_dbg!(
        "ExtAudioFileTell({:?}, {:?}) => {}",
        in_ext_audio_file,
        out_frame_offset,
        frame_offset
    );
    env.mem.write(out_frame_offset, frame_offset);

    0 // success
}

fn ExtAudioFileDispose(env: &mut Environment, in_ext_audio_file: ExtAudioFileRef) -> OSStatus {
    return_if_null!(in_ext_audio_file);

    let host_object = env
        .framework_state
        .audio_toolbox
        .extended_audio_file
        .extended_audio_files
        .get(&in_ext_audio_file)
        .unwrap();

    if host_object.owns_audio_file {
        let res = AudioFileClose(env, host_object.guest_audio_file);
        assert_eq!(res, 0); // success
    }

    let _host_object = env
        .framework_state
        .audio_toolbox
        .extended_audio_file
        .extended_audio_files
        .remove(&in_ext_audio_file)
        .unwrap();
    env.mem.free(in_ext_audio_file.cast());

    0 // success
}

fn file_data_format(env: &Environment, audio_file: AudioFileID) -> AudioStreamBasicDescription {
    let audio_file = &env
        .framework_state
        .audio_toolbox
        .audio_file
        .audio_files
        .get(&audio_file)
        .unwrap()
        .audio_file;
    AudioStreamBasicDescription::from_audio_description(audio_file.audio_description())
}

/// Whether two linear PCM formats differ only in their samples' size (8 or
/// 16 bits) and signedness, which [convert_samples] handles.
fn is_sample_type_change(
    from: &AudioStreamBasicDescription,
    to: &AudioStreamBasicDescription,
) -> bool {
    let sample_type = !kAudioFormatFlagIsSignedInteger;
    [from, to].iter().all(|format| {
        format.format_id == kAudioFormatLinearPCM
            && matches!(format.bits_per_channel, 8 | 16)
            && is_supported_audio_format(format)
    }) && from.sample_rate == to.sample_rate
        && from.channels_per_frame == to.channels_per_frame
        && from.format_flags & sample_type == to.format_flags & sample_type
}

/// Converts little-endian integer samples (see [is_sample_type_change]).
fn convert_samples(
    samples: &[u8],
    from: &AudioStreamBasicDescription,
    to: &AudioStreamBasicDescription,
) -> Vec<u8> {
    let is_signed = |format: &AudioStreamBasicDescription| {
        format.format_flags & kAudioFormatFlagIsSignedInteger != 0
    };
    let (from_signed, to_signed) = (is_signed(from), is_signed(to));
    let width = usize::try_from(from.bits_per_channel / 8).unwrap();
    let mut out = Vec::new();
    for sample in samples.chunks_exact(width) {
        // As a signed 16-bit value.
        let value: i16 = match (width, from_signed) {
            (1, false) => (i16::from(sample[0]) - 128) << 8,
            (1, true) => i16::from(sample[0] as i8) << 8,
            (_, false) => (u16::from_le_bytes([sample[0], sample[1]]) ^ 0x8000) as i16,
            (_, true) => i16::from_le_bytes([sample[0], sample[1]]),
        };
        match (to.bits_per_channel, to_signed) {
            (8, false) => out.push(((value >> 8) + 128) as u8),
            (8, true) => out.push((value >> 8) as u8),
            (_, false) => out.extend_from_slice(&((value as u16) ^ 0x8000).to_le_bytes()),
            (_, true) => out.extend_from_slice(&value.to_le_bytes()),
        }
    }
    out
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(ExtAudioFileOpenURL(_, _)),
    export_c_func!(ExtAudioFileWrapAudioFileID(_, _, _)),
    export_c_func!(ExtAudioFileGetProperty(_, _, _, _)),
    export_c_func!(ExtAudioFileSetProperty(_, _, _, _)),
    export_c_func!(ExtAudioFileRead(_, _, _)),
    export_c_func!(ExtAudioFileSeek(_, _)),
    export_c_func!(ExtAudioFileTell(_, _)),
    export_c_func!(ExtAudioFileDispose(_)),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frameworks::core_audio_types::kAudioFormatFlagIsPacked;

    fn pcm(bits: u32, signed: bool) -> AudioStreamBasicDescription {
        AudioStreamBasicDescription {
            sample_rate: 11025.0,
            format_id: kAudioFormatLinearPCM,
            format_flags: kAudioFormatFlagIsPacked
                | if signed {
                    kAudioFormatFlagIsSignedInteger
                } else {
                    0
                },
            bytes_per_packet: bits / 8,
            frames_per_packet: 1,
            bytes_per_frame: bits / 8,
            channels_per_frame: 1,
            bits_per_channel: bits,
            _reserved: 0,
        }
    }

    #[test]
    fn unsigned_8_bit_to_signed_16_bit() {
        let (from, to) = (pcm(8, false), pcm(16, true));
        assert!(is_sample_type_change(&from, &to));
        let out = convert_samples(&[0, 128, 255], &from, &to);
        assert_eq!(out, [0x00, 0x80, 0x00, 0x00, 0x00, 0x7f]);
        assert_eq!(convert_samples(&out, &to, &from), [0, 128, 255]);
        let mut stereo = to;
        stereo.channels_per_frame = 2;
        assert!(!is_sample_type_change(&from, &stereo));
    }
}
