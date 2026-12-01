/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Miscellaneous parts of `unistd.h`

use crate::dyld::{export_c_func, FunctionExports};
use crate::fs::FsError;
use crate::fs::GuestPath;
use crate::libc::errno::{
    set_errno, EACCES, EINVAL, EIO, ENOENT, ENOMEM, ENOTDIR, ENOTEMPTY, EROFS,
};
use crate::libc::posix_io::{FileDescriptor, STDERR_FILENO, STDIN_FILENO, STDOUT_FILENO};
use crate::libc::pthread::thread::testcancel;
use crate::mem::{ConstPtr, GuestISize, GuestUSize, MutPtr, MutVoidPtr, Ptr, PAGE_SIZE};
use crate::Environment;
use std::time::Duration;

#[allow(non_camel_case_types)]
type useconds_t = u32;

#[derive(Default)]
pub struct State {
    /// `sbrk`'s region: the current break and the bytes left after it.
    sbrk: Option<(GuestUSize, GuestUSize)>,
}

const F_OK: i32 = 0; // file existence
const X_OK: i32 = 1; // execute/search permission
const W_OK: i32 = 2; // write permission
const R_OK: i32 = 4; // read permission

/// SycConf name type. This alias is for readability, POSIX just uses `int`.
type SysConfName = i32;
const _SC_PAGESIZE: SysConfName = 29;
const _SC_NPROCESSORS_ONLN: SysConfName = 58;

// sleep(), usleep() and nanosleep() are cancellation points.
fn sleep(env: &mut Environment, seconds: u32) -> u32 {
    testcancel(env);
    env.sleep(Duration::from_secs(seconds.into()));
    testcancel(env);
    // sleep() returns the amount of time remaining that should have been slept,
    // but wasn't, if the thread was woken up early by a signal.
    // touchHLE never does that currently, so 0 is always correct here.
    0
}

fn usleep(env: &mut Environment, useconds: useconds_t) -> i32 {
    // TODO: handle errno properly
    set_errno(env, 0);

    testcancel(env);
    env.sleep(Duration::from_micros(useconds.into()));
    testcancel(env);
    0 // success
}

#[allow(non_camel_case_types)]
pub type pid_t = i32;
#[allow(non_camel_case_types)]
type gid_t = u32;

pub fn getpid(_env: &mut Environment) -> pid_t {
    // Not a real value, since touchHLE only simulates a single process.
    // PID 0 would be init, which is a bit unrealistic, so let's go with 1.
    1
}
pub fn getppid(_env: &mut Environment) -> pid_t {
    // Included just for completeness. Surely no app ever calls this.
    0
}
fn getgid(_env: &mut Environment) -> gid_t {
    // Not a real value
    0
}

fn isatty(env: &mut Environment, fd: FileDescriptor) -> i32 {
    // TODO: handle errno properly
    set_errno(env, 0);

    if [STDIN_FILENO, STDOUT_FILENO, STDERR_FILENO].contains(&fd) {
        1
    } else {
        0
    }
}

fn access(env: &mut Environment, path: ConstPtr<u8>, mode: i32) -> i32 {
    // TODO: handle errno properly
    set_errno(env, 0);

    let binding = env.mem.cstr_at_utf8(path).unwrap();
    let guest_path = GuestPath::new(&binding);
    let (exists, read, write, execute) = env.fs.access(guest_path);
    assert_eq!(
        mode & !(F_OK | R_OK | W_OK | X_OK),
        0,
        "access() mode {mode:#x}"
    );
    // Existence, then each requested check in turn.
    let error = if !exists {
        Some(ENOENT)
    } else if mode & R_OK != 0 && !read {
        // TODO: is it the correct error?
        Some(EACCES)
    } else if mode & W_OK != 0 && !write {
        Some(EROFS)
    } else if mode & X_OK != 0 && !execute {
        Some(EACCES)
    } else {
        None
    };
    if let Some(error) = error {
        set_errno(env, error);
        -1
    } else {
        0
    }
}

fn unlink(env: &mut Environment, path: ConstPtr<u8>) -> i32 {
    // TODO: handle errno properly
    set_errno(env, 0);

    log_dbg!("unlink({:?} '{:?}')", path, env.mem.cstr_at_utf8(path));

    let path_str = env.mem.cstr_at_utf8(path).unwrap();
    let guest_path = GuestPath::new(&path_str);
    match env.fs.remove(guest_path) {
        Ok(()) => 0,
        Err(_) => {
            log!(
                "unlink({:?} '{:?}') failed",
                path,
                env.mem.cstr_at_utf8(path)
            );
            -1
        }
    }
}

