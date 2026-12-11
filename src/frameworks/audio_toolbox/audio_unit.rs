/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `AudioUnit.h` (Audio Unit Services)
//!
//! [Audio Unit Programming Guide](https://developer.apple.com/library/archive/documentation/MusicAudio/Conceptual/AudioUnitProgrammingGuide/TheAudioUnit/TheAudioUnit.html)

use std::time::{Duration, Instant};

use crate::audio::openal::al_types::{ALuint, ALvoid};
use crate::audio::openal::{AL_BUFFERS_PROCESSED, AL_PLAYING, AL_SOURCE_STATE};

use crate::abi::CallFromHost;
use crate::dyld::FunctionExports;
use crate::environment::Environment;
use crate::export_c_func;
use crate::frameworks::audio_toolbox::audio_components;
use crate::frameworks::audio_toolbox::audio_queue::{
    is_supported_audio_format, log_if_broken_audio_format,
};
use crate::frameworks::carbon_core::{paramErr, OSStatus};
use crate::frameworks::core_audio_types::{
    kAudioFormatFlagIsFloat, kAudioFormatFlagIsNonInterleaved, kAudioFormatFlagIsPacked,
    kAudioFormatFlagIsSignedInteger, kAudioFormatLinearPCM, kAudioTimeStampHostTimeValid,
    kAudioTimeStampSampleTimeValid, AudioStreamBasicDescription, AudioTimeStamp,
};
use crate::frameworks::core_foundation::cf_run_loop::CFRunLoopGetMain;
use crate::frameworks::foundation::ns_run_loop;
use crate::mem::{guest_size_of, ConstVoidPtr, MutPtr, MutVoidPtr, SafeRead};

use super::audio_components::{
    AURenderCallback, AURenderCallbackStruct, AudioComponentInstance, AudioUnitKind, InputBus,
};
use super::audio_queue::decode_buffer;
use super::audio_session;

pub type AudioUnit = AudioComponentInstance;
type AudioUnitPropertyID = u32;
type AudioUnitScope = u32;
type AudioUnitElement = u32;

#[repr(C, packed)]
pub struct AudioBufferList<const COUNT: usize> {
    pub number_buffers: u32,
    pub buffers: [AudioBuffer; COUNT],
}
unsafe impl SafeRead for AudioBufferList<1> {}
unsafe impl SafeRead for AudioBufferList<2> {}

#[repr(C, packed)]
pub struct AudioBuffer {
    pub number_channels: u32,
    pub data_byte_size: u32,
    pub data: MutVoidPtr,
}
unsafe impl SafeRead for AudioBuffer {}

// TODO: Other scopes
const kAudioUnitScope_Global: AudioUnitScope = 0;
const kAudioUnitScope_Input: AudioUnitScope = 1;
const kAudioUnitScope_Output: AudioUnitScope = 2;

const kAudioUnitProperty_SampleRate: AudioUnitPropertyID = 2;
const kAudioUnitProperty_SetRenderCallback: AudioUnitPropertyID = 23;
const kAudioUnitProperty_MaximumFramesPerSlice: AudioUnitPropertyID = 14;
const kAudioUnitProperty_StreamFormat: AudioUnitPropertyID = 8;

const kAudioUnitProperty_ShouldAllocateBuffer: AudioUnitPropertyID = 51;
const kAudioUnitProperty_MakeConnection: AudioUnitPropertyID = 1;
const kAudioUnitProperty_ElementCount: AudioUnitPropertyID = 11;
const kAudioOutputUnitProperty_IsRunning: AudioUnitPropertyID = 2001;

type AudioUnitParameterID = u32;
const kMultiChannelMixerParam_Volume: AudioUnitParameterID = 0;
const kMultiChannelMixerParam_Enable: AudioUnitParameterID = 1;
const kMultiChannelMixerParam_Pan: AudioUnitParameterID = 2;
const k3DMixerParam_Azimuth: AudioUnitParameterID = 0;
/// In decibels.
const k3DMixerParam_Gain: AudioUnitParameterID = 3;
const k3DMixerParam_PlaybackRate: AudioUnitParameterID = 4;
const k3DMixerParam_Enable: AudioUnitParameterID = 5;
/// Output units' volume (from the Mac's AUHAL; games set it on RemoteIO).
const kHALOutputParam_Volume: AudioUnitParameterID = 14;

#[repr(C, packed)]
struct AudioUnitConnection {
    source_audio_unit: AudioUnit,
    source_output_number: u32,
    dest_input_number: u32,
}
unsafe impl SafeRead for AudioUnitConnection {}

const kAudioOutputUnitProperty_EnableIO: AudioUnitPropertyID = 2003;
const kAudioOutputUnitProperty_SetInputCallback: AudioUnitPropertyID = 2005;

// VoiceProcessingIO only.
const kAUVoiceIOProperty_BypassVoiceProcessing: AudioUnitPropertyID = 2100;
const kAUVoiceIOProperty_VoiceProcessingEnableAGC: AudioUnitPropertyID = 2101;
const kAUVoiceIOProperty_DuckNonVoiceAudio: AudioUnitPropertyID = 2102;

/// Output units' element (bus) 0 is the speaker, element 1 the microphone.
const OUTPUT_ELEMENT: AudioUnitElement = 0;
const INPUT_ELEMENT: AudioUnitElement = 1;

/// Whether `unit` is an output unit, the only kind the run loop renders.
fn is_output(env: &mut Environment, unit: AudioUnit) -> bool {
    audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get(&unit)
        .is_none_or(|unit| unit.kind == AudioUnitKind::Output)
}

fn AudioUnitInitialize(env: &mut Environment, in_unit: AudioUnit) -> OSStatus {
    if !is_output(env, in_unit) {
        return 0; // Mixers and converters are pulled from.
    }
    let run_loop = CFRunLoopGetMain(env);
    ns_run_loop::add_audio_unit(env, run_loop, in_unit);
    0 // success
}

fn AudioUnitUninitialize(env: &mut Environment, in_unit: AudioUnit) -> OSStatus {
    if !is_output(env, in_unit) {
        return 0;
    }
    let run_loop = CFRunLoopGetMain(env);
    match ns_run_loop::remove_audio_unit(env, run_loop, in_unit) {
        Ok(_) => 0,
        Err(_) => paramErr, // TODO: handle different errors
    }
}

