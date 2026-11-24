/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `MPMoviePlayerController` etc.

use crate::dyld::{ConstantExports, HostConstant};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect};
use crate::frameworks::foundation::{ns_string, ns_url, NSInteger, NSTimeInterval, NSUInteger};
use crate::frameworks::uikit::ui_device::{
    UIDeviceOrientation, UIDeviceOrientationLandscapeLeft, UIDeviceOrientationLandscapeRight,
    UIDeviceOrientationPortrait, UIDeviceOrientationUnknown,
};
use crate::objc::{
    id, msg, msg_class, nil, objc_classes, release, retain, todo_objc_setter, ClassExports,
    HostObject, NSZonePtr,
};
use crate::Environment;
use std::collections::VecDeque;
use std::ffi::{c_char, CString};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The host's own movie player, if it has one: on iOS, Swift in
/// `iphone/iDared32bit/MoviePlayer.swift`. `play` shows a movie file full
/// screen, with or without controls, in the given orientation (a
/// `UIInterfaceOrientation`, the same values as `UIDeviceOrientation`'s
/// for these, or 0 for the game's own), passing touches on to the game and
/// looping if asked; `finished` says whether it has ended (or was closed by
/// the user, or stopped); `stop` closes it; `time` and `seek` get and set
/// the time; `set_paused` pauses or resumes it; `frame` shows it in the
/// game's view instead of full screen:
/// that view's top-left, top-right and bottom-left corners in the window's
/// points, or hidden.
#[derive(Clone, Copy)]
struct NativePlayer {
    play: unsafe extern "C" fn(*const c_char, bool, i32, bool, bool),
    finished: unsafe extern "C" fn() -> bool,
    stop: unsafe extern "C" fn(),
    time: unsafe extern "C" fn() -> f64,
    seek: unsafe extern "C" fn(f64),
    frame: unsafe extern "C" fn(f64, f64, f64, f64, f64, f64, bool),
    set_paused: unsafe extern "C" fn(bool),
}

static NATIVE_PLAYER: OnceLock<NativePlayer> = OnceLock::new();

/// Called by the iOS app's `main()`, like `idared_set_swiftui_app_picker`.
#[no_mangle]
pub extern "C" fn idared_set_movie_player(
    play: unsafe extern "C" fn(*const c_char, bool, i32, bool, bool),
    finished: unsafe extern "C" fn() -> bool,
    stop: unsafe extern "C" fn(),
    time: unsafe extern "C" fn() -> f64,
    seek: unsafe extern "C" fn(f64),
    frame: unsafe extern "C" fn(f64, f64, f64, f64, f64, f64, bool),
    set_paused: unsafe extern "C" fn(bool),
) {
    let _ = NATIVE_PLAYER.set(NativePlayer {
        play,
        finished,
        stop,
        time,
        seek,
        frame,
        set_paused,
    });
}

/// Closes the host's movie, if one is playing, when the game ends.
pub fn stop_host_movie() {
    if let Some(native) = NATIVE_PLAYER.get() {
        unsafe { (native.stop)() };
    }
}

