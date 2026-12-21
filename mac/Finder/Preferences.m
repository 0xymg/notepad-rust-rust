#import <AppKit/AppKit.h>
#import <FinderSync/FinderSync.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

#import "WelcomePanel.h"

static UTType *plainText(void) {
    UTType *type = [UTType typeWithFilenameExtension:@"txt"];
    return type && !type.isDynamic ? type : UTTypePlainText;
}

// All entry points run on the AppKit main thread.
int nrr_finder_enabled(void) {
    return FIFinderSyncController.isExtensionEnabled ? 1 : 0;
}

static void showInstallHint(NSWindow *window) {
    NSAlert *alert = [NSAlert new];
    alert.messageText = @"Open NotepadRR from Applications";
    alert.informativeText = @"Copy NotepadRR to Applications, quit this copy and eject the installer. Open the installed app to set up Finder and file associations.";
    [alert addButtonWithTitle:@"Continue Editing"];
    [alert beginSheetModalForWindow:window completionHandler:nil];
}

void nrr_manage_finder(void) {
    if (!canConfigureCurrentMacApp()) {
        if (NSApp.keyWindow && !NSApp.keyWindow.attachedSheet) showInstallHint(NSApp.keyWindow);
        return;
    }
    [FIFinderSyncController showExtensionManagementInterface];
}

int nrr_is_default_text(void) {
    NSURL *handler = [NSWorkspace.sharedWorkspace URLForApplicationToOpenContentType:plainText()];
    return handler && [handler.URLByResolvingSymlinksInPath
        isEqual:NSBundle.mainBundle.bundleURL.URLByResolvingSymlinksInPath];
}

void nrr_request_plain_text(void (^completion)(BOOL changed, NSError *error)) {
    if (!canConfigureCurrentMacApp()) {
        completion(NO, nil);
        return;
    }
    [NSWorkspace.sharedWorkspace setDefaultApplicationAtURL:NSBundle.mainBundle.bundleURL
        toOpenContentType:plainText() completionHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            completion(nrr_is_default_text(), error);
        });
    }];
}

static void scheduleStartup(void);

// Wait for the editor to become key. A Finder New File launch can show a
// save panel first. Never put a setup sheet on that panel or stack sheets.
static BOOL tryStartupCheck(void) {
    NSWindow *window = NSApp.keyWindow;
    if (!window.isVisible || window.attachedSheet || window.sheetParent ||
        [window isKindOfClass:NSPanel.class]) return NO;
    if (!canConfigureCurrentMacApp()) {
        showInstallHint(window);
        return YES;
    }
    if (beginTextSetup(NSUserDefaults.standardUserDefaults, NSBundle.mainBundle.bundleURL)
        && !nrr_is_default_text()) {
        // Give the system consent panel priority over our own welcome sheet.
        nrr_request_plain_text(^(__unused BOOL changed, __unused NSError *error) {
            scheduleStartup();
        });
        return YES;
    }
    NSURL *plugins = NSBundle.mainBundle.builtInPlugInsURL;
    NSURL *extension = [plugins URLByAppendingPathComponent:@"NotepadRR.appex"];
    BOOL installed = extension && [NSBundle bundleWithURL:extension].executableURL != nil;
    BOOL completed = [NSUserDefaults.standardUserDefaults boolForKey:welcomeCompleted];
    if (shouldShowWelcome(completed, installed, nrr_finder_enabled(), !completed && nrr_is_default_text())) {
        nrr_show_welcome(window, !completed, installed);
    } else if (!completed) {
        [NSUserDefaults.standardUserDefaults setBool:YES forKey:welcomeCompleted];
    }
    return YES;
}

static void scheduleStartup(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (tryStartupCheck()) return;
        __block __weak id observer;
        observer = [NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidBecomeKeyNotification
            object:nil queue:NSOperationQueue.mainQueue usingBlock:^(__unused NSNotification *note) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    if (observer && tryStartupCheck()) {
                        [NSNotificationCenter.defaultCenter removeObserver:observer];
                        observer = nil;
                    }
                });
            }];
    });
}

void nrr_startup_check(void) {
    if ([NSBundle.mainBundle.bundleIdentifier isEqualToString:@"me.ymg.notepadrr"]) scheduleStartup();
}
