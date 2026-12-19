#import <AppKit/AppKit.h>

int nrr_finder_enabled(void);
int nrr_is_default_text(void);
void nrr_manage_finder(void);
void nrr_request_plain_text(void (^completion)(BOOL changed, NSError *error));

static NSString *const welcomeCompleted = @"DidCompleteWelcome";

static inline BOOL shouldShowWelcome(BOOL completed, BOOL installed, BOOL enabled) {
    return !completed || !installed || !enabled;
}

void nrr_show_welcome(NSWindow *parent, BOOL firstLaunch, BOOL installed);