#[derive(Default)]
pub struct State {
    active_player: Option<id>,
    /// Various apps (e.g. Crash Bandicoot Nitro Kart 3D and Spore Origins)
    /// create or start a player and await some kind of notification, but can't
    /// handle it if that notification happens immediately. This queue lets us
    /// delay such notifications until the app next returns to the run loop,
    /// which seems to be late enough. Each holds a reference to its player
    /// until it's posted, so a game can release the player meanwhile.
    pending_notifications: VecDeque<(&'static str, id, Instant)>,
    /// The player whose movie the host is playing, retained until it ends.
    native_player: Option<id>,
    /// Whether that movie is paused.
    native_paused: bool,
}
impl State {
    fn get(env: &mut Environment) -> &mut Self {
        &mut env.framework_state.media_player.movie_player
    }
}

type MPMovieScalingMode = NSInteger;
type MPMovieControlStyle = NSInteger;
type MPMovieSourceType = NSInteger;
type MPMovieRepeatMode = NSInteger;
const MPMovieRepeatModeNone: MPMovieRepeatMode = 0;
const MPMovieRepeatModeOne: MPMovieRepeatMode = 1;
const MPMovieSourceTypeUnknown: MPMovieSourceType = 0;

const MPMovieLoadStatePlayable: NSUInteger = 1 << 0;
const MPMovieLoadStatePlaythroughOK: NSUInteger = 1 << 1;

type MPMoviePlaybackState = NSInteger;
const MPMoviePlaybackStateStopped: MPMoviePlaybackState = 0;
const MPMoviePlaybackStatePlaying: MPMoviePlaybackState = 1;
const MPMoviePlaybackStatePaused: MPMoviePlaybackState = 2;

const MPMovieControlStyleNone: MPMovieControlStyle = 0;
/// `MPMovieControlModeHidden`, for `setMovieControlMode:` (iPhone OS 3.1
/// and earlier).
const MPMovieControlModeHidden: NSInteger = 2;

// Values might not be correct, but as these are linked symbol constants, it
// shouldn't matter.
pub const MPMoviePlayerPlaybackDidFinishNotification: &str =
    "MPMoviePlayerPlaybackDidFinishNotification";
/// Apparently an undocumented, private API. Spore Origins uses it.
pub const MPMoviePlayerContentPreloadDidFinishNotification: &str =
    "MPMoviePlayerContentPreloadDidFinishNotification";
/// iPhone OS 3.2's replacement for the one above.
pub const MPMoviePlayerLoadStateDidChangeNotification: &str =
    "MPMoviePlayerLoadStateDidChangeNotification";
pub const MPMoviePlayerScalingModeDidChangeNotification: &str =
    "MPMoviePlayerScalingModeDidChangeNotification";
/// Never posted, since movies don't really play yet.
pub const MPMovieDurationAvailableNotification: &str = "MPMovieDurationAvailableNotification";
// TODO: More notifications?
const MPMoviePlayerPlaybackDidFinishReasonUserInfoKey: &str =
    "MPMoviePlayerPlaybackDidFinishReasonUserInfoKey";

/// `NSNotificationName` values and other constants.
pub const CONSTANTS: ConstantExports = &[
    (
        "_MPMoviePlayerPlaybackDidFinishNotification",
        HostConstant::NSString(MPMoviePlayerPlaybackDidFinishNotification),
    ),
    (
        "_MPMoviePlayerContentPreloadDidFinishNotification",
        HostConstant::NSString(MPMoviePlayerContentPreloadDidFinishNotification),
    ),
    (
        "_MPMoviePlayerLoadStateDidChangeNotification",
        HostConstant::NSString(MPMoviePlayerLoadStateDidChangeNotification),
    ),
    (
        "_MPMoviePlayerScalingModeDidChangeNotification",
        HostConstant::NSString(MPMoviePlayerScalingModeDidChangeNotification),
    ),
    (
        "_MPMovieDurationAvailableNotification",
        HostConstant::NSString(MPMovieDurationAvailableNotification),
    ),
    (
        "_MPMoviePlayerPlaybackDidFinishReasonUserInfoKey",
        HostConstant::NSString(MPMoviePlayerPlaybackDidFinishReasonUserInfoKey),
    ),
];

struct MPMoviePlayerControllerHostObject {
    // NSURL *
    content_url: id,
    movie_source_type: MPMovieSourceType,
    should_autoplay: bool,
    control_style: MPMovieControlStyle,
    movie_control_mode: NSInteger,
    orientation: UIDeviceOrientation,
    repeat_mode: MPMovieRepeatMode,
    use_application_audio_session: bool,
    // UIView *, made when first asked for
    background_view: id,
    /// UIView *, made when first asked for. Once a game has it, the movie
    /// plays in it (iPhone OS 3.2), unless it's made full screen.
    view: id,
    fullscreen: bool,
}
impl HostObject for MPMoviePlayerControllerHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation MPMoviePlayerController: NSObject

// TODO: actual playback

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(MPMoviePlayerControllerHostObject {
        content_url: nil,
        movie_source_type: MPMovieSourceTypeUnknown,
        should_autoplay: true,
        control_style: 1, // MPMovieControlStyleDefault
        movie_control_mode: 0, // MPMovieControlModeDefault
        orientation: default_orientation(env),
        repeat_mode: MPMovieRepeatModeNone,
        use_application_audio_session: true,
        background_view: nil,
        view: nil,
        fullscreen: false,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithContentURL:(id)url { // NSURL*
    log!(
        "TODO: [(MPMoviePlayerController*){:?} initWithContentURL:{:?} ({:?})]",
        this,
        url,
        ns_url::to_rust_path(env, url),
    );

    retain(env, url);
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).content_url = url;

    // Act as if loading immediately completed (Spore Origins waits for this),
    // as iPhone OS 3.1 and 3.2+ tell it.
    retain(env, this);
    retain(env, this);
    let pending = &mut State::get(env).pending_notifications;
    pending.push_back(
        (MPMoviePlayerContentPreloadDidFinishNotification, this, Instant::now())
    );
    pending.push_back(
        (MPMoviePlayerLoadStateDidChangeNotification, this, Instant::now())
    );

    this
}

- (())dealloc {
    let host_obj = env.objc.borrow::<MPMoviePlayerControllerHostObject>(this);
    let (url, background_view) = (host_obj.content_url, host_obj.background_view);
    let view = host_obj.view;
    release(env, url);
    release(env, background_view);
    release(env, view);

    env.objc.dealloc_object(this, &mut env.mem);
}

- (id)contentURL {
    env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).content_url
}

- (id)backgroundColor {
    msg_class![env; UIColor blackColor] // TODO
}
- (())setBackgroundColor:(id)color { // UIColor*
    todo_objc_setter!(this, color);
}

- (())setScalingMode:(MPMovieScalingMode)mode {
    todo_objc_setter!(this, mode);
}
- (bool)useApplicationAudioSession {
    env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).use_application_audio_session
}
- (())setUseApplicationAudioSession:(bool)use_session {
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).use_application_audio_session =
        use_session;
}
- (MPMovieControlStyle)controlStyle {
    env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).control_style
}
- (())setControlStyle:(MPMovieControlStyle)style {
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).control_style = style;
}
- (bool)isFullscreen {
    env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).fullscreen
}
- (())setFullscreen:(bool)fullscreen {
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).fullscreen = fullscreen;
    update_native_frame(env);
}
- (bool)shouldAutoplay {
    env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).should_autoplay
}
- (())setShouldAutoplay:(bool)autoplay {
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).should_autoplay = autoplay;
}
- (())setInitialPlaybackTime:(NSTimeInterval)initial_time {
    todo_objc_setter!(this, initial_time);
}

