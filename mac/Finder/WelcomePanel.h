#import <AppKit/AppKit.h>

int nrr_finder_enabled(void);
int nrr_is_default_text(void);
void nrr_manage_finder(void);
void nrr_request_plain_text(void (^completion)(BOOL changed, NSError *error));

static NSString *const welcomeCompleted = @"DidCompleteWelcome";

// A mounted installer or a translocated copy can disappear after launch.
// Keep other writable locations usable, including external Applications folders.
static inline BOOL canConfigureMac(NSURL *bundle, BOOL readOnly, NSString *identifier) {
    if (!bundle.isFileURL || readOnly || [identifier hasPrefix:@"me.ymg.notepadrr.check."]) return NO;
    NSString *path = bundle.URLByResolvingSymlinksInPath.path;
    return ![path containsString:@"/AppTranslocation/"] &&
           [path rangeOfString:@"^/Volumes/NotepadRR [0-9]+[.][0-9]+[.][0-9]+[^/]*/"
                       options:NSRegularExpressionSearch].location == NSNotFound;
}

static inline BOOL canConfigureCurrentMacApp(void) {
    NSBundle *app = NSBundle.mainBundle;
    NSNumber *readOnly = nil;
    [app.bundleURL getResourceValue:&readOnly forKey:NSURLVolumeIsReadOnlyKey error:nil];
    return canConfigureMac(app.bundleURL, readOnly.boolValue, app.bundleIdentifier);
}

// Do not take over again if the user later changes editors. A copy on a
// mounted installer or in a build directory must never become the default.
static inline BOOL beginTextSetup(NSUserDefaults *defaults, NSURL *bundle) {
    NSString *key = @"DidRequestPlainTextDefault";
    if ([defaults boolForKey:key]) return NO;
    NSString *path = bundle.URLByResolvingSymlinksInPath.path;
    if (![path hasPrefix:@"/Applications/"] &&
        ![path hasPrefix:[NSHomeDirectory() stringByAppendingString:@"/Applications/"]]) return NO;
    [defaults setBool:YES forKey:key];
    return YES;
}

static inline BOOL shouldShowWelcome(BOOL completed, BOOL installed, BOOL enabled, BOOL isDefault) {
    // A configured Mac can predate the first-run preference.
    return !installed || !enabled || (!completed && !isDefault);
}

void nrr_show_welcome(NSWindow *parent, BOOL firstLaunch, BOOL installed);