fn rmdir(env: &mut Environment, path: ConstPtr<u8>) -> i32 {
    let path_str = env.mem.cstr_at_utf8(path).unwrap();
    let guest_path = GuestPath::new(&path_str);
    let error = if !env.fs.exists(guest_path) {
        ENOENT
    } else if !env.fs.is_dir(guest_path) {
        ENOTDIR
    } else {
        match env.fs.remove(guest_path) {
            Ok(()) => return 0,
            Err(FsError::DirectoryNotEmpty) => ENOTEMPTY,
            Err(FsError::AccessDenied | FsError::ReadonlyParentDir) => EACCES,
            Err(err) => {
                log!("Warning: rmdir({:?}) failed with {:?}", path_str, err);
                EIO
            }
        }
    };
    set_errno(env, error);
    -1
}

fn gethostname(env: &mut Environment, name: MutPtr<u8>, namelen: GuestUSize) -> i32 {
    // TODO: define unique hostname once networking is supported
    let hostname = "touchHLE";
    let len: GuestUSize = hostname.len().try_into().unwrap();
    // TODO: check against HOST_NAME_MAX
    assert!(namelen > len);
    env.mem
        .bytes_at_mut(name, len)
        .copy_from_slice(hostname.as_bytes());
    env.mem.write(name + len, b'\0');
    0 // Success
}

/// Darwin has no real program break: `sbrk` hands out a 4 MiB region,
/// reserved on first use. It never shrinks, so a zero or negative
/// increment just gives the current break.
fn sbrk(env: &mut Environment, increment: i32) -> MutVoidPtr {
    const REGION_SIZE: GuestUSize = 4 * 1024 * 1024;
    let (brk, left) = match env.libc_state.unistd.sbrk {
        Some(region) => region,
        None => match env.mem.vm_alloc(None, REGION_SIZE) {
            Ok(start) => (start.to_bits(), REGION_SIZE),
            Err(_) => {
                set_errno(env, ENOMEM);
                return Ptr::from_bits(GuestUSize::MAX);
            }
        },
    };
    env.libc_state.unistd.sbrk = Some((brk, left));
    let increment = increment.max(0) as GuestUSize;
    if increment > left {
        set_errno(env, ENOMEM);
        return Ptr::from_bits(GuestUSize::MAX);
    }
    env.libc_state.unistd.sbrk = Some((brk + increment, left - increment));
    Ptr::from_bits(brk)
}

fn getpagesize(_env: &mut Environment) -> i32 {
    PAGE_SIZE.try_into().unwrap()
}

fn readlink(
    env: &mut Environment,
    path: ConstPtr<u8>,
    buf: MutPtr<u8>,
    buf_size: GuestISize,
) -> GuestISize {
    log!(
        "TODO: readlink({:?} '{}', {:?}, {}) -> -1",
        path,
        env.mem.cstr_at_utf8(path).unwrap(),
        buf,
        buf_size,
    );
    // Current implementation of guest's file system doesn't
    // support symbolic links, so the call should unconditionally fail.
    set_errno(env, EINVAL);
    -1
}

fn getdtablesize(_env: &mut Environment) -> i32 {
    // Both macOS 15.7.4 and iOS 4.0.1 reports same dtable size.
    // TODO: Issue an error on `open` if table is full.
    256
}

fn sysconf(_env: &mut Environment, name: i32) -> i32 {
    match name {
        _SC_PAGESIZE => PAGE_SIZE.try_into().unwrap(),
        _SC_NPROCESSORS_ONLN => 1,
        _ => unimplemented!("TODO: sysconf(name: {})", name),
    }
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(sleep(_)),
    export_c_func!(usleep(_)),
    export_c_func!(getpid()),
    export_c_func!(getppid()),
    export_c_func!(isatty(_)),
    export_c_func!(access(_, _)),
    export_c_func!(unlink(_)),
    export_c_func!(rmdir(_)),
    export_c_func!(gethostname(_, _)),
    export_c_func!(getpagesize()),
    export_c_func!(sbrk(_)),
    export_c_func!(getgid()),
    export_c_func!(readlink(_, _, _)),
    export_c_func!(getdtablesize()),
    export_c_func!(sysconf(_)),
];