// Faked playback has no time: its movie isn't really playing.
- (NSTimeInterval)currentPlaybackTime {
    if State::get(env).native_player == Some(this) {
        unsafe { (NATIVE_PLAYER.get().unwrap().time)() }
    } else {
        0.0
    }
}
- (())setCurrentPlaybackTime:(NSTimeInterval)time {
    if State::get(env).native_player == Some(this) {
        unsafe { (NATIVE_PLAYER.get().unwrap().seek)(time) };
    } else {
        log!("TODO: [{:?} setCurrentPlaybackTime:{}] (faked playback)", this, time);
    }
}

- (MPMovieRepeatMode)repeatMode {
    env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).repeat_mode
}
- (())setRepeatMode:(MPMovieRepeatMode)mode {
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).repeat_mode = mode;
}

// Whether the content is a file or a stream: only a hint for loading it.
- (MPMovieSourceType)movieSourceType {
    env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).movie_source_type
}
- (())setMovieSourceType:(MPMovieSourceType)source_type {
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).movie_source_type =
        source_type;
}

// Black where there's no movie, as on iOS.
- (id)view {
    let view = env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).view;
    if view != nil {
        return view;
    }
    let view: id = msg_class![env; UIView alloc];
    let view: id = msg![env; view init];
    let black: id = msg_class![env; UIColor blackColor];
    () = msg![env; view setBackgroundColor:black];
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).view = view;
    view
}

