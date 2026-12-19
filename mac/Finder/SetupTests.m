#import "WelcomePanel.h"
#import <assert.h>

int main(void) {
    // A fully configured installation skips onboarding, even on first launch.
    assert(!shouldShowWelcome(NO, YES, YES, YES));
    assert(shouldShowWelcome(NO, YES, YES, NO));
    // Once dismissed, changing the default editor never triggers a reminder.
    assert(!shouldShowWelcome(YES, YES, YES, YES));
    assert(!shouldShowWelcome(YES, YES, YES, NO));
    for (int done = 0; done <= 1; ++done) {
        for (int editor = 0; editor <= 1; ++editor) {
            assert(shouldShowWelcome(done, YES, NO, editor));
            assert(shouldShowWelcome(done, NO, NO, editor));
            assert(shouldShowWelcome(done, NO, YES, editor));
        }
    }
    NSLog(@"First launch and Finder reminder checks passed");
}
