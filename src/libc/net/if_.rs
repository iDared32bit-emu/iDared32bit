/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `net/if.h`

use crate::dyld::FunctionExports;
use crate::export_c_func;
use crate::libc::errno::{set_errno, ENXIO};
use crate::mem::{ConstPtr, Ptr};
use crate::Environment;

// TODO: struct definition
#[allow(non_camel_case_types)]
struct if_nameindex {}

fn if_nameindex(_env: &mut Environment) -> ConstPtr<if_nameindex> {
    // TODO: implement
    Ptr::null()
}

/// There are no network interfaces here (see [if_nameindex()]), so every name
/// is unknown, as on iOS for a name it doesn't have.
fn if_nametoindex(env: &mut Environment, name: ConstPtr<u8>) -> u32 {
    let name = env.mem.cstr_at_utf8(name).unwrap_or("?");
    log!("if_nametoindex({name:?}): no network interfaces here, returning 0");
    set_errno(env, ENXIO);
    0
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(if_nameindex()),
    export_c_func!(if_nametoindex(_)),
];
