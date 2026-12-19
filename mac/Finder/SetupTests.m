#import "Preferences.m"
#import <assert.h>

int main(void) {
    @autoreleasepool {
        for (int mask = 0; mask < 16; ++mask) {
            BOOL installed = (mask & 1) != 0;
            BOOL enabled = (mask & 2) != 0;
            BOOL isDefault = (mask & 4) != 0;
            BOOL keepCurrent = (mask & 8) != 0;
            Setup result = setupNeeded(installed, enabled, isDefault, keepCurrent);
            assert((result == SetupMissing) == !installed);
            assert(!!(result & SetupFinder) == (installed && !enabled));
            assert(!!(result & SetupDefault) == (installed && !isDefault && !keepCurrent));
            assert((result == 0) == (installed && enabled && (isDefault || keepCurrent)));
        }
        NSLog(@"Finder and plain text setup checks passed");
    }
}
