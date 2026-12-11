/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `GKSession` (Bluetooth and Wi-Fi peer-to-peer).
//!
//! There's no other device to find, so no peer ever shows up: sessions
//! work, but connecting and sending fail, as when nobody is nearby.

use crate::dyld::{ConstantExports, HostConstant};
use crate::environment::Environment;
use crate::frameworks::foundation::{ns_array, ns_string, NSInteger};
use crate::mem::MutPtr;
use crate::objc::{
    autorelease, id, msg, msg_class, nil, objc_classes, release, ClassExports, HostObject,
    NSZonePtr,
};

const GKSessionErrorDomain: &str = "com.apple.gamekit.GKSessionErrorDomain";
const GKSessionPeerNotFoundError: NSInteger = 30501;
const GKSessionTimedOutError: NSInteger = 30503;
const GKSessionNotConnectedError: NSInteger = 30508;

pub const CONSTANTS: ConstantExports = &[(
    "_GKSessionErrorDomain",
    HostConstant::NSString(GKSessionErrorDomain),
)];

#[derive(Default)]
struct GKSessionHostObject {
    session_id: id,
    display_name: id,
    peer_id: id,
    mode: i32,
    available: bool,
    disconnect_timeout: f64,
    /// Not retained, as on iOS.
    delegate: id,
    /// Not retained. Never called, as no data arrives.
    handler: id,
}
impl HostObject for GKSessionHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation GKSession: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(GKSessionHostObject {
        disconnect_timeout: 20.0,
        ..Default::default()
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithSessionID:(id)session_id // NSString*
            displayName:(id)display_name // NSString*
            sessionMode:(i32)mode {
    log!(
        "[(GKSession*){:?} initWithSessionID:{:?} displayName:{:?} sessionMode:{}]: no other device will be found",
        this,
        to_string(env, session_id),
        to_string(env, display_name),
        mode,
    );
    let session_id: id = msg![env; session_id copy];
    // iOS uses the device name when there's none.
    let display_name = if display_name == nil {
        ns_string::get_static_str(env, "iPhone")
    } else {
        display_name
    };
    let display_name: id = msg![env; display_name copy];
    // Peer IDs are numbers in strings.
    let peer_id = ns_string::from_rust_string(env, this.to_bits().to_string());
    let host_object = env.objc.borrow_mut::<GKSessionHostObject>(this);
    host_object.session_id = session_id;
    host_object.display_name = display_name;
    host_object.peer_id = peer_id;
    host_object.mode = mode;
    this
}

- (id)delegate {
    env.objc.borrow::<GKSessionHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<GKSessionHostObject>(this).delegate = delegate;
}

- (id)sessionID {
    env.objc.borrow::<GKSessionHostObject>(this).session_id
}
- (id)displayName {
    env.objc.borrow::<GKSessionHostObject>(this).display_name
}
- (id)peerID {
    env.objc.borrow::<GKSessionHostObject>(this).peer_id
}
- (i32)sessionMode {
    env.objc.borrow::<GKSessionHostObject>(this).mode
}

- (bool)isAvailable {
    env.objc.borrow::<GKSessionHostObject>(this).available
}
- (())setAvailable:(bool)available {
    env.objc.borrow_mut::<GKSessionHostObject>(this).available = available;
}

- (f64)disconnectTimeout {
    env.objc.borrow::<GKSessionHostObject>(this).disconnect_timeout
}
- (())setDisconnectTimeout:(f64)timeout {
    env.objc.borrow_mut::<GKSessionHostObject>(this).disconnect_timeout = timeout;
}

- (())setDataReceiveHandler:(id)handler withContext:(MutPtr<u8>)_context {
    env.objc.borrow_mut::<GKSessionHostObject>(this).handler = handler;
}

- (id)peersWithConnectionState:(i32)_state {
    let peers = ns_array::from_vec(env, vec![]);
    autorelease(env, peers)
}

- (id)displayNameForPeer:(id)peer_id { // NSString*
    let &GKSessionHostObject { peer_id: own, display_name, .. } = env.objc.borrow(this);
    if msg![env; peer_id isEqualToString:own] {
        display_name
    } else {
        nil
    }
}

- (())connectToPeer:(id)peer_id // NSString*
        withTimeout:(f64)timeout {
    // The peer can't be there, so it times out.
    let sel = env.objc.lookup_selector("_touchHLE_connectionFailed:").unwrap();
    () = msg![env; this performSelector:sel withObject:peer_id afterDelay:timeout];
}
- (())cancelConnectToPeer:(id)_peer_id { // NSString*
}

- (bool)acceptConnectionFromPeer:(id)_peer_id // NSString*
                           error:(MutPtr<id>)error {
    set_error(env, error, GKSessionPeerNotFoundError);
    false
}
- (())denyConnectionFromPeer:(id)_peer_id { // NSString*
}

- (bool)sendData:(id)_data // NSData*
         toPeers:(id)_peers // NSArray*
    withDataMode:(i32)_mode
           error:(MutPtr<id>)error {
    set_error(env, error, GKSessionNotConnectedError);
    false
}
- (bool)sendDataToAllPeers:(id)_data // NSData*
              withDataMode:(i32)_mode
                     error:(MutPtr<id>)error {
    set_error(env, error, GKSessionNotConnectedError);
    false
}

- (())disconnectFromAllPeers {
}
- (())disconnectPeerFromAllPeers:(id)_peer_id { // NSString*
}

- (())_touchHLE_connectionFailed:(id)peer_id { // NSString*
    let delegate = env.objc.borrow::<GKSessionHostObject>(this).delegate;
    if delegate == nil {
        return;
    }
    // The app might never have used the selector.
    let Some(sel) = env
        .objc
        .lookup_selector("session:connectionWithPeerFailed:withError:")
    else {
        return;
    };
    if !env.objc.object_has_method(&env.mem, delegate, sel) {
        return;
    }
    let error = make_error(env, GKSessionTimedOutError);
    () = msg![env; delegate session:this
                connectionWithPeerFailed:peer_id
                               withError:error];
}

- (())dealloc {
    let &GKSessionHostObject { session_id, display_name, peer_id, .. } = env.objc.borrow(this);
    release(env, session_id);
    release(env, display_name);
    release(env, peer_id);
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

};

fn to_string(env: &mut Environment, string: id) -> String {
    if string == nil {
        "(null)".into()
    } else {
        ns_string::to_rust_string(env, string).into_owned()
    }
}

fn make_error(env: &mut Environment, code: NSInteger) -> id {
    let domain = ns_string::get_static_str(env, GKSessionErrorDomain);
    msg_class![env; NSError errorWithDomain:domain code:code userInfo:nil]
}

fn set_error(env: &mut Environment, error: MutPtr<id>, code: NSInteger) {
    if !error.is_null() {
        let new_error = make_error(env, code);
        env.mem.write(error, new_error);
    }
}
