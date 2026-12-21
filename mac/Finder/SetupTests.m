#import "WelcomePanel.h"
#import <assert.h>

int main(void) {
    NSString *suite = [@"me.ymg.notepadrr.tests." stringByAppendingString:NSUUID.UUID.UUIDString];
    NSUserDefaults *settings = [[NSUserDefaults alloc] initWithSuiteName:suite];
    NSURL *installed = [NSURL fileURLWithPath:@"/Applications/NotepadRR.app"];
    NSString *identifier = @"me.ymg.notepadrr";
    assert(canConfigureMac(installed, NO, identifier));
    assert(!canConfigureMac(installed, YES, identifier));
    assert(!canConfigureMac(installed, NO, @"me.ymg.notepadrr.check.test-gpui-123"));
    assert(!canConfigureMac([NSURL fileURLWithPath:@"/Volumes/NotepadRR 0.9.52 (73)/NotepadRR.app"], NO, identifier));
    assert(!canConfigureMac([NSURL fileURLWithPath:@"/private/tmp/AppTranslocation/uuid/d/NotepadRR.app"], NO, identifier));
    assert(canConfigureMac([NSURL fileURLWithPath:@"/Volumes/Work/Applications/NotepadRR.app"], NO, identifier));
    assert(!beginTextSetup(settings, [NSURL fileURLWithPath:@"/Volumes/Setup/NotepadRR.app"]));
    assert(!beginTextSetup(settings, [NSURL fileURLWithPath:@"/tmp/NotepadRR.app"]));
    assert(beginTextSetup(settings, installed));
    assert(!beginTextSetup(settings, installed));
    [settings removePersistentDomainForName:suite];
    [settings setBool:YES forKey:welcomeCompleted];
    assert(beginTextSetup(settings, [NSURL fileURLWithPath:[NSHomeDirectory()
        stringByAppendingString:@"/Applications/NotepadRR.app"]]));
    assert(!beginTextSetup(settings, installed));
    [settings removePersistentDomainForName:suite];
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