const kAudioUnitRenderAction_PreRender: u32 = 1 << 2;
const kAudioUnitRenderAction_PostRender: u32 = 1 << 3;

fn AudioUnitAddRenderNotify(
    env: &mut Environment,
    in_unit: AudioUnit,
    in_proc: AURenderCallback,
    in_proc_user_data: ConstVoidPtr,
) -> OSStatus {
    let Some(host_object) = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get_mut(&in_unit)
    else {
        return paramErr;
    };
    host_object.render_notifies.push(AURenderCallbackStruct {
        input_proc: in_proc,
        input_proc_ref_con: in_proc_user_data,
    });
    0 // success
}

fn AudioUnitRemoveRenderNotify(
    env: &mut Environment,
    in_unit: AudioUnit,
    in_proc: AURenderCallback,
    in_proc_user_data: ConstVoidPtr,
) -> OSStatus {
    let Some(host_object) = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get_mut(&in_unit)
    else {
        return paramErr;
    };
    host_object.render_notifies.retain(|notify| {
        let (proc_, user_data) = (notify.input_proc, notify.input_proc_ref_con);
        proc_.to_ptr() != in_proc.to_ptr() || user_data != in_proc_user_data
    });
    0 // success
}

fn AudioUnitSetProperty(
    env: &mut Environment,
    in_unit: AudioUnit,
    in_id: AudioUnitPropertyID,
    in_scope: AudioUnitScope,
    in_element: AudioUnitElement,
    in_data: ConstVoidPtr,
    in_data_size: u32,
) -> OSStatus {
    let Some(host_object) = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get_mut(&in_unit)
    else {
        return paramErr;
    };

    let result;
    match in_id {
        kAudioUnitProperty_MakeConnection => {
            assert_eq!(in_data_size, guest_size_of::<AudioUnitConnection>());
            let AudioUnitConnection {
                source_audio_unit,
                source_output_number,
                dest_input_number,
            } = env.mem.read(in_data.cast::<AudioUnitConnection>());
            // The struct's bus is the one used; games pass element 0.
            let bus = host_object
                .input_buses
                .entry(dest_input_number)
                .or_default();
            bus.connection =
                (!source_audio_unit.is_null()).then_some((source_audio_unit, source_output_number));
            result = 0;
        }
        kAudioUnitProperty_ElementCount if host_object.kind != AudioUnitKind::Output => {
            assert_eq!(in_data_size, guest_size_of::<u32>());
            if in_scope == kAudioUnitScope_Input {
                host_object.element_count = env.mem.read(in_data.cast::<u32>());
            }
            result = 0;
        }
        kAudioUnitProperty_SetRenderCallback if host_object.kind != AudioUnitKind::Output => {
            assert_eq!(in_data_size, guest_size_of::<AURenderCallbackStruct>());
            let callback = env.mem.read(in_data.cast::<AURenderCallbackStruct>());
            let input_proc = callback.input_proc;
            let bus = host_object.input_buses.entry(in_element).or_default();
            bus.callback = (!input_proc.to_ptr().is_null()).then_some(callback);
            result = 0;
        }
        kAudioUnitProperty_StreamFormat if host_object.kind != AudioUnitKind::Output => {
            assert_eq!(in_data_size, guest_size_of::<AudioStreamBasicDescription>());
            let stream_format = env.mem.read(in_data.cast::<AudioStreamBasicDescription>());
            log_if_broken_audio_format(&stream_format);
            match in_scope {
                kAudioUnitScope_Input => {
                    let bus = host_object.input_buses.entry(in_element).or_default();
                    bus.format = Some(stream_format);
                }
                kAudioUnitScope_Output => host_object.output_stream_format = Some(stream_format),
                _ => host_object.global_stream_format = stream_format,
            }
            result = 0;
        }
        kAudioUnitProperty_SetRenderCallback => {
            assert_eq!(in_element, OUTPUT_ELEMENT);
            // Apple's docs set it on the input scope, which is the same.
            assert!(matches!(
                in_scope,
                kAudioUnitScope_Global | kAudioUnitScope_Input
            ));
            assert_eq!(in_data_size, guest_size_of::<AURenderCallbackStruct>());
            let render_callback = env.mem.read(in_data.cast::<AURenderCallbackStruct>());
            host_object.render_callback = Some(render_callback);
            result = 0;
            log_dbg!("AudioUnitSetProperty({:?}, kAudioUnitProperty_SetRenderCallback, {:?}, {:?}, {:?}, {:?}) -> {:?}", in_unit, in_scope, in_element, render_callback, in_data_size, result);
        }
        kAudioUnitProperty_StreamFormat if in_element == INPUT_ELEMENT => {
            // The format the app wants microphone input in.
            result = 0;
            log!("TODO: Ignoring AudioUnitSetProperty({:?}, kAudioUnitProperty_StreamFormat, {:?}, {:?}, ...) for microphone input, which isn't supported", in_unit, in_scope, in_element);
        }
        kAudioUnitProperty_StreamFormat => {
            assert_eq!(in_element, OUTPUT_ELEMENT);
            assert_eq!(in_data_size, guest_size_of::<AudioStreamBasicDescription>());
            let stream_format = env.mem.read(in_data.cast::<AudioStreamBasicDescription>());
            log_if_broken_audio_format(&stream_format);
            match in_scope {
                kAudioUnitScope_Global => host_object.global_stream_format = stream_format,
                kAudioUnitScope_Output => host_object.output_stream_format = Some(stream_format),
                kAudioUnitScope_Input => host_object.input_stream_format = Some(stream_format),
                _ => unimplemented!("in_scope {}", in_scope),
            };
            result = 0;
            log_dbg!("AudioUnitSetProperty({:?}, kAudioUnitProperty_StreamFormat, {:?}, {:?}, {:?}, {:?}) -> {:?}", in_unit, in_scope, in_element, stream_format, in_data_size, result);
        }
        kAudioOutputUnitProperty_EnableIO => {
            assert_eq!(in_data_size, guest_size_of::<u32>());
            let enabled = env.mem.read(in_data.cast::<u32>());
            if (in_scope, in_element) == (kAudioUnitScope_Input, INPUT_ELEMENT) {
                // Microphone input. It's accepted, but the app never gets any.
                log!("TODO: Ignoring AudioUnitSetProperty({:?}, kAudioOutputUnitProperty_EnableIO, ...) = {} for microphone input, which isn't supported", in_unit, enabled);
            } else {
                assert_eq!(
                    (in_scope, in_element),
                    (kAudioUnitScope_Output, OUTPUT_ELEMENT)
                );
                // Output is enabled by default.
                assert_eq!(enabled, 1);
            }
            result = 0;
            log_dbg!("AudioUnitSetProperty({:?}, kAudioOutputUnitProperty_EnableIO, {:?}, {:?}, {:?}, {:?}) -> {:?}", in_unit, in_scope, in_element, enabled, in_data_size, result);
        }
        kAudioOutputUnitProperty_SetInputCallback
        | kAudioUnitProperty_ShouldAllocateBuffer
        | kAUVoiceIOProperty_BypassVoiceProcessing
        | kAUVoiceIOProperty_VoiceProcessingEnableAGC
        | kAUVoiceIOProperty_DuckNonVoiceAudio => {
            // Microphone input and voice processing, which aren't supported.
            result = 0;
            log!(
                "TODO: Ignoring AudioUnitSetProperty({:?}, {}, {:?}, {:?}, ...)",
                in_unit,
                in_id,
                in_scope,
                in_element
            );
        }
        _ => unimplemented!(
            "AudioUnitSetProperty() for property {}, scope {}, element {}",
            in_id,
            in_scope,
            in_element
        ),
    };

    result
}

