// Local developer installs only. Never force-quit the editor or alter default handlers.
#import <AppKit/AppKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <stdio.h>
#include <string.h>

static NSRunningApplication *running(NSString *path) {
    for (NSRunningApplication *app in
         [NSRunningApplication runningApplicationsWithBundleIdentifier:@"me.ymg.notepadrr"]) {
        if ([app.bundleURL.path isEqualToString:path] && !app.terminated) return app;
    }
    return nil;
}

int main(int argc, const char **argv) {
    @autoreleasepool {
        if (argc < 3) return 2;
        NSString *path = @(argv[2]);
        if (argc == 4 && !strcmp(argv[1], "swap")) {
            if (running(path)) {
                fprintf(stderr, "NotepadRR is running. Finish saving and quit before retrying.\n");
                return 1;
            }
            if (renamex_np(argv[2], argv[3], RENAME_SWAP)) {
                perror("Cannot exchange app bundles");
                return 1;
            }
            return 0;
        }
        if (!strcmp(argv[1], "quit")) {
            NSRunningApplication *app = running(path);
            if (!app) return 0;
            [app terminate];
            NSDate *end = [NSDate dateWithTimeIntervalSinceNow:60];
            while (running(path) && end.timeIntervalSinceNow > 0) {
                [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.2]];
            }
            if (!running(path)) return 0;
            fprintf(stderr, "NotepadRR is still running. Installation cancelled.\n");
            return 1;
        }
        if (!strcmp(argv[1], "check")) {
            NSDate *end = [NSDate dateWithTimeIntervalSinceNow:15];
            while (!running(path).finishedLaunching && end.timeIntervalSinceNow > 0) {
                [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.2]];
            }
            NSWorkspace *ws = NSWorkspace.sharedWorkspace;
            NSURL *txt = [ws URLForApplicationToOpenContentType:UTTypePlainText];
            printf("Default plain-text editor: %s\n", txt.path.UTF8String ?: "unknown");
            if (!running(path).finishedLaunching) {
                fprintf(stderr, "Could not verify the installed window process.\n");
                return 1;
            }
            printf("Running %s\n", path.UTF8String);
            return 0;
        }
        return 2;
    }
}
