/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `sys/timeb.h`

use crate::dyld::FunctionExports;
use crate::libc::time::time_t;
use crate::mem::{MutPtr, SafeRead};
use crate::{export_c_func, Environment};
use std::time::SystemTime;

#[allow(non_camel_case_types)]
#[repr(C, packed)]
#[derive(Copy, Clone, Debug)]
struct timeb {
    /// Seconds since the epoch
    time: time_t,
    /// Up to 1000 milliseconds of more-precise interval
    millitm: u16,
    /// The local time zone
    timezone: i16,
    /// Daylight Saving time flag
    dstflag: i16,
}
unsafe impl SafeRead for timeb {}

fn ftime(env: &mut Environment, tb: MutPtr<timeb>) -> i32 {
    let epoch_duration = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    let time64 = epoch_duration.as_secs();
    let time = time64 as time_t;
    let millitm: u16 = (epoch_duration.as_millis() % 1000) as u16;
    let (offset, is_dst, _) = crate::libc::time::host_local_time(time64 as i64);

    env.mem.write(
        tb,
        timeb {
            time,
            millitm,
            // Minutes west of UTC.
            timezone: (-offset / 60) as i16,
            dstflag: is_dst.into(),
        },
    );
    0 // Success (always)
}

pub const FUNCTIONS: FunctionExports = &[export_c_func!(ftime(_))];