// For the game's own content behind the movie. TODO: it isn't shown, as
// there's no view to put it in yet.
- (id)backgroundView {
    let view = env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).background_view;
    if view != nil {
        return view;
    }
    let view: id = msg_class![env; UIView alloc];
    let view: id = msg![env; view init];
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).background_view = view;
    view
}

// Loading is faked as done at once (see initWithContentURL:).
- (NSUInteger)loadState {
    MPMovieLoadStatePlayable | MPMovieLoadStatePlaythroughOK
}

- (MPMoviePlaybackState)playbackState {
    let state = State::get(env);
    if state.native_player == Some(this) && state.native_paused {
        MPMoviePlaybackStatePaused
    } else if state.native_player == Some(this) {
        MPMoviePlaybackStatePlaying
    } else {
        MPMoviePlaybackStateStopped // TODO
    }
}

// iPhone OS 3.1 and earlier's way to choose the controls.
- (())setMovieControlMode:(NSInteger)mode {
    env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).movie_control_mode = mode;
}

// Another undocumented one! But some apps may still use it :/
// https://stackoverflow.com/a/1390079/2241008
- (())setOrientation:(UIDeviceOrientation)orientation animated:(bool)_animated {
    if (UIDeviceOrientationPortrait..=UIDeviceOrientationLandscapeRight).contains(&orientation) {
        env.objc.borrow_mut::<MPMoviePlayerControllerHostObject>(this).orientation = orientation;
    }
}

// MPMediaPlayback implementation
- (())prepareToPlay {
    log!("TODO: [(MPMoviePlayerController*){:?} prepareToPlay]", this);
    // Some games never call play, and wait for the movie to finish.
    if env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).should_autoplay {
        () = msg![env; this play];
    }
}

- (())play {
    log!("TODO: [(MPMoviePlayerController*){:?} play]", this);
    let state = State::get(env);
    if state.native_player == Some(this) && state.active_player == Some(this) {
        // Already playing, or paused.
        if std::mem::take(&mut state.native_paused) {
            unsafe { (NATIVE_PLAYER.get().unwrap().set_paused)(false) };
        }
        return;
    }
    if let Some(old) = env.framework_state.media_player.movie_player.active_player {
        let _: () = msg![env; old stop];
    }
    assert!(env.framework_state.media_player.movie_player.active_player.is_none());
    // Movie player is retained by the runtime until it is stopped
    retain(env, this);
    env.framework_state.media_player.movie_player.active_player = Some(this);

    if play_natively(env, this) {
        return;
    }

    // A repeating movie only ends when it's stopped.
    if env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).repeat_mode
        == MPMovieRepeatModeOne
    {
        return;
    }

    // Act as if playback immediately completed after 1 second
    // (various apps wait for this, such as BIA and Hero of Sparta).
    let notif = (MPMoviePlayerPlaybackDidFinishNotification, this, Instant::now().checked_add(Duration::from_millis(1000)).unwrap());
    for (name, obj, _) in &mut State::get(env).pending_notifications {
        // De-duplicate similar notifications. This can happen if app is calling
        // `play` twice on the same player object (case of NOVA2).
        if *name == MPMoviePlayerPlaybackDidFinishNotification && *obj == this {
            return;
        }
    }
    retain(env, this);
    State::get(env).pending_notifications.push_back(notif);
}

- (())pause {
    let state = State::get(env);
    if state.native_player == Some(this) {
        state.native_paused = true;
        unsafe { (NATIVE_PLAYER.get().unwrap().set_paused)(true) };
    } else {
        log!("TODO: [(MPMoviePlayerController*){:?} pause] (faked playback)", this);
    }
}