fn AudioUnitGetProperty(
    env: &mut Environment,
    in_unit: AudioUnit,
    in_id: AudioUnitPropertyID,
    in_scope: AudioUnitScope,
    in_element: AudioUnitElement,
    out_data: MutVoidPtr,
    io_data_size: MutPtr<u32>,
) -> OSStatus {
    let hardware_rate = env
        .framework_state
        .audio_toolbox
        .audio_session
        .current_hardware_sample_rate;
    let Some(host_object) = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get_mut(&in_unit)
    else {
        return paramErr;
    };
    if host_object.kind != AudioUnitKind::Output {
        let size = env.mem.read(io_data_size);
        match in_id {
            kAudioUnitProperty_StreamFormat => {
                assert_eq!(size, guest_size_of::<AudioStreamBasicDescription>());
                let format = match in_scope {
                    kAudioUnitScope_Input => host_object
                        .input_buses
                        .get(&in_element)
                        .and_then(|bus| bus.format),
                    _ => host_object.output_stream_format,
                };
                let format = format.unwrap_or(stereo_16_bit(hardware_rate));
                env.mem.write(out_data.cast(), format);
            }
            kAudioUnitProperty_ElementCount => {
                assert_eq!(size, guest_size_of::<u32>());
                let count = if in_scope == kAudioUnitScope_Input {
                    host_object.element_count
                } else {
                    1
                };
                env.mem.write(out_data.cast(), count);
            }
            kAudioUnitProperty_MaximumFramesPerSlice => {
                assert_eq!(size, guest_size_of::<u32>());
                env.mem
                    .write(out_data.cast(), host_object.maximum_frames_per_slice);
            }
            _ => unimplemented!(
                "AudioUnitGetProperty() for property {} of a {:?}",
                in_id,
                host_object.kind
            ),
        }
        return 0;
    }
    if in_id == kAudioOutputUnitProperty_IsRunning {
        assert_eq!(env.mem.read(io_data_size), guest_size_of::<u32>());
        env.mem
            .write(out_data.cast(), u32::from(host_object.started));
        return 0;
    }
    assert!(
        in_element == OUTPUT_ELEMENT,
        "AudioUnitGetProperty() for property {}, scope {}, element {}",
        in_id,
        in_scope,
        in_element
    );

    match in_id {
        kAudioUnitProperty_MaximumFramesPerSlice => {
            assert_eq!(env.mem.read(io_data_size), guest_size_of::<u32>());
            let max_frames: u32 = host_object.maximum_frames_per_slice;
            env.mem.write(out_data.cast(), max_frames);
            env.mem.write(io_data_size.cast(), guest_size_of::<u32>());
        }
        kAudioUnitProperty_StreamFormat => {
            assert_eq!(
                env.mem.read(io_data_size),
                guest_size_of::<AudioStreamBasicDescription>()
            );
            let stream_format = match in_scope {
                kAudioUnitScope_Global => host_object.global_stream_format,
                kAudioUnitScope_Output => host_object
                    .output_stream_format
                    .unwrap_or(host_object.global_stream_format),
                kAudioUnitScope_Input => host_object
                    .input_stream_format
                    .unwrap_or(host_object.global_stream_format),
                _ => unimplemented!(),
            };
            env.mem.write(out_data.cast(), stream_format);
            env.mem.write(
                io_data_size.cast(),
                guest_size_of::<AudioStreamBasicDescription>(),
            );
        }
        kAudioUnitProperty_SampleRate => {
            assert_eq!(env.mem.read(io_data_size), guest_size_of::<f64>());
            let sample_rate = match in_scope {
                kAudioUnitScope_Global => host_object.global_stream_format.sample_rate,
                kAudioUnitScope_Output => {
                    host_object
                        .output_stream_format
                        .unwrap_or(host_object.global_stream_format)
                        .sample_rate
                }
                kAudioUnitScope_Input => {
                    host_object
                        .input_stream_format
                        .unwrap_or(host_object.global_stream_format)
                        .sample_rate
                }
                _ => unimplemented!(),
            };
            env.mem.write(out_data.cast(), sample_rate);
            env.mem.write(io_data_size.cast(), guest_size_of::<f64>());
        }
        _ => unimplemented!("in_id {}", in_id),
    };
    0 // success
}

