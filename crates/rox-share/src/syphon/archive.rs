//! The keyed archives Syphon's messages carry: one NSString or one NSNumber each, secure-coded.
//! CFString, CFNumber and CFData are the same objects as their NS names, so only the two
//! archiver calls go through Objective-C.

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

use super::cf::{self, Cf, Ref};

/// No message is longer: a UUID string or a number archives to a few hundred bytes.
const MAX_ARCHIVE: usize = 4096;
const MAX_TEXT: usize = 256;

pub(crate) fn pack(object: &Cf) -> Option<Cf> {
    autoreleasepool(|_| {
        let root = object.as_ref() as *mut AnyObject;
        let no_error = std::ptr::null_mut::<*mut AnyObject>();
        // SAFETY: a string or a number, both of which secure-code, and a null error pointer.
        let data: *mut AnyObject = unsafe {
            msg_send![
                class!(NSKeyedArchiver),
                archivedDataWithRootObject: root,
                requiringSecureCoding: true,
                error: no_error,
            ]
        };

        Cf::kept(data.cast())
    })
}

pub(crate) fn pack_text(text: &str) -> Option<Cf> {
    pack(&cf::string(text))
}

pub(crate) fn pack_number(value: i64) -> Option<Cf> {
    pack(&cf::number(value))
}

/// Another program's archive, held to `MAX_ARCHIVE` bytes and to the one class asked for.
fn unpack<T>(
    data: Ref,
    class: &objc2::runtime::AnyClass,
    read: impl FnOnce(Ref) -> Option<T>,
) -> Option<T> {
    cf::bytes(data, MAX_ARCHIVE)?;

    autoreleasepool(|_| {
        let no_error = std::ptr::null_mut::<*mut AnyObject>();
        // SAFETY: `data` is the CFData a message port handed over, and the unarchiver makes
        // nothing but an object of `class`.
        let object: *mut AnyObject = unsafe {
            msg_send![
                class!(NSKeyedUnarchiver),
                unarchivedObjectOfClass: class,
                fromData: data as *mut AnyObject,
                error: no_error,
            ]
        };

        read(object.cast())
    })
}

pub(crate) fn unpack_text(data: Ref) -> Option<String> {
    unpack(data, class!(NSString), |object| cf::text(object, MAX_TEXT))
}

pub(crate) fn unpack_number(data: Ref) -> Option<i64> {
    unpack(data, class!(NSNumber), cf::whole)
}
