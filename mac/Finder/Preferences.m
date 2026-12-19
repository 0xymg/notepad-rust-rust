#import <AppKit/AppKit.h>
#import <FinderSync/FinderSync.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

#import "WelcomePanel.h"

static NSString *appName(void) {
    return [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleDisplayName"] ?: @"NotepadRR";
}

static UTType *plainText(void) {
    UTType *type = [UTType typeWithFilenameExtension:@"txt"];
    return type && !type.isDynamic ? type : UTTypePlainText;
}

// All entry points run on the AppKit main thread.
int nrr_finder_enabled(void) {
    return FIFinderSyncController.isExtensionEnabled ? 1 : 0;
}

void nrr_manage_finder(void) {
    [FIFinderSyncController showExtensionManagementInterface];
}

int nrr_is_default_text(void) {
    NSURL *handler = [NSWorkspace.sharedWorkspace URLForApplicationToOpenContentType:plainText()];
    return handler && [handler.URLByResolvingSymlinksInPath
        isEqual:NSBundle.mainBundle.bundleURL.URLByResolvingSymlinksInPath];
}

void nrr_request_plain_text(void (^completion)(BOOL changed, NSError *error)) {
    [NSWorkspace.sharedWorkspace setDefaultApplicationAtURL:NSBundle.mainBundle.bundleURL
        toOpenContentType:plainText() completionHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            completion(nrr_is_default_text(), error);
        });
    }];
}

void nrr_default_text(void) {
    NSWindow *window = NSApp.keyWindow;
    if (!window || window.attachedSheet) return;
    NSAlert *prompt = [NSAlert new];
    if (nrr_is_default_text()) {
        prompt.messageText = [NSString stringWithFormat:@"%@ is already the default for plain text.", appName()];
        [prompt beginSheetModalForWindow:window completionHandler:nil];
        return;
    }
    prompt.messageText = [NSString stringWithFormat:@"Open plain text files with %@ by default?", appName()];
    prompt.informativeText = @"This applies to .txt and other files of the same macOS type. You can change it later in Finder → Get Info → Open with.";
    [prompt addButtonWithTitle:@"Set as Default"];
    [prompt addButtonWithTitle:@"Cancel"];
    [prompt beginSheetModalForWindow:window completionHandler:^(NSModalResponse result) {
        if (result != NSAlertFirstButtonReturn) return;
        nrr_request_plain_text(^(BOOL changed, NSError *error) {
            if (!window.isVisible || window.attachedSheet) return;
            NSAlert *status = [NSAlert new];
            status.messageText = changed ? [NSString stringWithFormat:@"%@ is now the default for plain text.", appName()]
                                         : @"The default app did not change.";
            if (!changed) status.informativeText = error.localizedDescription ?: @"Try Get Info → Open with → Change All on a .txt file.";
            [status beginSheetModalForWindow:window completionHandler:nil];
        });
    }];
}

// Wait for the editor to become key. A Finder New File launch can show a
// save panel first. Never put a setup sheet on that panel or stack sheets.
static BOOL tryStartupCheck(void) {
    NSWindow *window = NSApp.keyWindow;
    if (!window.isVisible || window.attachedSheet || window.sheetParent ||
        [window isKindOfClass:NSPanel.class]) return NO;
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

void nrr_startup_check(void) {
    if (![NSBundle.mainBundle.bundleIdentifier isEqualToString:@"me.ymg.notepadrr"]) return;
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
