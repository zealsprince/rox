//! The CoreFoundation and IOSurface calls Syphon's wire takes, and owned wrappers for what they
//! hand back. Everything here is plain C: only the keyed archives in `archive` need Objective-C.

use std::ffi::{c_char, c_void};
use std::ptr::NonNull;

pub(crate) type Ref = *const c_void;

#[repr(C)]
pub(crate) struct PortContext {
    pub(crate) version: isize,
    pub(crate) info: *mut c_void,
    pub(crate) retain: *const c_void,
    pub(crate) release: *const c_void,
    pub(crate) copy_description: *const c_void,
}

pub(crate) type PortCallback = extern "C" fn(Ref, i32, Ref, *mut c_void) -> Ref;
pub(crate) type NoteCallback = extern "C" fn(Ref, *mut c_void, Ref, Ref, Ref);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
    static kCFBooleanTrue: Ref;

    fn CFRetain(object: Ref) -> Ref;
    fn CFRelease(object: Ref);
    fn CFGetTypeID(object: Ref) -> usize;

    fn CFStringGetTypeID() -> usize;
    fn CFStringCreateWithBytes(
        allocator: Ref,
        bytes: *const u8,
        len: isize,
        encoding: u32,
        external: u8,
    ) -> Ref;
    fn CFStringGetLength(string: Ref) -> isize;
    fn CFStringGetBytes(
        string: Ref,
        range: Range,
        encoding: u32,
        loss: u8,
        external: u8,
        buffer: *mut u8,
        max: isize,
        used: *mut isize,
    ) -> isize;

    fn CFNumberGetTypeID() -> usize;
    fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> u8;

    fn CFDictionaryGetTypeID() -> usize;
    fn CFDictionaryCreateMutable(
        allocator: Ref,
        capacity: isize,
        keys: *const c_void,
        values: *const c_void,
    ) -> Ref;
    fn CFDictionarySetValue(dictionary: Ref, key: Ref, value: Ref);
    fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;

    fn CFArrayCreate(
        allocator: Ref,
        values: *const Ref,
        count: isize,
        callbacks: *const c_void,
    ) -> Ref;

    fn CFDataGetLength(data: Ref) -> isize;
    fn CFDataGetBytePtr(data: Ref) -> *const u8;

    fn CFUUIDCreate(allocator: Ref) -> Ref;
    fn CFUUIDCreateString(allocator: Ref, uuid: Ref) -> Ref;

    fn CFBundleGetMainBundle() -> Ref;
    fn CFBundleGetValueForInfoDictionaryKey(bundle: Ref, key: Ref) -> Ref;

    fn CFMessagePortCreateLocal(
        allocator: Ref,
        name: Ref,
        callout: PortCallback,
        context: *const PortContext,
        free_info: *mut u8,
    ) -> Ref;
    fn CFMessagePortCreateRemote(allocator: Ref, name: Ref) -> Ref;
    fn CFMessagePortSetDispatchQueue(port: Ref, queue: Ref);
    fn CFMessagePortInvalidate(port: Ref);
    fn CFMessagePortIsValid(port: Ref) -> u8;
    fn CFMessagePortSendRequest(
        remote: Ref,
        id: i32,
        data: Ref,
        send_timeout: f64,
        receive_timeout: f64,
        reply_mode: Ref,
        reply: *mut Ref,
    ) -> i32;

    fn CFNotificationCenterGetDistributedCenter() -> Ref;
    fn CFNotificationCenterAddObserver(
        center: Ref,
        observer: *const c_void,
        callback: NoteCallback,
        name: Ref,
        object: Ref,
        suspension: isize,
    );
    fn CFNotificationCenterPostNotificationWithOptions(
        center: Ref,
        name: Ref,
        object: Ref,
        user_info: Ref,
        options: usize,
    );
}

