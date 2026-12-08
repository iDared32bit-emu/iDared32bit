/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Threads.

use crate::abi::{CallFromHost, GuestFunction};
use crate::dyld::{export_c_func, FunctionExports};
use crate::environment::ThreadBlock;
use crate::libc::errno::{EDEADLK, EINVAL, ESRCH};
use crate::mem::{self, ConstPtr, GuestUSize, MutPtr, MutVoidPtr, Ptr, SafeRead, PAGE_SIZE};
use crate::{Environment, ThreadId};
use std::collections::HashMap;

#[derive(Default)]
pub struct State {
    threads: HashMap<pthread_t, ThreadHostObject>,
    main_thread_object_created: bool,
}
impl State {
    fn get(env: &mut Environment) -> &mut Self {
        &mut env.libc_state.pthread.thread
    }
    /// Whether `pthread_cancel` was called for the thread.
    pub fn cancel_pending(&self, thread_id: ThreadId) -> bool {
        self.threads
            .values()
            .any(|o| o.thread_id == thread_id && o.cancel_pending && o.cancel_enabled)
    }
}

/// Apple's implementation is a 4-byte magic number followed by an 36-byte
/// opaque region. We only have to match the size theirs has.
#[derive(Copy, Clone, Debug)]
#[repr(C, packed)]
pub struct pthread_attr_t {
    /// Magic number (must be [MAGIC_ATTR])
    magic: u32,
    detachstate: i32,
    stacksize: GuestUSize,
    policy: i32,
    schedparam: sched_param,
    /// Top of a stack the app gave, or 0.
    stackaddr: GuestUSize,
    _unused: [u32; 4],
}
unsafe impl SafeRead for pthread_attr_t {}

#[derive(Copy, Clone, Debug, Default)]
#[repr(C, packed)]
pub struct sched_param {
    pub sched_priority: i32,
}
unsafe impl SafeRead for sched_param {}

const DEFAULT_ATTR: pthread_attr_t = pthread_attr_t {
    magic: MAGIC_ATTR,
    detachstate: PTHREAD_CREATE_JOINABLE,
    stacksize: mem::Mem::SECONDARY_THREAD_DEFAULT_STACK_SIZE,
    policy: 1, // SCHED_OTHER
    schedparam: sched_param { sched_priority: 0 },
    stackaddr: 0,
    _unused: [0; 4],
};

/// Apple's `struct _opaque_pthread_t`: a magic number, the cleanup handler
/// stack (used by the `pthread_cleanup_push` macro) and an opaque region. We
/// will store the actual data on the host instead.
#[repr(C, packed)]
pub struct OpaqueThread {
    /// Magic number (must be [MAGIC_THREAD])
    magic: u32,
    /// `struct __darwin_pthread_handler_rec*`
    cleanup_stack: MutPtr<HandlerRec>,
    _opaque: [u8; 596],
}
unsafe impl SafeRead for OpaqueThread {}
impl OpaqueThread {
    fn new() -> Self {
        OpaqueThread {
            magic: MAGIC_THREAD,
            cleanup_stack: Ptr::null(),
            _opaque: [0; 596],
        }
    }
}

/// Apple's `struct __darwin_pthread_handler_rec`.
#[repr(C, packed)]
struct HandlerRec {
    routine: GuestFunction,
    arg: MutVoidPtr,
    next: MutPtr<HandlerRec>,
}
unsafe impl SafeRead for HandlerRec {}

#[allow(non_camel_case_types)]
pub type pthread_t = MutPtr<OpaqueThread>;

struct ThreadHostObject {
    thread_id: ThreadId,
    joined_by: Option<ThreadId>,
    attr: pthread_attr_t,
    /// `pthread_cancel()` was called: it ends at a cancellation point.
    cancel_pending: bool,
    /// `pthread_setcancelstate()`: while off, a cancel waits.
    cancel_enabled: bool,
}