- (())stop {
    log!("TODO: [(MPMoviePlayerController*){:?} stop]", this);
    if env.framework_state.media_player.movie_player.active_player.is_some() {
        // Some applications (like NOVA2) may send 2 `stop` messages for each
        // 1 `play` message for the player. In that case, we want to release
        // the active player only once.
        assert!(this == env.framework_state.media_player.movie_player.active_player.take().unwrap());
        // A faked repeating movie never finished, so it does now.
        let repeats = env.objc.borrow::<MPMoviePlayerControllerHostObject>(this).repeat_mode
            == MPMovieRepeatModeOne;
        if repeats && State::get(env).native_player != Some(this) {
            retain(env, this);
            State::get(env).pending_notifications.push_back((
                MPMoviePlayerPlaybackDidFinishNotification,
                this,
                Instant::now(),
            ));
        }
        release(env, this);
    }
    // The finish notification is still posted, as for the faked playback.
    if State::get(env).native_player == Some(this) {
        unsafe { (NATIVE_PLAYER.get().unwrap().stop)() };
    }
}

@end

@implementation MPMoviePlayerViewController: UIViewController

- (id)initWithContentURL:(id)url {
    log!(
        "TODO: [(MPMoviePlayerViewController*){:?} initWithContentURL:{:?} ({:?})] -> nil",
        this,
        url,
        ns_url::to_rust_path(env, url),
    );
    release(env, this);
    nil // TODO
}

@end

};

/// iPhone OS 3.1's player always plays in landscape, home button on the
/// right, so some games' movies are made sideways for it. Games built for
/// 3.2 and later get one that follows the game's orientation.
fn default_orientation(env: &Environment) -> UIDeviceOrientation {
    if built_for_3_2(env) {
        UIDeviceOrientationUnknown
    } else {
        UIDeviceOrientationLandscapeLeft
    }
}

/// Whether the game was built for iPhone OS 3.2 or later, where its movies
/// play in a view inside its own.
fn built_for_3_2(env: &Environment) -> bool {
    let version = env.bundle.sdk_version();
    let version = version.or(env.bundle.minimum_os_version()).unwrap_or("");
    let mut parts = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= (3, 2)
}

/// Has the host play the player's movie, if it can. Returns `false` if it
/// can't, so that playback is faked instead.
fn play_natively(env: &mut Environment, this: id) -> bool {
    let Some(&native) = NATIVE_PLAYER.get() else {
        return false;
    };
    // A stopped movie that hasn't finished closing yet. Its reference
    // goes to the notification.
    if let Some(old) = State::get(env).native_player.take() {
        State::get(env).pending_notifications.push_back((
            MPMoviePlayerPlaybackDidFinishNotification,
            old,
            Instant::now(),
        ));
    }
    let host_obj = env.objc.borrow::<MPMoviePlayerControllerHostObject>(this);
    let url = host_obj.content_url;
    let orientation = host_obj.orientation;
    let repeats = host_obj.repeat_mode == MPMovieRepeatModeOne;
    let controls = host_obj.control_style != MPMovieControlStyleNone
        && host_obj.movie_control_mode != MPMovieControlModeHidden;
    let is_file: bool = msg![env; url isFileURL];
    if !is_file {
        log!("Can't play non-file movie URL {:?}, faking playback", url);
        return false;
    }
    // The game may be read from an IPA, so the host player gets a copy.
    let path = ns_url::to_rust_path(env, url);
    let Ok(bytes) = env.fs.read(&path) else {
        log!("Couldn't read movie {:?}, faking playback", path);
        return false;
    };
    // The extension tells the host player what kind of file it is.
    let extension = path.as_str().rsplit_once('.').map_or("", |(_, e)| e);
    let host_path = std::env::temp_dir().join(format!("Movie.{extension}"));
    if let Err(e) = std::fs::write(&host_path, bytes) {
        log!("Couldn't write {:?} ({}), faking playback", host_path, e);
        return false;
    }
    let host_path = CString::new(host_path.to_str().unwrap()).unwrap();
    // On 3.2, touches on a movie without controls reach the game's views,
    // e.g. to skip it. 3.1's player covered the whole screen.
    let passes_touches = !controls && built_for_3_2(env);
    unsafe {
        (native.play)(
            host_path.as_ptr(),
            controls,
            orientation,
            passes_touches,
            repeats,
        )
    };
    retain(env, this);
    State::get(env).native_player = Some(this);
    State::get(env).native_paused = false;
    update_native_frame(env);
    true
}

