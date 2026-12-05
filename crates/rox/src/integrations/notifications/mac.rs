use std::path::{Path, PathBuf};

use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::Bool;
use objc2_foundation::{NSArray, NSBundle, NSError, NSString, NSURL};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNErrorCode, UNErrorDomain, UNMutableNotificationContent,
    UNNotificationAttachment, UNNotificationRequest, UNUserNotificationCenter,
};

use super::{Heard, Report};

const ID: &str = "now-playing";

// The notification centre raises an exception, not an error, in a process without a bundle.
pub(crate) fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

pub(crate) struct Toaster {
    center: Retained<UNUserNotificationCenter>,
    report: Report,
    covers: u64,
}

impl Toaster {
    pub(crate) fn new(report: Report) -> Toaster {
        Toaster {
            center: UNUserNotificationCenter::currentNotificationCenter(),
            report,
            covers: 0,
        }
    }

    // Asks once; after the first answer the centre returns the stored one without a prompt.
    pub(crate) fn enable(&mut self) {
        let report = self.report.clone();
        let answered = RcBlock::new(move |granted: Bool, error: *mut NSError| {
            // SAFETY: the centre passes nil or a valid NSError for the block's lifetime.
            if let Some(error) = unsafe { error.as_ref() } {
                report(Heard::Failed(error.localizedDescription().to_string()));
            }

            report(match granted.as_bool() {
                true => Heard::Allowed,
                false => Heard::Blocked,
            });
        });

        autoreleasepool(|_| {
            self.center
                .requestAuthorizationWithOptions_completionHandler(
                    UNAuthorizationOptions::Alert,
                    &answered,
                );
        });
    }

    pub(crate) fn show(&mut self, summary: &str, body: &str, cover: Option<&Path>) {
        let attachment = cover.and_then(|cover| self.attach(cover));

        autoreleasepool(|_| {
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(summary));
            content.setBody(&NSString::from_str(body));
            if let Some(attachment) = attachment {
                content.setAttachments(&NSArray::from_retained_slice(&[attachment]));
            }

            // The same identifier replaces the one already delivered.
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
                &NSString::from_str(ID),
                &content,
                None,
            );

            let report = self.report.clone();
            let added = RcBlock::new(move |error: *mut NSError| {
                // SAFETY: as in enable.
                if let Some(error) = unsafe { error.as_ref() } {
                    report(heard(error));
                }
            });
            self.center
                .addNotificationRequest_withCompletionHandler(&request, Some(&added));
        });
    }

    pub(crate) fn close(&mut self) {
        autoreleasepool(|_| {
            let ids = NSArray::from_retained_slice(&[NSString::from_str(ID)]);
            self.center
                .removePendingNotificationRequestsWithIdentifiers(&ids);
            self.center
                .removeDeliveredNotificationsWithIdentifiers(&ids);
        });
    }

    // The centre moves an attachment's file into its own store, so it gets a copy of the cover.
    fn attach(&mut self, cover: &Path) -> Option<Retained<UNNotificationAttachment>> {
        let extension = cover.extension()?.to_str()?;
        self.covers += 1;
        let copy: PathBuf = std::env::temp_dir().join(format!(
            "rox-notice-{}-{}.{extension}",
            std::process::id(),
            self.covers
        ));
        std::fs::copy(cover, &copy).ok()?;

        let attached = autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(copy.to_str()?));
            // SAFETY: no options dictionary, so there's nothing of the wrong type in it.
            unsafe {
                UNNotificationAttachment::attachmentWithIdentifier_URL_options_error(
                    &NSString::from_str("cover"),
                    &url,
                    None,
                )
            }
            .ok()
        });

        if attached.is_none() {
            let _ = std::fs::remove_file(&copy);
        }
        attached
    }
}

fn heard(error: &NSError) -> Heard {
    // SAFETY: UNErrorDomain is a constant string the framework exports.
    let domain = unsafe { UNErrorDomain };
    let ours = domain.is_some_and(|domain| &*error.domain() == domain);

    if ours && error.code() == UNErrorCode::NotificationsNotAllowed.0 {
        return Heard::Blocked;
    }
    Heard::Failed(error.localizedDescription().to_string())
}
