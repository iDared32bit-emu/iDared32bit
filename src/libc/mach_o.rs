/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `Mach-O` related functions.

use crate::dyld::{export_c_func, FunctionExports};
use crate::mem::{ConstPtr, GuestUSize, MutPtr, SafeRead};
use crate::Environment;

#[derive(Default)]
pub struct State {
    local_arch_info: Option<ConstPtr<NXArchInfo>>,
}

#[repr(C, packed)]
pub struct NXArchInfo {
    name: ConstPtr<u8>,
    cputype: i32,
    cpusubtype: i32,
    /// `NXByteOrder`
    byteorder: u32,
    description: ConstPtr<u8>,
}
unsafe impl SafeRead for NXArchInfo {}

/// The CPU `hw.cputype` and `hw.cpusubtype` report: ARM, ARMv6.
fn NXGetLocalArchInfo(env: &mut Environment) -> ConstPtr<NXArchInfo> {
    if let Some(info) = env.libc_state.mach_o.local_arch_info {
        return info;
    }
    let name = env.mem.alloc_and_write_cstr(b"armv6").cast_const();
    let description = env.mem.alloc_and_write_cstr(b"arm v6").cast_const();
    let info = env.mem.alloc_and_write(NXArchInfo {
        name,
        cputype: 12,   // CPU_TYPE_ARM
        cpusubtype: 6, // CPU_SUBTYPE_ARM_V6
        byteorder: 1,  // NX_LittleEndian
        description,
    });
    let info = info.cast_const();
    env.libc_state.mach_o.local_arch_info = Some(info);
    info
}

fn _NSGetExecutablePath(env: &mut Environment, buf: MutPtr<u8>, buf_size: MutPtr<u32>) -> i32 {
    let binding = env.bundle.executable_path();
    let bin_path = binding.as_str();

    let size = env.mem.read(buf_size);
    let len: GuestUSize = bin_path.len().try_into().unwrap();
    assert!(len < size);

    env.mem
        .bytes_at_mut(buf, len)
        .copy_from_slice(bin_path.as_bytes());
    env.mem.write(buf + len, b'\0');
    0
}

fn get_end(env: &mut Environment) -> u32 {
    // Assume app binary is the first.
    // From https://www.manpagez.com/man/3/get_end/
    // `In a Mach-O file <...> get_end returns the first address after
    // the last segment in the executable`
    // It was confirmed on a real device with the TestApp binary.
    env.bins[0].last_segment_end
}

fn get_etext(env: &mut Environment) -> u32 {
    // Assume app binary is the first.
    let app_sections = &env.bins[0].sections;
    assert_eq!(
        app_sections
            .iter()
            .filter(|s| s.name.to_uppercase() == "__TEXT")
            .count(),
        1
    );
    let text_section = app_sections
        .iter()
        .find(|s| s.name.to_uppercase() == "__TEXT")
        .unwrap();
    text_section.next_section_addr()
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(_NSGetExecutablePath(_, _)),
    export_c_func!(NXGetLocalArchInfo()),
    export_c_func!(get_end()),
    export_c_func!(get_etext()),
];
