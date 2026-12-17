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
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use rox_share::{Alpha, Directory, Picture, Receiver, Sender, SenderId, Status};

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRunLoopRun();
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
        let cases: [(&str, fn()); 5] = [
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
}