fn AudioOutputUnitStart(env: &mut Environment, ci: AudioUnit) -> OSStatus {
    let context = env
        .framework_state
        .audio_toolbox
        .make_al_context_current(env.openal_manager.as_mut());

    let mut source: ALuint = 0;
    unsafe {
        context.GenSources(1, &mut source);
        context.SourcePlay(source);
        assert_eq!(context.GetError(), 0);
    }

    let audio_components_state = audio_components::State::get(&mut env.framework_state);
    let audio_unit_state = audio_components_state
        .audio_component_instances
        .get_mut(&ci)
        .unwrap();
    audio_unit_state.al_source = Some(source);
    audio_unit_state.last_render_time = Some(Instant::now());
    audio_unit_state.started = true;

    let result = 0; // Success
    log_dbg!("AudioOutputUnitStart({:?}) -> {:?}", ci, result);
    result
}

fn AudioOutputUnitStop(env: &mut Environment, ci: AudioUnit) -> OSStatus {
    let at_state = &mut env.framework_state.audio_toolbox;
    let context = at_state
        .al_context
        .make_al_context_current(env.openal_manager.as_mut());

    let audio_components_state = &mut at_state.audio_components;

    let result = if let Some(audio_unit_state) = audio_components_state
        .audio_component_instances
        .get_mut(&ci)
    {
        audio_unit_state.started = false;
        audio_unit_state.last_render_time = None;

        if let Some(al_source) = audio_unit_state.al_source {
            unsafe {
                context.DeleteSources(1, &al_source);
                assert_eq!(context.GetError(), 0);
            }
        }
        audio_unit_state.al_source = None;
        0 // success
    } else {
        -1
    };
    log_dbg!("AudioOutputUnitStop({:?}) -> {:?}", ci, result);
    result
}

/// Interleaved 16-bit stereo: what our mixers and converters give by
/// default (iOS's canonical format is 8.24 fixed point, but games only
/// pass it on between units, and this is simpler to decode).
fn stereo_16_bit(sample_rate: f64) -> AudioStreamBasicDescription {
    AudioStreamBasicDescription {
        sample_rate,
        format_id: kAudioFormatLinearPCM,
        format_flags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
        bytes_per_packet: 4,
        frames_per_packet: 1,
        bytes_per_frame: 4,
        channels_per_frame: 2,
        bits_per_channel: 16,
        _reserved: 0,
    }
}

/// A parameter's value, or its default as on iOS.
fn parameter(
    host_object: &audio_components::AudioComponentInstanceHostObject,
    id: AudioUnitParameterID,
    scope: AudioUnitScope,
    element: AudioUnitElement,
) -> f32 {
    if let Some(&value) = host_object.parameters.get(&(id, scope, element)) {
        return value;
    }
    match (host_object.kind, id) {
        (AudioUnitKind::MultiChannelMixer, kMultiChannelMixerParam_Volume)
        | (AudioUnitKind::MultiChannelMixer, kMultiChannelMixerParam_Enable)
        | (AudioUnitKind::Mixer3D, k3DMixerParam_PlaybackRate)
        | (AudioUnitKind::Mixer3D, k3DMixerParam_Enable)
        | (AudioUnitKind::Output, kHALOutputParam_Volume) => 1.0,
        _ => 0.0,
    }
}

fn AudioUnitSetParameter(
    env: &mut Environment,
    in_unit: AudioUnit,
    in_id: AudioUnitParameterID,
    in_scope: AudioUnitScope,
    in_element: AudioUnitElement,
    in_value: f32,
    _in_buffer_offset_in_frames: u32,
) -> OSStatus {
    let Some(host_object) = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get_mut(&in_unit)
    else {
        return paramErr;
    };
    host_object
        .parameters
        .insert((in_id, in_scope, in_element), in_value);
    0 // success
}

fn AudioUnitGetParameter(
    env: &mut Environment,
    in_unit: AudioUnit,
    in_id: AudioUnitParameterID,
    in_scope: AudioUnitScope,
    in_element: AudioUnitElement,
    out_value: MutPtr<f32>,
) -> OSStatus {
    let Some(host_object) = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get_mut(&in_unit)
    else {
        return paramErr;
    };
    let value = parameter(host_object, in_id, in_scope, in_element);
    env.mem.write(out_value, value);
    0 // success
}

/// Calls a render callback for `frames` frames in `format` and decodes
/// them as stereo.
fn call_render_callback(
    env: &mut Environment,
    callback: AURenderCallbackStruct,
    bus: u32,
    frames: u32,
    format: &AudioStreamBasicDescription,
    sample_time: f64,
) -> Vec<[f32; 2]> {
    let non_interleaved = format.format_flags & kAudioFormatFlagIsNonInterleaved != 0;
    let buffer_count = if non_interleaved {
        format.channels_per_frame
    } else {
        1
    };
    let mut buffer_format = *format;
    if non_interleaved {
        // Each buffer is one channel.
        buffer_format.channels_per_frame = 1;
        buffer_format.format_flags &= !kAudioFormatFlagIsNonInterleaved;
    }
    let buffer_size = frames * buffer_format.bytes_per_frame;
    let list = env
        .mem
        .alloc(4 + buffer_count * guest_size_of::<AudioBuffer>());
    env.mem.write(list.cast(), buffer_count);
    let mut datas = Vec::new();
    for i in 0..buffer_count {
        let data = env.mem.calloc(buffer_size);
        let buffer = AudioBuffer {
            number_channels: buffer_format.channels_per_frame,
            data_byte_size: buffer_size,
            data,
        };
        let at = list.cast::<u8>() + 4 + i * guest_size_of::<AudioBuffer>();
        env.mem.write(at.cast(), buffer);
        datas.push(data);
    }
    let action_flags = env.mem.alloc_and_write(0u32);
    let host_time = crate::libc::mach::time::mach_absolute_time(env);
    let time_stamp = env.mem.alloc_and_write(AudioTimeStamp {
        sample_time,
        host_time,
        flags: kAudioTimeStampSampleTimeValid | kAudioTimeStampHostTimeValid,
        ..Default::default()
    });
    let AURenderCallbackStruct {
        input_proc,
        input_proc_ref_con,
    } = callback;
    let _: OSStatus = input_proc.call_from_host(
        env,
        (
            input_proc_ref_con,
            action_flags,
            time_stamp.cast_const(),
            bus,
            frames,
            list,
        ),
    );

    assert!(
        is_supported_audio_format(&buffer_format),
        "Render callback format {:?} isn't supported",
        format
    );
    let mut out = vec![[0.0; 2]; frames as usize];
    for (channel, &data) in datas.iter().enumerate() {
        let (al_format, _, bytes) =
            decode_buffer(&env.mem, &buffer_format, data.cast(), buffer_size);
        let samples = pcm_to_stereo(al_format, &bytes);
        for (out, sample) in out.iter_mut().zip(samples) {
            if non_interleaved {
                out[channel.min(1)] = sample[0];
                if buffer_count == 1 {
                    out[1] = sample[0];
                }
            } else {
                *out = sample;
            }
        }
        env.mem.free(data);
    }
    env.mem.free(list);
    env.mem.free(action_flags.cast());
    env.mem.free(time_stamp.cast());
    out
}