/// What a cancelled thread returns.
const PTHREAD_CANCELED: MutVoidPtr = Ptr::from_bits(1);

/// Arbitrarily-chosen magic number for `pthread_attr_t` (not Apple's).
const MAGIC_ATTR: u32 = u32::from_be_bytes(*b"ThAt");
/// Arbitrarily-chosen magic number for `pthread_t` (not Apple's).
const MAGIC_THREAD: u32 = u32::from_be_bytes(*b"THRD");

/// Custom typedef for readability (the C API just uses `int`)
type DetachState = i32;
const PTHREAD_CREATE_JOINABLE: DetachState = 1;
pub const PTHREAD_CREATE_DETACHED: DetachState = 2;

/// Value taken from an iOS 2.0 simulator
const PTHREAD_STACK_MIN: GuestUSize = 2 * PAGE_SIZE;

pub fn pthread_attr_init(env: &mut Environment, attr: MutPtr<pthread_attr_t>) -> i32 {
    env.mem.write(attr, DEFAULT_ATTR);
    0 // success
}
fn pthread_attr_getdetachstate(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    detachstate_ptr: MutPtr<DetachState>,
) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    let detachstate = env.mem.read(attr).detachstate;
    assert!(detachstate == PTHREAD_CREATE_JOINABLE || detachstate == PTHREAD_CREATE_DETACHED);
    env.mem.write(detachstate_ptr, detachstate);
    0 // success
}
pub fn pthread_attr_setdetachstate(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    detachstate: DetachState,
) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    assert!(detachstate == PTHREAD_CREATE_JOINABLE || detachstate == PTHREAD_CREATE_DETACHED); // should be EINVAL
    let mut attr_copy = env.mem.read(attr);
    attr_copy.detachstate = detachstate;
    env.mem.write(attr, attr_copy);
    0 // success
}
// Darwin's stack address is the stack's top (it grows down from there).
fn pthread_attr_setstackaddr(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    stackaddr: MutVoidPtr,
) -> i32 {
    if attr.is_null() || !stackaddr.to_bits().is_multiple_of(PAGE_SIZE) {
        return EINVAL;
    }
    check_magic!(env, attr, MAGIC_ATTR);
    let mut attr_copy = env.mem.read(attr);
    attr_copy.stackaddr = stackaddr.to_bits();
    env.mem.write(attr, attr_copy);
    0 // success
}
fn pthread_attr_getstackaddr(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    stackaddr: MutPtr<MutVoidPtr>,
) -> i32 {
    if attr.is_null() {
        return EINVAL;
    }
    check_magic!(env, attr, MAGIC_ATTR);
    let addr = env.mem.read(attr).stackaddr;
    env.mem.write(stackaddr, Ptr::from_bits(addr));
    0 // success
}
fn pthread_attr_getstacksize(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    stacksize: MutPtr<GuestUSize>,
) -> i32 {
    if attr.is_null() {
        return EINVAL;
    }
    check_magic!(env, attr, MAGIC_THREAD);
    let size = env.mem.read(attr).stacksize;
    env.mem.write(stacksize, size);
    0 // success
}
pub fn pthread_attr_setstacksize(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    stacksize: GuestUSize,
) -> i32 {
    if attr.is_null() || stacksize < PTHREAD_STACK_MIN || !stacksize.is_multiple_of(PAGE_SIZE) {
        return EINVAL;
    }
    check_magic!(env, attr, MAGIC_ATTR);
    let mut attr_copy = env.mem.read(attr);
    attr_copy.stacksize = stacksize;
    env.mem.write(attr, attr_copy);
    0 // success
}
fn pthread_attr_setinheritsched(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    inheritsched: i32,
) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    log!(
        "TODO: pthread_attr_setinheritsched({:?}, {})",
        attr,
        inheritsched
    );
    0 // success
}
fn pthread_attr_getschedpolicy(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    policy_ptr: MutPtr<i32>,
) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    let policy = env.mem.read(attr).policy;
    env.mem.write(policy_ptr, policy);
    0 // success
}
fn pthread_attr_setschedpolicy(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    policy: i32,
) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    let mut attr_copy = env.mem.read(attr);
    attr_copy.policy = policy;
    env.mem.write(attr, attr_copy);
    0 // success
}
fn pthread_attr_getschedparam(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    param_ptr: MutPtr<sched_param>,
) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    let param = env.mem.read(attr).schedparam;
    env.mem.write(param_ptr, param);
    0 // success
}
fn pthread_attr_setschedparam(
    env: &mut Environment,
    attr: MutPtr<pthread_attr_t>,
    param: ConstPtr<sched_param>,
) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    let sched_param = env.mem.read(param);
    let mut attr_copy = env.mem.read(attr);
    attr_copy.schedparam = sched_param;
    env.mem.write(attr, attr_copy);
    0 // success
}
fn pthread_attr_destroy(env: &mut Environment, attr: MutPtr<pthread_attr_t>) -> i32 {
    check_magic!(env, attr, MAGIC_ATTR);
    env.mem.write(
        attr,
        pthread_attr_t {
            magic: 0,
            detachstate: 0,
            stacksize: 0,
            policy: 0,
            schedparam: Default::default(),
            stackaddr: 0,
            _unused: Default::default(),
        },
    );
    0 // success
}

