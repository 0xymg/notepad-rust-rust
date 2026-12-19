#import "WelcomePanel.h"
#import <assert.h>

int main(void) {
    // First launch always introduces both options, even after an upgrade.
    assert(shouldShowWelcome(NO, YES, YES));
    assert(shouldShowWelcome(NO, YES, NO));
    assert(shouldShowWelcome(NO, NO, NO));
    assert(shouldShowWelcome(NO, NO, YES));
    // File association is optional. Only Finder can trigger another reminder.
    assert(!shouldShowWelcome(YES, YES, YES));
    assert(shouldShowWelcome(YES, YES, NO));
    assert(shouldShowWelcome(YES, NO, NO));
    assert(shouldShowWelcome(YES, NO, YES));
    NSLog(@"First launch and Finder reminder checks passed");
}