/// Turns OpenAL-ready PCM from [decode_buffer] into stereo samples.
fn pcm_to_stereo(al_format: i32, bytes: &[u8]) -> Vec<[f32; 2]> {
    use crate::audio::openal as al;
    let s16 = |b: &[u8]| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0;
    let u8_ = |b: u8| (f32::from(b) - 128.0) / 128.0;
    match al_format {
        al::AL_FORMAT_MONO8 => bytes.iter().map(|&b| [u8_(b); 2]).collect(),
        al::AL_FORMAT_STEREO8 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|f| [u8_(f[0]), u8_(f[1])])
            .collect(),
        al::AL_FORMAT_MONO16 => bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|f| [s16(f); 2])
            .collect(),
        al::AL_FORMAT_STEREO16 => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|f| [s16(&f[..2]), s16(&f[2..])])
            .collect(),
        _ => unreachable!(),
    }
}

/// Gets `frames` frames at `sample_rate` from what feeds `unit`'s input
/// `bus`, its connection or render callback, resampling by `rate`
/// (the input's own sample rate over ours, times any playback rate).
fn pull_bus(
    env: &mut Environment,
    unit: AudioUnit,
    bus_number: u32,
    frames: u32,
    sample_rate: f64,
    rate: f64,
) -> Vec<[f32; 2]> {
    let state = audio_components::State::get(&mut env.framework_state);
    let host_object = &state.audio_component_instances[&unit];
    let InputBus {
        format,
        callback,
        connection,
        position,
    } = host_object
        .input_buses
        .get(&bus_number)
        .copied()
        .unwrap_or_default();
    let sample_time = host_object.frames_rendered as f64;
    let format = format.unwrap_or(stereo_16_bit(sample_rate));
    let input_rate = if connection.is_some() {
        sample_rate
    } else {
        format.sample_rate
    };
    let step = rate * input_rate / sample_rate;
    let wanted = position + f64::from(frames) * step;
    let input_frames = wanted as u32;

    let input = if let Some((source, _)) = connection {
        pull(env, source, input_frames, input_rate)
    } else if let Some(callback) = callback {
        call_render_callback(
            env,
            callback,
            bus_number,
            input_frames,
            &format,
            sample_time,
        )
    } else {
        return vec![[0.0; 2]; frames as usize];
    };

    let state = audio_components::State::get(&mut env.framework_state);
    if let Some(bus) = state
        .audio_component_instances
        .get_mut(&unit)
        .and_then(|unit| unit.input_buses.get_mut(&bus_number))
    {
        bus.position = wanted - f64::from(input_frames);
    }
    if input_frames == frames {
        return input;
    }
    // Linear interpolation; the last frame is held past the end.
    (0..frames)
        .map(|i| {
            let at = position + f64::from(i) * step;
            let index = at as usize;
            let fraction = (at - index as f64) as f32;
            let a = input
                .get(index)
                .or(input.last())
                .copied()
                .unwrap_or([0.0; 2]);
            let b = input.get(index + 1).copied().unwrap_or(a);
            [
                a[0] + (b[0] - a[0]) * fraction,
                a[1] + (b[1] - a[1]) * fraction,
            ]
        })
        .collect()
}

/// Renders `frames` frames of `unit`'s output at `sample_rate`, pulling
/// from its inputs, as a mixer or converter does.
fn pull(env: &mut Environment, unit: AudioUnit, frames: u32, sample_rate: f64) -> Vec<[f32; 2]> {
    let state = audio_components::State::get(&mut env.framework_state);
    let Some(host_object) = state.audio_component_instances.get_mut(&unit) else {
        return vec![[0.0; 2]; frames as usize];
    };
    host_object.frames_rendered += u64::from(frames);
    let kind = host_object.kind;
    match kind {
        AudioUnitKind::Output | AudioUnitKind::Converter => {
            pull_bus(env, unit, 0, frames, sample_rate, 1.0)
        }
        AudioUnitKind::MultiChannelMixer | AudioUnitKind::Mixer3D => {
            let mut mix = vec![[0.0f32; 2]; frames as usize];
            let element_count = host_object.element_count;
            for bus in 0..element_count {
                let host_object = &state_of(env, unit);
                let input = kAudioUnitScope_Input;
                let (enabled, rate, gain, pan) = if kind == AudioUnitKind::Mixer3D {
                    let decibels = parameter(host_object, k3DMixerParam_Gain, input, bus);
                    let azimuth = parameter(host_object, k3DMixerParam_Azimuth, input, bus);
                    (
                        parameter(host_object, k3DMixerParam_Enable, input, bus),
                        parameter(host_object, k3DMixerParam_PlaybackRate, input, bus),
                        10f32.powf(decibels / 20.0),
                        azimuth.to_radians().sin(),
                    )
                } else {
                    (
                        parameter(host_object, kMultiChannelMixerParam_Enable, input, bus),
                        1.0,
                        parameter(host_object, kMultiChannelMixerParam_Volume, input, bus),
                        parameter(host_object, kMultiChannelMixerParam_Pan, input, bus),
                    )
                };
                let has_input = host_object
                    .input_buses
                    .get(&bus)
                    .is_some_and(|bus| bus.connection.is_some() || bus.callback.is_some());
                if enabled == 0.0 || !has_input || rate <= 0.0 {
                    continue;
                }
                let samples = pull_bus(env, unit, bus, frames, sample_rate, rate.into());
                let (left, right) = (gain * (1.0 - pan).min(1.0), gain * (1.0 + pan).min(1.0));
                for (out, sample) in mix.iter_mut().zip(samples) {
                    out[0] += sample[0] * left;
                    out[1] += sample[1] * right;
                }
            }
            let host_object = &state_of(env, unit);
            let output = kAudioUnitScope_Output;
            let gain = if kind == AudioUnitKind::Mixer3D {
                10f32.powf(parameter(host_object, k3DMixerParam_Gain, output, 0) / 20.0)
            } else {
                parameter(host_object, kMultiChannelMixerParam_Volume, output, 0)
            };
            for frame in &mut mix {
                frame[0] *= gain;
                frame[1] *= gain;
            }
            mix
        }
    }
}