pub fn pthread_create(
    env: &mut Environment,
    thread: MutPtr<pthread_t>,
    attr: ConstPtr<pthread_attr_t>,
    start_routine: GuestFunction, // (*void)(void *)
    user_data: MutVoidPtr,
) -> i32 {
    let attr = if !attr.is_null() {
        check_magic!(env, attr, MAGIC_ATTR);
        env.mem.read(attr)
    } else {
        DEFAULT_ATTR
    };

    let stack_top = (attr.stackaddr != 0).then_some(attr.stackaddr);
    let thread_id = env.new_thread(start_routine, user_data, attr.stacksize, stack_top);

    let opaque = env.mem.alloc_and_write(OpaqueThread::new());
    env.mem.write(thread, opaque);

    assert!(!State::get(env).threads.contains_key(&opaque));
    State::get(env).threads.insert(
        opaque,
        ThreadHostObject {
            thread_id,
            joined_by: None,
            attr,
            cancel_pending: false,
            cancel_enabled: true,
        },
    );

    log_dbg!("pthread_create({:?}, {:?}, {:?}, {:?}) => 0 (success), created new pthread_t {:?} (thread ID: {})", thread, attr, start_routine, user_data, opaque, thread_id);

    0 // success
}

/// Darwin's `pthread_create` for a thread that only starts once given to
/// `thread_resume`.
fn pthread_create_suspended_np(
    env: &mut Environment,
    thread: MutPtr<pthread_t>,
    attr: ConstPtr<pthread_attr_t>,
    start_routine: GuestFunction, // (*void)(void *)
    user_data: MutVoidPtr,
) -> i32 {
    let res = pthread_create(env, thread, attr, start_routine, user_data);
    if res == 0 {
        let pthread = env.mem.read(thread);
        let thread_id = State::get(env).threads[&pthread].thread_id;
        env.suspend_thread(thread_id);
    }
    res
}

fn pthread_equal(env: &mut Environment, thread1: pthread_t, thread2: pthread_t) -> i32 {
    if State::get(env).threads.get(&thread1).unwrap().thread_id
        == State::get(env).threads.get(&thread2).unwrap().thread_id
    {
        1
    } else {
        0
    }
}

/// The touchHLE thread a `pthread_t` is for, if it's one this knows about.
pub fn thread_id_for_pthread(env: &mut Environment, thread: pthread_t) -> Option<ThreadId> {
    State::get(env)
        .threads
        .get(&thread)
        .map(|host_object| host_object.thread_id)
}

/// Lets the other threads run before this one carries on.
fn pthread_yield_np(env: &mut Environment) {
    env.yield_thread(ThreadBlock::NotBlocked);
}