#[link(name = "System", kind = "dylib")]
unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attributes: Ref) -> Ref;
    fn dispatch_sync_f(queue: Ref, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_release(object: Ref);
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    static kIOSurfaceWidth: Ref;
    static kIOSurfaceHeight: Ref;
    static kIOSurfaceBytesPerElement: Ref;
    static kIOSurfacePixelFormat: Ref;
    static kIOSurfaceIsGlobal: Ref;

    fn IOSurfaceCreate(properties: Ref) -> Ref;
    fn IOSurfaceLookup(id: u32) -> Ref;
    fn IOSurfaceGetID(surface: Ref) -> u32;
    fn IOSurfaceLock(surface: Ref, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: Ref, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(surface: Ref) -> *mut u8;
    fn IOSurfaceGetBytesPerRow(surface: Ref) -> usize;
    fn IOSurfaceGetBytesPerElement(surface: Ref) -> usize;
    fn IOSurfaceGetAllocSize(surface: Ref) -> usize;
    fn IOSurfaceGetWidth(surface: Ref) -> usize;
    fn IOSurfaceGetHeight(surface: Ref) -> usize;
    fn IOSurfaceGetPixelFormat(surface: Ref) -> u32;
    fn IOSurfaceGetPlaneCount(surface: Ref) -> usize;
    fn IOSurfaceGetSeed(surface: Ref) -> u32;
}

#[repr(C)]
struct Range {
    location: isize,
    length: isize,
}

const UTF8: u32 = 0x0800_0100;
const INT32: isize = 3;
const INT64: isize = 4;
const BGRA: u32 = 0x4247_5241;
const LOCK_READ_ONLY: u32 = 1;
const DELIVER_IMMEDIATELY: isize = 4;
const POST_DELIVER_IMMEDIATELY: usize = 1;

/// One reference to a CoreFoundation object, released on drop.
pub(crate) struct Cf(NonNull<c_void>);

// SAFETY: every type held here is immutable once made or thread-safe by CoreFoundation's own
// word: strings, numbers, data, finished dictionaries, message ports and surfaces.
unsafe impl Send for Cf {}
unsafe impl Sync for Cf {}

impl Cf {
    /// Takes over a reference a `Create` or `Copy` call handed out.
    fn made(object: Ref) -> Option<Cf> {
        NonNull::new(object.cast_mut()).map(Cf)
    }

    /// A reference of our own to an object someone else holds.
    pub(crate) fn kept(object: Ref) -> Option<Cf> {
        let object = NonNull::new(object.cast_mut())?;
        // SAFETY: the caller's object is live for the call.
        unsafe { CFRetain(object.as_ptr()) };
        Some(Cf(object))
    }

    pub(crate) fn as_ref(&self) -> Ref {
        self.0.as_ptr()
    }
}

impl Clone for Cf {
    fn clone(&self) -> Self {
        // SAFETY: a live object.
        unsafe { CFRetain(self.as_ref()) };
        Cf(self.0)
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: this reference is ours.
        unsafe { CFRelease(self.as_ref()) }
    }
}

pub(crate) fn string(text: &str) -> Cf {
    // SAFETY: the bytes are valid UTF-8 for the length given.
    let made = unsafe {
        CFStringCreateWithBytes(
            std::ptr::null(),
            text.as_ptr(),
            text.len() as isize,
            UTF8,
            0,
        )
    };
    Cf::made(made).expect("a string from valid UTF-8")
}

/// The text of a CFString, when `object` is one and no longer than `max` UTF-16 units.
pub(crate) fn text(object: Ref, max: usize) -> Option<String> {
    // SAFETY: the type is checked before the object is read as a string, and the buffer is as
    // long as the call is told.
    unsafe {
        if object.is_null() || CFGetTypeID(object) != CFStringGetTypeID() {
            return None;
        }
        let length = CFStringGetLength(object);
        if length < 0 || length as usize > max {
            return None;
        }

        let mut bytes = vec![0u8; length as usize * 4];
        let mut used = 0isize;
        let range = Range {
            location: 0,
            length,
        };
        CFStringGetBytes(
            object,
            range,
            UTF8,
            b'?',
            0,
            bytes.as_mut_ptr(),
            bytes.len() as isize,
            &mut used,
        );
        bytes.truncate(used.max(0) as usize);

        String::from_utf8(bytes).ok()
    }
}

pub(crate) fn number(value: i64) -> Cf {
    // SAFETY: a 64-bit value read as one.
    let made = unsafe { CFNumberCreate(std::ptr::null(), INT64, (&raw const value).cast()) };
    Cf::made(made).expect("a number")
}

/// The value of a CFNumber, when `object` is one that holds a whole number.
pub(crate) fn whole(object: Ref) -> Option<i64> {
    // SAFETY: the type is checked first.
    unsafe {
        if object.is_null() || CFGetTypeID(object) != CFNumberGetTypeID() {
            return None;
        }
        let mut value = 0i64;
        (CFNumberGetValue(object, INT64, (&raw mut value).cast()) != 0).then_some(value)
    }
}

pub(crate) fn dictionary(pairs: &[(Ref, Ref)]) -> Cf {
    // SAFETY: the callbacks retain what's set, and every key and value is a live object.
    unsafe {
        let made = CFDictionaryCreateMutable(
            std::ptr::null(),
            0,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        for (key, value) in pairs {
            CFDictionarySetValue(made, *key, *value);
        }
        Cf::made(made).expect("a dictionary")
    }
}

/// A value out of a dictionary by a string key, borrowed from it.
pub(crate) fn value(dictionary: Ref, key: &str) -> Ref {
    // SAFETY: the type is checked first.
    unsafe {
        if dictionary.is_null() || CFGetTypeID(dictionary) != CFDictionaryGetTypeID() {
            return std::ptr::null();
        }
        CFDictionaryGetValue(dictionary, string(key).as_ref())
    }
}

pub(crate) fn array(items: &[Ref]) -> Cf {
    // SAFETY: the callbacks retain each live item.
    let made = unsafe {
        CFArrayCreate(
            std::ptr::null(),
            items.as_ptr(),
            items.len() as isize,
            &kCFTypeArrayCallBacks,
        )
    };
    Cf::made(made).expect("an array")
}

/// A copy of a CFData's bytes, when there are no more than `max`.
pub(crate) fn bytes(data: Ref, max: usize) -> Option<Vec<u8>> {
    if data.is_null() {
        return None;
    }
    // SAFETY: a message port hands its callback a CFData or nothing, and the pointer is good for
    // the length it reports.
    unsafe {
        let len = CFDataGetLength(data);
        if len <= 0 || len as usize > max {
            return None;
        }
        Some(std::slice::from_raw_parts(CFDataGetBytePtr(data), len as usize).to_vec())
    }
}

pub(crate) fn uuid() -> String {
    // SAFETY: both objects are made and released here.
    unsafe {
        let uuid = Cf::made(CFUUIDCreate(std::ptr::null())).expect("a uuid");
        let string = Cf::made(CFUUIDCreateString(std::ptr::null(), uuid.as_ref())).expect("text");
        text(string.as_ref(), 64).expect("a uuid's text")
    }
}

/// The app's name as its bundle gives it, or the program's file name outside a bundle. Never
/// empty: an empty app is how an id says "any app".
pub(crate) fn app_name() -> String {
    // SAFETY: the main bundle and the value are borrowed, never released.
    let bundled = unsafe {
        let bundle = CFBundleGetMainBundle();
        match bundle.is_null() {
            true => None,
            false => text(
                CFBundleGetValueForInfoDictionaryKey(bundle, string("CFBundleName").as_ref()),
                256,
            ),
        }
    };

    bundled
        .filter(|name| !name.is_empty())
        .or_else(|| {
            let program = std::env::current_exe().ok()?;
            Some(program.file_name()?.to_string_lossy().into_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "rox".into())
}

/// A serial queue a message port's callback runs on.
pub(crate) struct Queue(Ref);

// SAFETY: dispatch queues are thread-safe.
unsafe impl Send for Queue {}
unsafe impl Sync for Queue {}

impl Queue {
    pub(crate) fn new() -> Queue {
        // SAFETY: a static label and the default, serial, attributes.
        Queue(unsafe { dispatch_queue_create(c"rox-share syphon".as_ptr(), std::ptr::null()) })
    }

    /// Returns once everything queued before the call has run.
    pub(crate) fn drain(&self) {
        extern "C" fn nothing(_: *mut c_void) {}
        // SAFETY: a live queue, and never called from the queue itself.
        unsafe { dispatch_sync_f(self.0, std::ptr::null_mut(), nothing) }
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        // SAFETY: ours.
        unsafe { dispatch_release(self.0) }
    }
}

/// A message port under a name of ours, answering on a queue. `info` is handed to every call
/// of `callback` and has to outlive the port: `close` returns only when no call is running.
pub(crate) struct LocalPort {
    port: Cf,
    queue: Queue,
}

impl LocalPort {
    pub(crate) fn open(name: &str, callback: PortCallback, info: *mut c_void) -> Option<LocalPort> {
        let context = PortContext {
            version: 0,
            info,
            retain: std::ptr::null(),
            release: std::ptr::null(),
            copy_description: std::ptr::null(),
        };
        // SAFETY: the context is copied, and the name is a live string.
        let port = Cf::made(unsafe {
            CFMessagePortCreateLocal(
                std::ptr::null(),
                string(name).as_ref(),
                callback,
                &context,
                std::ptr::null_mut(),
            )
        })?;

        let queue = Queue::new();
        // SAFETY: both live.
        unsafe { CFMessagePortSetDispatchQueue(port.as_ref(), queue.0) };

        Some(LocalPort { port, queue })
    }

    pub(crate) fn close(self) {
        // SAFETY: ours to invalidate.
        unsafe { CFMessagePortInvalidate(self.port.as_ref()) };
        self.queue.drain();
    }
}

/// Another program's message port, by name. None when nothing holds that name.
pub(crate) struct RemotePort(Cf);

impl RemotePort {
    pub(crate) fn open(name: &str) -> Option<RemotePort> {
        // SAFETY: a live string.
        Cf::made(unsafe { CFMessagePortCreateRemote(std::ptr::null(), string(name).as_ref()) })
            .map(RemotePort)
    }

    /// False once the program that held it is gone.
    pub(crate) fn alive(&self) -> bool {
        // SAFETY: a live port object.
        unsafe { CFMessagePortIsValid(self.0.as_ref()) != 0 }
    }

    /// One message, with no answer waited for. False when it couldn't be queued in `timeout`
    /// seconds, which is what a program that stopped reading looks like.
    pub(crate) fn send(&self, kind: i32, payload: Option<&Cf>, timeout: f64) -> bool {
        let data = payload.map_or(std::ptr::null(), Cf::as_ref);
        // SAFETY: a live port, and no reply is asked for.
        let sent = unsafe {
            CFMessagePortSendRequest(
                self.0.as_ref(),
                kind,
                data,
                timeout,
                0.0,
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };
        sent == 0
    }
}

/// Starts calling `callback` with `observer` for every distributed notification named `name`.
pub(crate) fn observe(observer: *const c_void, name: &str, callback: NoteCallback) {
    // SAFETY: the observer is only an identity here, and the callback is a plain function.
    unsafe {
        CFNotificationCenterAddObserver(
            CFNotificationCenterGetDistributedCenter(),
            observer,
            callback,
            string(name).as_ref(),
            std::ptr::null(),
            DELIVER_IMMEDIATELY,
        );
    }
}

/// Posts a distributed notification. `object` and everything in `user_info` are property-list
/// types, which is all the distributed centre carries.
pub(crate) fn post(name: &str, object: Option<&Cf>, user_info: Option<&Cf>) {
    // SAFETY: live objects of the types the centre takes.
    unsafe {
        CFNotificationCenterPostNotificationWithOptions(
            CFNotificationCenterGetDistributedCenter(),
            string(name).as_ref(),
            object.map_or(std::ptr::null(), Cf::as_ref),
            user_info.map_or(std::ptr::null(), Cf::as_ref),
            POST_DELIVER_IMMEDIATELY,
        );
    }
}

/// What a surface says of itself. Another program made it, so none of it is trusted until
/// `Surface::readable` has held it to what a picture needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shape {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) stride: usize,
}

pub(crate) struct Surface(Cf);

impl Surface {
    /// A BGRA surface any program of the user can look up by id, which is how Syphon shares.
    pub(crate) fn global(width: u32, height: u32) -> Option<Surface> {
        let pairs = [
            (width as i32, unsafe { kIOSurfaceWidth }),
            (height as i32, unsafe { kIOSurfaceHeight }),
            (4, unsafe { kIOSurfaceBytesPerElement }),
            (BGRA as i32, unsafe { kIOSurfacePixelFormat }),
        ];
        // SAFETY: numbers made and released here, under keys that are static strings.
        unsafe {
            let numbers: Vec<(Ref, Cf)> = pairs
                .iter()
                .map(|(value, key)| {
                    let number =
                        CFNumberCreate(std::ptr::null(), INT32, (value as *const i32).cast());
                    (*key, Cf::made(number).expect("a number"))
                })
                .collect();
            let mut entries: Vec<(Ref, Ref)> = numbers
                .iter()
                .map(|(key, number)| (*key, number.as_ref()))
                .collect();
            entries.push((kIOSurfaceIsGlobal, kCFBooleanTrue));

            Cf::made(IOSurfaceCreate(dictionary(&entries).as_ref())).map(Surface)
        }
    }

    pub(crate) fn lookup(id: u32) -> Option<Surface> {
        // SAFETY: a lookup of an id that names nothing answers null.
        Cf::made(unsafe { IOSurfaceLookup(id) }).map(Surface)
    }

    /// A reference of our own to a surface rox's window draws into.
    pub(crate) fn kept(surface: *mut c_void) -> Option<Surface> {
        Cf::kept(surface).map(Surface)
    }

    /// Another reference to the same surface.
    pub(crate) fn again(&self) -> Surface {
        Surface(self.0.clone())
    }

    pub(crate) fn id(&self) -> u32 {
        // SAFETY: a live surface.
        unsafe { IOSurfaceGetID(self.0.as_ref()) }
    }

    /// Changes whenever the surface is written under its lock.
    pub(crate) fn seed(&self) -> u32 {
        // SAFETY: a live surface.
        unsafe { IOSurfaceGetSeed(self.0.as_ref()) }
    }

    /// The shape, when the surface is one plane of BGRA no larger than `max_side` whose rows
    /// and allocation hold what its size claims.
    pub(crate) fn readable(&self, max_side: usize) -> Result<Shape, Option<(usize, usize)>> {
        let surface = self.0.as_ref();
        // SAFETY: a live surface, asked only for what it says of itself.
        let (shape, format, element, planes, allocated) = unsafe {
            (
                Shape {
                    width: IOSurfaceGetWidth(surface),
                    height: IOSurfaceGetHeight(surface),
                    stride: IOSurfaceGetBytesPerRow(surface),
                },
                IOSurfaceGetPixelFormat(surface),
                IOSurfaceGetBytesPerElement(surface),
                IOSurfaceGetPlaneCount(surface),
                IOSurfaceGetAllocSize(surface),
            )
        };

        if shape.width == 0 || shape.height == 0 {
            return Err(None);
        }
        if shape.width > max_side || shape.height > max_side {
            return Err(Some((shape.width, shape.height)));
        }

        let row = shape.width * 4;
        let needed = shape
            .stride
            .checked_mul(shape.height - 1)
            .and_then(|above| above.checked_add(row));
        let holds = needed.is_some_and(|needed| needed <= allocated);
        // A server on an older Syphon framework names no format, and every client reads it
        // as BGRA all the same.
        let bgra = format == BGRA || format == 0;
        match bgra && element == 4 && planes <= 1 && shape.stride >= row && holds {
            true => Ok(shape),
            false => Err(None),
        }
    }

    /// Runs `work` on the surface's bytes under its lock. None when the lock is refused.
    pub(crate) fn locked<T>(&self, write: bool, work: impl FnOnce(*mut u8) -> T) -> Option<T> {
        let surface = self.0.as_ref();
        let options = if write { 0 } else { LOCK_READ_ONLY };
        // SAFETY: the base address is only used inside the lock.
        unsafe {
            if IOSurfaceLock(surface, options, std::ptr::null_mut()) != 0 {
                return None;
            }
            let base = IOSurfaceGetBaseAddress(surface);
            let done = (!base.is_null()).then(|| work(base));
            IOSurfaceUnlock(surface, options, std::ptr::null_mut());
            done
        }
    }
}
