/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! The CoreFoundation Network framework.

pub mod cf_host;
pub mod cf_http_message;

const CONSTANTS: crate::dyld::ConstantExports = &[
    (
        "_kCFStreamErrorDomainNetServices",
        crate::dyld::HostConstant::Custom(|env| {
            let domain = crate::frameworks::foundation::ns_net_service::NET_SERVICES_ERROR_DOMAIN;
            env.mem.alloc_and_write(domain).cast_void().cast_const()
        }),
    ),
    (
        "_kCFStreamErrorDomainNetDB",
        crate::dyld::HostConstant::Custom(|env| {
            let domain = cf_host::NET_DB_ERROR_DOMAIN;
            env.mem.alloc_and_write(domain).cast_void().cast_const()
        }),
    ),
];

pub const DYLIB: crate::dyld::HostDylib = crate::dyld::HostDylib {
    path: "/System/Library/Frameworks/CFNetwork.framework/CFNetwork",
    aliases: &[],
    class_exports: &[cf_host::CLASSES],
    constant_exports: &[cf_http_message::CONSTANTS, CONSTANTS],
    function_exports: &[cf_host::FUNCTIONS, cf_http_message::FUNCTIONS],
};