pub fn pthread_self(env: &mut Environment) -> pthread_t {
    let current_thread = env.current_thread;
    if current_thread == 0 {
        return pthread_for_main_thread(env);
    }
    let (&ptr, _) = State::get(env)
        .threads
        .iter()
        .find(|&(_ptr, host_obj)| host_obj.thread_id == current_thread)
        .unwrap();
    ptr
}

/// The main thread's `pthread_t`, from any thread.
pub fn pthread_for_main_thread(env: &mut Environment) -> pthread_t {
    // The main thread is a special case since it's not created via pthreads,
    // so we need to create its object on-demand.
    if !State::get(env).main_thread_object_created {
        State::get(env).main_thread_object_created = true;

        let opaque = env.mem.alloc_and_write(OpaqueThread::new());

        assert!(!State::get(env).threads.contains_key(&opaque));
        State::get(env).threads.insert(
            opaque,
            ThreadHostObject {
                thread_id: 0,
                joined_by: None,
                attr: DEFAULT_ATTR,
                cancel_pending: false,
                cancel_enabled: true,
            },
        );
        log_dbg!(
            "pthread_self: created pthread object {:?} for main thread",
            opaque
        );
    }

    let (&ptr, _) = State::get(env)
        .threads
        .iter()
        .find(|&(_ptr, host_obj)| host_obj.thread_id == 0)
        .unwrap();
    ptr
}

fn pthread_exit(env: &mut Environment, value_ptr: MutVoidPtr) {
    exit_thread(env, value_ptr)
}

/// Runs the thread's cleanup handlers, newest first, as Darwin does when a
/// thread exits or is cancelled, then ends it.
fn exit_thread(env: &mut Environment, value_ptr: MutVoidPtr) {
    let thread = pthread_self(env);
    let stack: MutPtr<MutPtr<HandlerRec>> = (thread.cast::<u8>() + 4).cast();
    loop {
        let rec = env.mem.read(stack);
        if rec.is_null() {
            break;
        }
        let HandlerRec { routine, arg, next } = env.mem.read(rec);
        env.mem.write(stack, next);
        () = routine.call_from_host(env, (arg,));
    }
    env.exit_current_thread(value_ptr)
}

fn pthread_join(env: &mut Environment, thread: pthread_t, retval: MutPtr<MutVoidPtr>) -> i32 {
    testcancel(env);
    let current_thread = env.current_thread;
    let curr_pthread_t = pthread_self(env);
    // The joinee is the thread that is being waited on.
    let Some(joinee) = State::get(env).threads.get(&thread) else {
        log_dbg!("Thread attempted join with no thread, returning ESRCH!");
        return ESRCH;
    };
    let joinee_thread = joinee.thread_id;

    // FIXME?: Blocking on the main thread is technically allowed, but
    // effectively useless (as the main thread exiting means the whole
    // application exits). It complicates some handling and is probably safe to
    // ignore here.
    assert!(joinee_thread != 0);

    // Can't join thread with itself!
    if joinee_thread == current_thread {
        log_dbg!("Thread attempted join with self, returning EDEADLK!");
        return EDEADLK;
    }

    // Check that the current thread is not being waited on by the joinee, to
    // prevent deadlocks.
    // This only prevents 2-long cycles (matching aspen simulator), which is
    // to say:
    //       joining                joining        joining
    // [T1] --------> [T2]    [T1] --------> [T2] --------> [T3]
    //   ^              |       ^                             |
    //   |    joining   |       |           joining           |
    //   '--------------'       '-----------------------------'
    //  This is prevented,               but this is not.
    let host_obj_curr = State::get(env).threads.get(&curr_pthread_t).unwrap();
    if let Some(thread) = host_obj_curr.joined_by {
        if thread == joinee_thread {
            log_dbg!("Thread attempted deadlocking join, returning EDEADLK!");
            return EDEADLK;
        }
    }

    // Deattached threads cannot be joined with.
    let host_obj_joinee = State::get(env).threads.get_mut(&thread).unwrap();
    if host_obj_joinee.attr.detachstate == PTHREAD_CREATE_DETACHED {
        log_dbg!("Thread attempted join with deattached thread, returning EINVAL!");
        return EINVAL;
    }

    host_obj_joinee.joined_by = Some(current_thread);
    // The executor will write the return value (void*) to *retval after the
    // join occurs.
    env.join_with_thread(joinee_thread, retval);
    0
}