/// Tells the host player where the movie is, if it plays in its view.
fn update_native_frame(env: &mut Environment) {
    let Some(player) = State::get(env).native_player else {
        return;
    };
    let host_obj = env.objc.borrow::<MPMoviePlayerControllerHostObject>(player);
    let (view, fullscreen) = (host_obj.view, host_obj.fullscreen);
    if view == nil || fullscreen {
        return;
    }
    let corners = view_corners(env, view);
    let [(x0, y0), (x1, y1), (x2, y2)] = corners.unwrap_or_default();
    let (x0, y0, x1, y1) = (x0 as f64, y0 as f64, x1 as f64, y1 as f64);
    let (x2, y2) = (x2 as f64, y2 as f64);
    let frame = NATIVE_PLAYER.get().unwrap().frame;
    unsafe { frame(x0, y0, x1, y1, x2, y2, corners.is_some()) };
}

/// A view's top-left, top-right and bottom-left corners in the window's
/// points, or [None] if it isn't on screen.
fn view_corners(env: &mut Environment, view: id) -> Option<[(f32, f32); 3]> {
    let window: id = msg![env; view window];
    if window == nil {
        return None;
    }
    let mut current = view;
    while current != nil {
        let hidden: bool = msg![env; current isHidden];
        let alpha: CGFloat = msg![env; current alpha];
        if hidden || alpha <= 0.0 {
            return None;
        }
        current = msg![env; current superview];
    }
    let bounds: CGRect = msg![env; view bounds];
    let layer: id = msg![env; view layer];
    let CGRect { origin, size } = bounds;
    let corners = [
        origin,
        CGPoint {
            x: origin.x + size.width,
            y: origin.y,
        },
        CGPoint {
            x: origin.x,
            y: origin.y + size.height,
        },
    ];
    let corners = corners.map(|point| {
        let point: CGPoint = msg![env; layer convertPoint:point toLayer:nil];
        (point.x, point.y)
    });
    let window = env.window.as_ref()?;
    Some(corners.map(|point| window.app_point_to_window(point)))
}

/// For use by `NSRunLoop` via [super::handle_players]: check movie players'
/// status, send notifications if necessary.
pub(super) fn handle_players(env: &mut Environment) {
    update_native_frame(env);
    let finished = State::get(env)
        .native_player
        .filter(|_| unsafe { (NATIVE_PLAYER.get().unwrap().finished)() });
    // Its reference goes to the notification.
    if let Some(player) = finished {
        let state = State::get(env);
        state.native_player = None;
        state.pending_notifications.push_back((
            MPMoviePlayerPlaybackDidFinishNotification,
            player,
            Instant::now(),
        ));
    }

    let mut notifs_to_run = Vec::new();
    let pending_notifs = &mut State::get(env).pending_notifications;
    let mut i = 0;
    while i < pending_notifs.len() {
        let (name_str, object, time) = pending_notifs[i];
        if Instant::now() >= time {
            notifs_to_run.push((name_str, object));
            pending_notifs.swap_remove_back(i);
        } else {
            i += 1;
        }
    }
    for (name_str, object) in notifs_to_run {
        let name = ns_string::get_static_str(env, name_str);
        let center: id = msg_class![env; NSNotificationCenter defaultCenter];
        // TODO: should there be some user info attached?
        let _: () = msg![env; center postNotificationName:name object:object];
        release(env, object);
    }
}
