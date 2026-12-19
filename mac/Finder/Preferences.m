#import <AppKit/AppKit.h>
#import <FinderSync/FinderSync.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

static NSString *const keepEditor = @"KeepCurrentPlainTextEditor";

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

static void setDefaultText(NSWindow *window, BOOL manageFinder) {
    [NSWorkspace.sharedWorkspace setDefaultApplicationAtURL:NSBundle.mainBundle.bundleURL
        toOpenContentType:plainText() completionHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (!window.isVisible) return;
            BOOL changed = nrr_is_default_text();
            if (changed && manageFinder) {
                nrr_manage_finder();
                return;
            }
            NSAlert *status = [NSAlert new];
            status.messageText = changed ? [NSString stringWithFormat:@"%@ is now the default for plain text.", appName()]
                                         : @"The default app did not change.";
            if (!changed) status.informativeText = error.localizedDescription ?: @"Try Get Info → Open with → Change All on a .txt file.";
            if (manageFinder) [status addButtonWithTitle:@"Open Finder Settings…"];
            [status beginSheetModalForWindow:window completionHandler:^(NSModalResponse result) {
                if (manageFinder && result == NSAlertFirstButtonReturn) nrr_manage_finder();
            }];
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
        if (result == NSAlertFirstButtonReturn) setDefaultText(window, NO);
    }];
}

typedef NS_OPTIONS(NSUInteger, Setup) {
    SetupFinder = 1 << 0,
    SetupDefault = 1 << 1,
    SetupMissing = 1 << 2,
};

static Setup setupNeeded(BOOL installed, BOOL enabled, BOOL isDefault, BOOL keepCurrent) {
    if (!installed) return SetupMissing;
    Setup setup = enabled ? 0 : SetupFinder;
    if (!isDefault && !keepCurrent) setup |= SetupDefault;
    return setup;
}

static void showSetup(NSWindow *window, Setup setup) {
    NSAlert *alert = [NSAlert new];
    alert.alertStyle = NSAlertStyleWarning;
    if (setup == SetupMissing) {
        alert.messageText = @"Finder extension missing";
        alert.informativeText = [NSString stringWithFormat:@"Reinstall %@ from the full disk image to restore New File and Open with %@ in Finder.", appName(), appName()];
        [alert beginSheetModalForWindow:window completionHandler:nil];
        return;
    }
    BOOL finder = (setup & SetupFinder) != 0;
    BOOL offerDefault = (setup & SetupDefault) != 0;
    NSButton *choice = nil;
    if (finder) {
        alert.messageText = @"Finder extension is off";
        alert.informativeText = [NSString stringWithFormat:
            @"To show New File and Open with %@, open Login Items & Extensions → By App. Click ⓘ next to %@ and turn on File Provider (Finder on earlier macOS versions).", appName(), appName()];
        if (offerDefault) {
            NSString *title = [NSString stringWithFormat:@"Make %@ the default for .txt files", appName()];
            choice = [NSButton checkboxWithTitle:title target:nil action:nil];
            choice.state = NSControlStateValueOn;
            [choice sizeToFit];
            alert.accessoryView = choice;
        }
        [alert addButtonWithTitle:offerDefault ? @"Continue to Settings…" : @"Open Settings…"];
    } else {
        alert.alertStyle = NSAlertStyleInformational;
        alert.messageText = [NSString stringWithFormat:@"Use %@ for plain text files?", appName()];
        alert.informativeText = @"Open .txt files by default in this editor. You can change this later in Settings → Preferences → File Association.";
        [alert addButtonWithTitle:@"Set as Default"];
        [alert addButtonWithTitle:@"Keep Current Editor"];
    }
    [alert addButtonWithTitle:@"Not Now"].keyEquivalent = @"\033";
    [alert beginSheetModalForWindow:window completionHandler:^(NSModalResponse response) {
        BOOL proceed = response == NSAlertFirstButtonReturn;
        BOOL keep = finder ? (proceed && choice && choice.state == NSControlStateValueOff)
                           : response == NSAlertSecondButtonReturn;
        if (keep) [NSUserDefaults.standardUserDefaults setBool:YES forKey:keepEditor];
        if (!proceed) return;
        if (offerDefault && !keep) setDefaultText(window, finder);
        else if (finder) nrr_manage_finder();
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
    Setup setup = setupNeeded(installed, nrr_finder_enabled(), nrr_is_default_text(),
                              [NSUserDefaults.standardUserDefaults boolForKey:keepEditor]);
    if (setup) showSetup(window, setup);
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