fn pthread_detach(env: &mut Environment, thread: pthread_t) -> i32 {
    let Some(host_obj_joinee) = State::get(env).threads.get_mut(&thread) else {
        // Defender Chronicles calls with non-existing threadid
        log_dbg!("Thread attempted detach a thread that doesnt exist, returning ESRCH!");
        return ESRCH;
    };

    if host_obj_joinee.attr.detachstate == PTHREAD_CREATE_DETACHED {
        log_dbg!("Thread attempted detach with deattached thread, returning EINVAL!");
        return EINVAL;
    }

    log!("TODO: pthread_detach({:?})", thread);
    0
}

fn pthread_setcanceltype(_env: &mut Environment, type_: i32, oldtype: MutPtr<i32>) -> i32 {
    log!("TODO: pthread_setcanceltype({}, {:?})", type_, oldtype);
    0
}
// Deferred cancellation, the default: the thread ends at its next
// cancellation point. TODO: pthread_cond_wait() and timedwait() are ones
// too, but must lock the mutex again first.
fn pthread_cancel(env: &mut Environment, thread: pthread_t) -> i32 {
    let Some(host_object) = State::get(env).threads.get_mut(&thread) else {
        return ESRCH;
    };
    host_object.cancel_pending = true;
    0
}
const PTHREAD_CANCEL_ENABLE: i32 = 1;
const PTHREAD_CANCEL_DISABLE: i32 = 0;
fn pthread_setcancelstate(env: &mut Environment, state: i32, oldstate: MutPtr<i32>) -> i32 {
    if state != PTHREAD_CANCEL_ENABLE && state != PTHREAD_CANCEL_DISABLE {
        return EINVAL;
    }
    let thread_id = env.current_thread;
    let threads = &mut State::get(env).threads;
    // The main thread may have no object yet, but is never cancelled.
    let old = match threads.values_mut().find(|o| o.thread_id == thread_id) {
        Some(o) => std::mem::replace(&mut o.cancel_enabled, state == PTHREAD_CANCEL_ENABLE),
        None => true,
    };
    if !oldstate.is_null() {
        let old = if old {
            PTHREAD_CANCEL_ENABLE
        } else {
            PTHREAD_CANCEL_DISABLE
        };
        env.mem.write(oldstate, old);
    }
    0
}
fn pthread_testcancel(env: &mut Environment) {
    testcancel(env);
}

/// A cancellation point: ends the current thread if it was cancelled.
pub fn testcancel(env: &mut Environment) {
    let current_thread = env.current_thread;
    if current_thread == 0 {
        return; // The main thread is never cancelled here.
    }
    if State::get(env).cancel_pending(current_thread) {
        log_dbg!("Thread {} cancelled", current_thread);
        exit_thread(env, PTHREAD_CANCELED);
    }
}

#[allow(non_camel_case_types)]
type mach_port_t = u32;

/// Undocumented Darwin function that returns a `mach_port_t`, which in practice
/// is used by apps as a unique thread ID.
fn pthread_mach_thread_np(env: &mut Environment, thread: pthread_t) -> mach_port_t {
    let host_object = State::get(env).threads.get(&thread).unwrap();
    // Must return thread_id + 1 to match mach_thread_self()
    // (Plus 1 is to avoid having MACH_PORT_NULL for the main thread)
    (host_object.thread_id + 1).try_into().unwrap()
}