/// Renders a mixer's or converter's output into the caller's buffers, as
/// interleaved or non-interleaved 16-bit integers or 32-bit floats.
fn AudioUnitRender(
    env: &mut Environment,
    in_unit: AudioUnit,
    _io_action_flags: MutPtr<u32>,
    _in_time_stamp: ConstVoidPtr,
    _in_output_bus_number: u32,
    in_number_frames: u32,
    io_data: MutVoidPtr,
) -> OSStatus {
    let hardware_rate = env
        .framework_state
        .audio_toolbox
        .audio_session
        .current_hardware_sample_rate;
    let Some(host_object) = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get(&in_unit)
    else {
        return paramErr;
    };
    assert!(
        host_object.kind != AudioUnitKind::Output,
        "TODO: AudioUnitRender() on an output unit (microphone input)"
    );
    let format = host_object
        .output_stream_format
        .unwrap_or(stereo_16_bit(hardware_rate));
    let samples = pull(env, in_unit, in_number_frames, format.sample_rate);

    let float = format.format_flags & kAudioFormatFlagIsFloat != 0;
    assert!(
        format.format_id == kAudioFormatLinearPCM
            && format.bits_per_channel == if float { 32 } else { 16 },
        "TODO: AudioUnitRender() into {:?}",
        format
    );
    let buffer_count: u32 = env.mem.read(io_data.cast());
    let non_interleaved = format.format_flags & kAudioFormatFlagIsNonInterleaved != 0;
    let channels = if non_interleaved {
        1
    } else {
        format.channels_per_frame as usize
    };
    for i in 0..buffer_count {
        let at = io_data.cast::<u8>() + 4 + i * guest_size_of::<AudioBuffer>();
        let buffer: AudioBuffer = env.mem.read(at.cast());
        let bytes = env
            .mem
            .bytes_at_mut(buffer.data.cast(), buffer.data_byte_size);
        let sample_size = if float { 4 } else { 2 };
        let out = bytes.chunks_exact_mut(sample_size);
        for (j, out) in out.enumerate() {
            let frame = samples.get(j / channels).copied().unwrap_or([0.0; 2]);
            let channel = if non_interleaved {
                i as usize
            } else {
                j % channels
            };
            let value = if channels == 1 && !non_interleaved {
                (frame[0] + frame[1]) / 2.0
            } else {
                frame[channel.min(1)]
            };
            if float {
                out.copy_from_slice(&value.to_le_bytes());
            } else {
                let value = (value.clamp(-1.0, 1.0) * 32767.0) as i16;
                out.copy_from_slice(&value.to_le_bytes());
            }
        }
    }
    0 // success
}

fn state_of(
    env: &mut Environment,
    unit: AudioUnit,
) -> &audio_components::AudioComponentInstanceHostObject {
    &audio_components::State::get(&mut env.framework_state).audio_component_instances[&unit]
}

/// For an output unit fed by a connection (a mixer) rather than a render
/// callback: pulls a render's worth of frames and queues them.
fn render_connected_output(env: &mut Environment, audio_unit: AudioUnit) {
    let sample_rate = env
        .framework_state
        .audio_toolbox
        .audio_session
        .current_hardware_sample_rate;
    let host_object = &state_of(env, audio_unit);
    let now = Instant::now();
    let elapsed = now.duration_since(host_object.last_render_time.unwrap());
    // Up to 100ms at a time, as for render callbacks.
    let frames = ((elapsed.as_secs_f64() * sample_rate) as u32).min(4410);
    let volume = parameter(
        host_object,
        kHALOutputParam_Volume,
        kAudioUnitScope_Global,
        0,
    );
    let render_notifies = host_object.render_notifies.clone();
    let sample_time = host_object.frames_rendered as f64;

    // Render notifies see the output as 16-bit stereo.
    let buffer_size = frames * 4;
    let data = env.mem.calloc(buffer_size);
    let list = env.mem.alloc_and_write(AudioBufferList {
        number_buffers: 1,
        buffers: [AudioBuffer {
            number_channels: 2,
            data_byte_size: buffer_size,
            data,
        }],
    });
    let action_flags = env.mem.alloc_and_write(0u32);
    let host_time = crate::libc::mach::time::mach_absolute_time(env);
    let time_stamp = env.mem.alloc_and_write(AudioTimeStamp {
        sample_time,
        host_time,
        flags: kAudioTimeStampSampleTimeValid | kAudioTimeStampHostTimeValid,
        ..Default::default()
    });
    let notify = |env: &mut Environment, flags: u32| {
        for &AURenderCallbackStruct {
            input_proc,
            input_proc_ref_con,
        } in &render_notifies
        {
            env.mem.write(action_flags, flags);
            let args = (
                input_proc_ref_con,
                action_flags,
                time_stamp.cast_const(),
                0u32,
                frames,
                list,
            );
            let _: OSStatus = input_proc.call_from_host(env, args);
        }
    };
    notify(env, kAudioUnitRenderAction_PreRender);
    let samples = pull_bus(env, audio_unit, 0, frames, sample_rate, 1.0);
    let mut pcm = Vec::with_capacity(buffer_size as usize);
    for sample in samples {
        for channel in sample {
            let value = (channel * volume).clamp(-1.0, 1.0) * 32767.0;
            pcm.extend_from_slice(&(value as i16).to_le_bytes());
        }
    }
    env.mem
        .bytes_at_mut(data.cast(), buffer_size)
        .copy_from_slice(&pcm);
    notify(env, kAudioUnitRenderAction_PostRender);
    env.mem.free(data);
    env.mem.free(list.cast());
    env.mem.free(action_flags.cast());
    env.mem.free(time_stamp.cast());

    let at_state = &mut env.framework_state.audio_toolbox;
    let context = at_state
        .al_context
        .make_al_context_current(env.openal_manager.as_mut());
    let host_object = at_state
        .audio_components
        .audio_component_instances
        .get_mut(&audio_unit)
        .unwrap();
    let al_source = host_object.al_source.unwrap();
    unsafe {
        let mut processed = 0;
        context.GetSourcei(al_source, AL_BUFFERS_PROCESSED, &mut processed);
        let mut al_buffer = 0;
        if processed > 0 {
            context.SourceUnqueueBuffers(al_source, 1, &mut al_buffer);
            processed -= 1;
        } else {
            context.GenBuffers(1, &mut al_buffer);
        }
        // Free any others, so they don't pile up.
        while processed > 0 {
            let mut extra = 0;
            context.SourceUnqueueBuffers(al_source, 1, &mut extra);
            context.DeleteBuffers(1, &extra);
            processed -= 1;
        }
        context.BufferData(
            al_buffer,
            crate::audio::openal::AL_FORMAT_STEREO16,
            pcm.as_ptr() as *const ALvoid,
            pcm.len().try_into().unwrap(),
            sample_rate as i32,
        );
        context.SourceQueueBuffers(al_source, 1, &al_buffer);
        let mut al_source_state = 0;
        context.GetSourcei(al_source, AL_SOURCE_STATE, &mut al_source_state);
        if al_source_state != AL_PLAYING {
            context.SourcePlay(al_source);
        }
        assert_eq!(context.GetError(), 0);
    }
    host_object.last_render_time = Some(now);
    host_object.frames_rendered += u64::from(frames);
}

