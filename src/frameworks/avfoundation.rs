/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

//! The AVFoundation framework.

mod av_audio_player;
mod av_audio_session;

use crate::dyld::{ConstantExports, HostConstant};

/// Names only: capture, players and assets aren't implemented.
const CONSTANTS: ConstantExports = &[
    (
        "_AVCaptureSessionPresetLow",
        HostConstant::NSString("AVCaptureSessionPresetLow"),
    ),
    (
        "_AVCaptureSessionPresetMedium",
        HostConstant::NSString("AVCaptureSessionPresetMedium"),
    ),
    (
        "_AVCaptureSessionPreset640x480",
        HostConstant::NSString("AVCaptureSessionPreset640x480"),
    ),
    (
        "_AVCaptureSessionPreset1280x720",
        HostConstant::NSString("AVCaptureSessionPreset1280x720"),
    ),
    (
        "_AVLayerVideoGravityResizeAspect",
        HostConstant::NSString("AVLayerVideoGravityResizeAspect"),
    ),
    ("_AVMediaTypeAudio", HostConstant::NSString("soun")),
    ("_AVMediaTypeVideo", HostConstant::NSString("vide")),
    (
        "_AVPlayerItemDidPlayToEndTimeNotification",
        HostConstant::NSString("AVPlayerItemDidPlayToEndTimeNotification"),
    ),
];

pub const DYLIB: crate::dyld::HostDylib = crate::dyld::HostDylib {
    path: "/System/Library/Frameworks/AVFoundation.framework/AVFoundation",
    aliases: &[],
    class_exports: &[av_audio_player::CLASSES, av_audio_session::CLASSES],
    constant_exports: &[av_audio_session::CONSTANTS, CONSTANTS],
    function_exports: &[],
};

#[derive(Default)]
pub struct State {
    av_audio_session: av_audio_session::State,
}