/// Undocumented Darwin function that returns stack's "bottom" address
fn pthread_get_stackaddr_np(env: &mut Environment, thread: pthread_t) -> MutVoidPtr {
    let thread_id = State::get(env).threads.get(&thread).unwrap().thread_id;
    Ptr::from_bits(*env.threads[thread_id].stack.as_ref().unwrap().end())
}
/// Undocumented Darwin function that returns stack's size
fn pthread_get_stacksize_np(env: &mut Environment, thread: pthread_t) -> GuestUSize {
    let thread_id = State::get(env).threads.get(&thread).unwrap().thread_id;
    let start_unadjusted = env.threads[thread_id].stack.as_ref().unwrap().start();
    let start = if thread_id == 0 {
        // As tested on iPhone 3GS with iOS 4.0.1, for the main thread
        // the reported stack size is one short of a page size. Presumably,
        // the first stack page is guarded and not reported as usable.
        *start_unadjusted + PAGE_SIZE
    } else {
        *start_unadjusted
    };
    let end = env.threads[thread_id].stack.as_ref().unwrap().end();
    end.wrapping_add(1).wrapping_sub(start)
}

fn pthread_getschedparam(
    env: &mut Environment,
    thread: pthread_t,
    policy_ptr: MutPtr<i32>,
    param_ptr: MutPtr<sched_param>,
) -> i32 {
    let Some(host_object) = State::get(env).threads.get(&thread) else {
        return ESRCH;
    };
    let policy = host_object.attr.policy;
    let schedparam = host_object.attr.schedparam;

    if !policy_ptr.is_null() {
        env.mem.write(policy_ptr, policy);
    }
    if !param_ptr.is_null() {
        env.mem.write(param_ptr, schedparam);
    }
    0
}

fn pthread_setschedparam(
    env: &mut Environment,
    thread: pthread_t,
    policy: i32,
    param_ptr: ConstPtr<sched_param>,
) -> i32 {
    let param = env.mem.read(param_ptr);
    let Some(host_object) = State::get(env).threads.get_mut(&thread) else {
        return ESRCH;
    };
    host_object.attr.policy = policy;
    host_object.attr.schedparam = param;
    0
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(pthread_attr_init(_)),
    export_c_func!(pthread_attr_getdetachstate(_, _)),
    export_c_func!(pthread_attr_setdetachstate(_, _)),
    export_c_func!(pthread_attr_getstacksize(_, _)),
    export_c_func!(pthread_attr_setstacksize(_, _)),
    export_c_func!(pthread_attr_setstackaddr(_, _)),
    export_c_func!(pthread_attr_getstackaddr(_, _)),
    export_c_func!(pthread_attr_setinheritsched(_, _)),
    export_c_func!(pthread_attr_getschedpolicy(_, _)),
    export_c_func!(pthread_attr_setschedpolicy(_, _)),
    export_c_func!(pthread_attr_getschedparam(_, _)),
    export_c_func!(pthread_attr_setschedparam(_, _)),
    export_c_func!(pthread_attr_destroy(_)),
    export_c_func!(pthread_create(_, _, _, _)),
    export_c_func!(pthread_create_suspended_np(_, _, _, _)),
    export_c_func!(pthread_equal(_, _)),
    export_c_func!(pthread_self()),
    export_c_func!(pthread_yield_np()),
    export_c_func!(pthread_join(_, _)),
    export_c_func!(pthread_exit(_)),
    export_c_func!(pthread_detach(_)),
    export_c_func!(pthread_setcanceltype(_, _)),
    export_c_func!(pthread_setcancelstate(_, _)),
    export_c_func!(pthread_cancel(_)),
    export_c_func!(pthread_testcancel()),
    export_c_func!(pthread_mach_thread_np(_)),
    export_c_func!(pthread_get_stackaddr_np(_)),
    export_c_func!(pthread_get_stacksize_np(_)),
    export_c_func!(pthread_getschedparam(_, _, _)),
    export_c_func!(pthread_setschedparam(_, _, _)),
];