pub fn render_audio_unit(env: &mut Environment, audio_unit: AudioUnit) {
    if env.bundle.bundle_identifier().starts_with("com.ea.simcity") {
        // If enabled, we have some random crashes inside AURenderCallback ;(
        log_dbg!("Applying game-specific hack for SimCity: skipping rendering of audio units");
        return;
    }

    let at_state = &mut env.framework_state.audio_toolbox;
    let context = at_state
        .al_context
        .make_al_context_current(env.openal_manager.as_mut());

    let audio_session::State {
        current_hardware_sample_rate,
        ..
    } = at_state.audio_session;

    let audio_components_state = &mut at_state.audio_components;
    let audio_unit_host_object = audio_components_state
        .audio_component_instances
        .get_mut(&audio_unit)
        .unwrap();

    if !audio_unit_host_object.started {
        return;
    }

    if audio_unit_host_object.is_running_handler {
        return;
    }

    audio_unit_host_object.is_running_handler = true;

    let connected = audio_unit_host_object.render_callback.is_none()
        && audio_unit_host_object
            .input_buses
            .get(&OUTPUT_ELEMENT)
            .is_some_and(|bus| bus.connection.is_some());
    if connected {
        render_connected_output(env, audio_unit);
        audio_components::State::get(&mut env.framework_state)
            .audio_component_instances
            .get_mut(&audio_unit)
            .unwrap()
            .is_running_handler = false;
        return;
    }

    let input_stream_format = audio_unit_host_object.input_stream_format;
    let output_stream_format = audio_unit_host_object.output_stream_format;
    let stream_format = if input_stream_format.is_some()
        && output_stream_format.is_some()
        && input_stream_format != output_stream_format
    {
        unimplemented!("AudioUnit {:?} has non default and different input {:?} and output {:?} stream formats, conversion is needed", audio_unit, input_stream_format, output_stream_format);
    } else {
        // For purposes, the only important part is that format is supported
        // and playable by OpenAL. Thus, it doesn't really matter if input or
        // output format is defined by the application.
        // (but not both at the same time, see the check above)
        input_stream_format
            .unwrap_or(output_stream_format.unwrap_or(audio_unit_host_object.global_stream_format))
    };
    let sample_rate = if let Some(input_stream_format) = input_stream_format {
        input_stream_format.sample_rate
    } else {
        assert!(output_stream_format.is_some());
        // TODO: confirm that this is the general behaviour
        // (and not only RE4 thing)
        current_hardware_sample_rate
    };

    assert!(is_supported_audio_format(&stream_format));

    let al_source = audio_unit_host_object.al_source.unwrap();
    let mut al_buffers = Vec::new();
    let mut al_source_state = 0;
    unsafe {
        let mut buffers_processed = 0;
        context.GetSourcei(al_source, AL_BUFFERS_PROCESSED, &mut buffers_processed);
        while buffers_processed > 0 {
            let mut al_buffer = 0;
            context.SourceUnqueueBuffers(al_source, 1, &mut al_buffer);
            al_buffers.push(al_buffer);
            context.GetSourcei(al_source, AL_BUFFERS_PROCESSED, &mut buffers_processed);
        }
        context.GetSourcei(al_source, AL_SOURCE_STATE, &mut al_source_state);
        assert_eq!(context.GetError(), 0);
    }

    let now = Instant::now();

    // Calculate number of frames by checking how much time passed since
    // the last render. Limit to 250ms to prevent delay from adding up
    // if it's been too long since the last render.
    // Ace Combat Xi relies on it being 2048 frames (at 48000Hz, 42ms) or under
    // If it's higher, flawed game logic causes it to call memset in a loop for
    // every frame over 2048 until it reaches the provided frame number.
    // TODO: Verify if this behavior is right
    // Time past that is rendered by calling the callback again, below.
    // A stopped source (start, or ran dry) gets 50ms extra, queued ahead
    // so a slow frame doesn't leave a gap.
    let mut elapsed_time = now.duration_since(audio_unit_host_object.last_render_time.unwrap());
    if al_source_state != AL_PLAYING {
        elapsed_time += Duration::from_millis(50);
    }
    let elapsed_time = elapsed_time.min(Duration::from_millis(250));
    let number_frames = ((elapsed_time.as_secs_f64() * sample_rate) as u32).min(2048);

    let bytes_per_channel = stream_format.bits_per_channel / 8;
    let actual_bytes_per_frame = stream_format.channels_per_frame * bytes_per_channel;

    let buffer_size = number_frames * actual_bytes_per_frame;

    // Alloc callback arguments
    let action_flags = env.mem.alloc_and_write(0);

    let (audio_buffer_list, buffer1Data, buffer2Data): (
        MutVoidPtr,
        MutVoidPtr,
        Option<MutVoidPtr>,
    ) = if input_stream_format.is_some() {
        let bufferData = env.mem.alloc(buffer_size);
        let audio_buffer_list: AudioBufferList<1> = AudioBufferList {
            number_buffers: 1,
            buffers: [AudioBuffer {
                number_channels: stream_format.channels_per_frame,
                data_byte_size: buffer_size,
                data: bufferData,
            }],
        };
        (
            env.mem.alloc_and_write(audio_buffer_list).cast(),
            bufferData,
            None,
        )
    } else {
        // Resident Evil 4 expects 2 buffers
        // though it copies the same data to both
        let buffer1Data = env.mem.alloc(buffer_size);
        let buffer2Data = env.mem.alloc(buffer_size);
        let audio_buffer_list: AudioBufferList<2> = AudioBufferList {
            number_buffers: 2,
            buffers: [
                AudioBuffer {
                    number_channels: stream_format.channels_per_frame,
                    data_byte_size: buffer_size,
                    data: buffer1Data,
                },
                AudioBuffer {
                    number_channels: stream_format.channels_per_frame,
                    data_byte_size: buffer_size,
                    data: buffer2Data,
                },
            ],
        };
        (
            env.mem.alloc_and_write(audio_buffer_list).cast(),
            buffer1Data,
            Some(buffer2Data),
        )
    };

    // Run render callback
    let AURenderCallbackStruct {
        input_proc: inputProc,
        input_proc_ref_con: inputProcRefCon,
    } = audio_unit_host_object.render_callback.unwrap();
    let render_notifies = audio_unit_host_object.render_notifies.clone();
    let frames_rendered = audio_unit_host_object.frames_rendered;
    let host_time = crate::libc::mach::time::mach_absolute_time(env);
    let time_stamp = env.mem.alloc_and_write(AudioTimeStamp {
        sample_time: frames_rendered as f64,
        host_time,
        flags: kAudioTimeStampSampleTimeValid | kAudioTimeStampHostTimeValid,
        ..Default::default()
    });
    // Render notifies get the same arguments, with their own flags.
    let notify = |env: &mut Environment, flags: u32| {
        for &AURenderCallbackStruct {
            input_proc,
            input_proc_ref_con,
        } in &render_notifies
        {
            env.mem.write(action_flags, flags);
            let args = (
                input_proc_ref_con,
                action_flags,
                time_stamp.cast_const(),
                0u32,
                number_frames,
                audio_buffer_list,
            );
            let () = input_proc.call_from_host(env, args);
        }
    };
    notify(env, kAudioUnitRenderAction_PreRender);
    env.mem.write(action_flags, 0);
    let () = inputProc.call_from_host(
        env,
        (
            inputProcRefCon,
            action_flags,
            time_stamp.cast_const(),
            0u32,
            number_frames,
            audio_buffer_list,
        ),
    );
    notify(env, kAudioUnitRenderAction_PostRender);

    let at_state = &mut env.framework_state.audio_toolbox;
    let context = at_state
        .al_context
        .make_al_context_current(env.openal_manager.as_mut());

    let (al_format, _sample_rate, processed_data) =
        decode_buffer(&env.mem, &stream_format, buffer1Data.cast(), buffer_size);

    unsafe {
        // Get an unqueued buffer or create a new one
        let al_buffer = al_buffers.pop().unwrap_or_else(|| {
            let mut al_buffer = 0;
            context.GenBuffers(1, &mut al_buffer);
            al_buffer
        });

        context.BufferData(
            al_buffer,
            al_format,
            processed_data.as_ptr() as *const ALvoid,
            processed_data.len().try_into().unwrap(),
            sample_rate as i32,
        );
        context.SourceQueueBuffers(al_source, 1, &al_buffer);

        let mut al_source_state = 0;
        context.GetSourcei(al_source, AL_SOURCE_STATE, &mut al_source_state);
        if al_source_state != AL_PLAYING {
            context.SourcePlay(al_source);
        }

        // TODO: Play buffer 2 (In RE4 its the same as buffer 1 though)

        // Clear unused buffers
        if !al_buffers.is_empty() {
            context.DeleteBuffers(al_buffers.len() as i32, al_buffers.as_ptr());
        }

        assert_eq!(context.GetError(), 0);
    }

    // TODO: Do something with the action flags?
    env.mem.free(action_flags.cast_void());
    env.mem.free(time_stamp.cast_void());

    env.mem.free(buffer1Data.cast_void());
    if let Some(buffer2Data) = buffer2Data {
        env.mem.free(buffer2Data.cast_void());
    }

    env.mem.free(audio_buffer_list.cast_void());

    let audio_unit_host_object = audio_components::State::get(&mut env.framework_state)
        .audio_component_instances
        .get_mut(&audio_unit)
        .unwrap();
    // Reborrow as mutable to update the last render time

    let rendered = Duration::from_secs_f64(f64::from(number_frames) / sample_rate);
    let render_start = now.checked_sub(elapsed_time).unwrap_or(now);
    audio_unit_host_object.last_render_time = Some(render_start + rendered);
    audio_unit_host_object.frames_rendered += u64::from(number_frames);
    audio_unit_host_object.is_running_handler = false;

    if number_frames == 2048 {
        render_audio_unit(env, audio_unit);
    }
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(AudioUnitInitialize(_)),
    export_c_func!(AudioUnitSetParameter(_, _, _, _, _, _)),
    export_c_func!(AudioUnitRender(_, _, _, _, _, _)),
    export_c_func!(AudioUnitGetParameter(_, _, _, _, _)),
    export_c_func!(AudioUnitAddRenderNotify(_, _, _)),
    export_c_func!(AudioUnitRemoveRenderNotify(_, _, _)),
    export_c_func!(AudioUnitUninitialize(_)),
    export_c_func!(AudioUnitSetProperty(_, _, _, _, _, _)),
    export_c_func!(AudioUnitGetProperty(_, _, _, _, _, _)),
    export_c_func!(AudioOutputUnitStart(_)),
    export_c_func!(AudioOutputUnitStop(_)),
];
