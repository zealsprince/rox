//! Syphon through rox-share's own types: a receiver here and a sender in a child process, since
//! a process never opens its own server.
//!
//! macOS hands distributed notifications to the main thread's run loop, which the test
//! harness never runs. So this file is its own harness: the cases run on a thread while the
//! main thread runs the loop, as it does in the app.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    macos::main();
}

#[cfg(target_os = "macos")]
mod macos {
    use std::ffi::c_void;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    use rox_share::{
        Alpha, Directory, Picture, Receiver, Sender, SenderId, Status, Surface, Texture,
    };

    type Ref = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFBooleanTrue: Ref;

        fn CFRunLoopRun();
        fn CFDictionaryCreateMutable(
            allocator: Ref,
            capacity: isize,
            keys: *const c_void,
            values: *const c_void,
        ) -> Ref;
        fn CFDictionarySetValue(dictionary: Ref, key: Ref, value: Ref);
        fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
        fn CFRelease(object: Ref);
    }

    #[link(name = "IOSurface", kind = "framework")]
    unsafe extern "C" {
        static kIOSurfaceWidth: Ref;
        static kIOSurfaceHeight: Ref;
        static kIOSurfaceBytesPerElement: Ref;
        static kIOSurfacePixelFormat: Ref;
        static kIOSurfaceIsGlobal: Ref;

        fn IOSurfaceCreate(properties: Ref) -> Ref;
        fn IOSurfaceLock(surface: Ref, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceUnlock(surface: Ref, options: u32, seed: *mut u32) -> i32;
        fn IOSurfaceGetBaseAddress(surface: Ref) -> *mut u8;
        fn IOSurfaceGetBytesPerRow(surface: Ref) -> usize;
    }

    pub(super) fn main() {
        let args: Vec<String> = std::env::args().collect();
        let work: Box<dyn FnOnce() + Send> = match args.get(1).map(String::as_str) {
            Some("serve") => {
                let name = args[2].clone();
                Box::new(move || serve(&name))
            }
            _ => Box::new(cases),
        };
        std::thread::spawn(work);

        // SAFETY: the main thread's own run loop. The thread above ends the process.
        unsafe { CFRunLoopRun() };
    }

    fn cases() {
        let cases: [(&str, fn()); 6] = [
            (
                "pixels_sent_come_back_the_right_way_up_through_a_receiver",
                pixels_sent_come_back_the_right_way_up_through_a_receiver,
            ),
            (
                "premultiplied_pixels_go_out_straight",
                premultiplied_pixels_go_out_straight,
            ),
            (
                "a_server_is_listed_while_it_lives_and_a_new_size_reaches_the_receiver",
                a_server_is_listed_while_it_lives_and_a_new_size_reaches_the_receiver,
            ),
            (
                "a_receiver_opened_first_finds_the_server_when_it_starts",
                a_receiver_opened_first_finds_the_server_when_it_starts,
            ),
            (
                "a_process_never_lists_or_opens_its_own_server",
                a_process_never_lists_or_opens_its_own_server,
            ),
            (
                "a_texture_is_offered_as_it_is_and_a_frame_count_tells_a_new_one",
                a_texture_is_offered_as_it_is_and_a_frame_count_tells_a_new_one,
            ),
        ];

        let mut failed = 0;
        for (name, case) in cases {
            let passed = std::thread::spawn(case).join().is_ok();
            println!("test {name} ... {}", if passed { "ok" } else { "FAILED" });
            failed += usize::from(!passed);
        }

        println!("{} passed; {failed} failed", cases.len() - failed);
        std::process::exit(i32::from(failed > 0));
    }

    /// The other program: a sender under `name` that does what its stdin says, a line at a
    /// time, and stops when the line is `stop` or its parent is gone.
    fn serve(name: &str) {
        let mut sender = Some(Sender::start(name).unwrap());
        let mut drawn: Option<(Drawn, Arc<AtomicU64>)> = None;

        for line in std::io::stdin().lock().lines() {
            let line = line.unwrap_or_default();
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["pixels", width, height, alpha] => {
                    let alpha = match alpha {
                        "premultiplied" => Alpha::Premultiplied,
                        _ => Alpha::Straight,
                    };
                    let size = (width.parse().unwrap(), height.parse().unwrap());
                    if let Some(sender) = &sender {
                        sender.publish(picture(size.0, size.1, alpha));
                    }
                }

                // A surface as rox's window hands one over, and then another frame in it.
                ["texture", width, height, blue] => {
                    let size = (width.parse().unwrap(), height.parse().unwrap());
                    let made = Drawn::new(size.0, size.1);
                    made.fill(blue.parse().unwrap());
                    let frames = Arc::new(AtomicU64::new(1));

                    if let Some(sender) = &sender {
                        sender.publish(Picture::Texture(Texture {
                            // SAFETY: a live surface, held by `drawn` below.
                            surface: unsafe { Surface::retain(made.surface.cast_mut()) }.unwrap(),
                            width: size.0,
                            height: size.1,
                            generation: 1,
                            frames: frames.clone(),
                        }));
                    }
                    drawn = Some((made, frames));
                }

                ["redraw", blue] => {
                    if let Some((made, frames)) = &drawn {
                        made.fill(blue.parse().unwrap());
                        frames.fetch_add(1, Ordering::Relaxed);
                    }
                }

                ["stop"] => {
                    if let Some(sender) = sender.take() {
                        sender.stop();
                    }
                    println!("stopped");
                }

                _ => {}
            }
        }

        drop(sender);
        std::process::exit(0);
    }

    /// A global BGRA surface filled through its lock, standing in for one the GPU draws.
    struct Drawn {
        surface: Ref,
        width: u32,
        height: u32,
    }

    impl Drawn {
        fn new(width: u32, height: u32) -> Drawn {
            const INT32: isize = 3;
            const BGRA: i32 = 0x4247_5241;

            // SAFETY: plain CoreFoundation objects made and released here, and a surface
            // whose one reference the result owns.
            let surface = unsafe {
                let properties = CFDictionaryCreateMutable(
                    std::ptr::null(),
                    0,
                    &kCFTypeDictionaryKeyCallBacks,
                    &kCFTypeDictionaryValueCallBacks,
                );
                for (key, value) in [
                    (kIOSurfaceWidth, width as i32),
                    (kIOSurfaceHeight, height as i32),
                    (kIOSurfaceBytesPerElement, 4),
                    (kIOSurfacePixelFormat, BGRA),
                ] {
                    let number = CFNumberCreate(std::ptr::null(), INT32, (&raw const value).cast());
                    CFDictionarySetValue(properties, key, number);
                    CFRelease(number);
                }
                CFDictionarySetValue(properties, kIOSurfaceIsGlobal, kCFBooleanTrue);

                let surface = IOSurfaceCreate(properties);
                CFRelease(properties);
                surface
            };
            assert!(!surface.is_null());

            Drawn {
                surface,
                width,
                height,
            }
        }

        /// Straight-alpha BGRA, bottom row first: the last row in memory, which is the
        /// picture's top, is one colour and the rest another.
        fn fill(&self, blue: u8) {
            // SAFETY: the surface is locked for the write and each row is inside it.
            unsafe {
                assert_eq!(IOSurfaceLock(self.surface, 0, std::ptr::null_mut()), 0);
                let (base, stride) = (
                    IOSurfaceGetBaseAddress(self.surface),
                    IOSurfaceGetBytesPerRow(self.surface),
                );

                for y in 0..self.height as usize {
                    let row = std::slice::from_raw_parts_mut(
                        base.add(y * stride),
                        self.width as usize * 4,
                    );
                    let top = y == self.height as usize - 1;
                    for px in row.as_chunks_mut::<4>().0 {
                        *px = if top {
                            [blue, 100, 200, 255]
                        } else {
                            [10, 20, 40, 128]
                        };
                    }
                }

                IOSurfaceUnlock(self.surface, 0, std::ptr::null_mut());
            }
        }
    }

    impl Drop for Drawn {
        fn drop(&mut self) {
            // SAFETY: this reference is ours to give up.
            unsafe { CFRelease(self.surface) }
        }
    }

    /// A child running `serve`. Dropping it closes the child's stdin, which ends it.
    struct Other {
        child: Child,
        stdin: Option<ChildStdin>,
        stdout: BufReader<std::process::ChildStdout>,
    }

    impl Other {
        fn start(name: &str) -> Other {
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["serve", name])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            let stdin = child.stdin.take();
            let stdout = BufReader::new(child.stdout.take().unwrap());

            Other {
                child,
                stdin,
                stdout,
            }
        }

        fn say(&mut self, line: &str) {
            writeln!(self.stdin.as_mut().unwrap(), "{line}").unwrap();
        }

        fn stop(&mut self) {
            self.say("stop");
            let mut answer = String::new();
            self.stdout.read_line(&mut answer).unwrap();
            assert_eq!(answer.trim(), "stopped");
        }
    }

    impl Drop for Other {
        fn drop(&mut self) {
            self.stdin.take();
            let _ = self.child.wait();
        }
    }

    fn wait_for<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            if let Some(found) = f() {
                return found;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("timed out waiting for {what}");
    }

    // The top row is one colour and the rest another, so a flip shows.
    fn picture(width: u32, height: u32, alpha: Alpha) -> Picture {
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let top = i < width as usize;
            *px = if top {
                [200, 100, 50, 255]
            } else {
                [40, 20, 10, 128]
            };
        }

        Picture::Pixels {
            width,
            height,
            rgba: Arc::new(rgba),
            alpha,
        }
    }

    // An id with no app matches on the name alone.
    fn mine(tag: &str) -> SenderId {
        SenderId::named(format!("rox-share test {} {tag}", std::process::id()))
    }

    fn pixels_sent_come_back_the_right_way_up_through_a_receiver() {
        let id = mine("a");
        let mut other = Other::start(&id.name);
        let receiver = Receiver::open(&id, None).unwrap();
        other.say("pixels 64 32 straight");

        let frame = wait_for("a frame", || receiver.frame(0));
        assert_eq!((frame.width, frame.height), (64, 32));
        assert_eq!(&frame.rgba[..4], &[200, 100, 50, 255]);
        assert_eq!(&frame.rgba[frame.rgba.len() - 4..], &[40, 20, 10, 128]);
        assert!(matches!(receiver.status(), Status::Live { name } if name.ends_with(&id.name)));
    }

    fn premultiplied_pixels_go_out_straight() {
        let id = mine("b");
        let mut other = Other::start(&id.name);
        let receiver = Receiver::open(&id, None).unwrap();
        other.say("pixels 8 4 premultiplied");

        let frame = wait_for("a frame", || receiver.frame(0));
        assert_eq!(&frame.rgba[frame.rgba.len() - 4..], &[80, 40, 20, 128]);
    }

    fn a_server_is_listed_while_it_lives_and_a_new_size_reaches_the_receiver() {
        let id = mine("c");
        let directory = Directory::watch();
        let listed = |directory: &Directory| directory.senders().iter().any(|s| s.name == id.name);

        let mut other = Other::start(&id.name);
        let receiver = Receiver::open(&id, None).unwrap();
        other.say("pixels 16 16 straight");
        wait_for("the listing", || listed(&directory).then_some(()));
        let first = wait_for("a frame", || receiver.frame(0));

        other.say("pixels 32 8 straight");
        let second = wait_for("the new size", || {
            receiver.frame(first.serial).filter(|f| f.width == 32)
        });
        assert_eq!(second.height, 8);

        other.stop();
        wait_for("the name to go", || (!listed(&directory)).then_some(()));
        wait_for("the receiver to wait", || {
            (receiver.status() == Status::Waiting).then_some(())
        });
    }

    fn a_receiver_opened_first_finds_the_server_when_it_starts() {
        let id = mine("d");
        let receiver = Receiver::open(&id, None).unwrap();
        assert_eq!(receiver.status(), Status::Waiting);

        let mut other = Other::start(&id.name);
        other.say("pixels 4 4 straight");
        wait_for("a frame", || receiver.frame(0));
    }

    // A second copy of the program under the same name is another program, and this one's own
    // server never is.
    fn a_process_never_lists_or_opens_its_own_server() {
        let id = mine("e");
        let directory = Directory::watch();
        let listed = |directory: &Directory| {
            directory
                .senders()
                .iter()
                .filter(|s| s.name == id.name)
                .count()
        };

        let sender = Sender::start(&id.name).unwrap();
        sender.publish(picture(4, 4, Alpha::Straight));
        wait_for("this process's sender", || {
            matches!(sender.status(), Status::Live { .. }).then_some(())
        });
        let receiver = Receiver::open(&id, None).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(listed(&directory), 0);
        assert_eq!(receiver.status(), Status::Waiting);

        let mut other = Other::start(&id.name);
        other.say("pixels 8 8 straight");
        let frame = wait_for("the other copy's frame", || receiver.frame(0));
        assert_eq!(frame.width, 8);
        assert_eq!(listed(&directory), 1);

        // The other copy retiring takes its own server away and leaves this one's.
        other.stop();
        wait_for("the other copy to go", || {
            (listed(&directory) == 0).then_some(())
        });
        assert!(matches!(sender.status(), Status::Live { .. }));
    }

    // The sender copies nothing: the receiver reads the very surface it was handed.
    fn a_texture_is_offered_as_it_is_and_a_frame_count_tells_a_new_one() {
        let id = mine("f");
        let mut other = Other::start(&id.name);
        let receiver = Receiver::open(&id, None).unwrap();
        other.say("texture 16 8 50");

        let first = wait_for("a frame", || receiver.frame(0));
        assert_eq!((first.width, first.height), (16, 8));
        assert_eq!(&first.rgba[..4], &[200, 100, 50, 255]);
        assert_eq!(&first.rgba[first.rgba.len() - 4..], &[40, 20, 10, 128]);

        other.say("redraw 90");
        let second = wait_for("the next frame", || {
            receiver.frame(first.serial).filter(|f| f.rgba[2] == 90)
        });
        assert_eq!(&second.rgba[..4], &[200, 100, 90, 255]);
    }
}
