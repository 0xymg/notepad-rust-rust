#import <AppKit/AppKit.h>

int nrr_finder_enabled(void);
int nrr_is_default_text(void);
void nrr_manage_finder(void);
void nrr_request_plain_text(void (^completion)(BOOL changed, NSError *error));

static NSString *const welcomeCompleted = @"DidCompleteWelcome";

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
