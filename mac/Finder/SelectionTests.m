#import "Selection.m"
#import <assert.h>

static void collect(void *context, const char *path) {
    NSMutableArray *paths = (__bridge NSMutableArray *)context;
    [paths addObject:[NSString stringWithUTF8String:path]];
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        NSArray *paths = @[@"/tmp/sample.csv", @"/tmp/İzmir #50% + report.csv"];
        if (argc == 3 && !strcmp(argv[1], "--receive")) {
            NSMutableArray *received = [NSMutableArray array];
            nrr_take_selection(argv[2], (__bridge void *)received, collect);
            assert(received.count == 2);
            for (NSUInteger i = 0; i < received.count; ++i) {
                assert([[received[i] precomposedStringWithCanonicalMapping] isEqual:paths[i]]);
            }
            nrr_take_selection(argv[2], (__bridge void *)received, collect);
            assert(received.count == 2);
            return 0;
        }
        assert([validatedPaths(@{@"created": NSDate.date, @"paths":paths}) isEqual:paths]);
        assert(!validatedPaths(@{@"created":[NSDate dateWithTimeIntervalSinceNow:-70], @"paths":paths}));
        assert(!validatedPaths(@{@"created":[NSDate dateWithTimeIntervalSinceNow:10], @"paths":paths}));
        for (id malformed in @[@[], @[@"relative"], @[@"//host/file"], @[@"file:///tmp/x"],
                               @[@"/tmp/good.csv", @"/tmp/bad\0.csv"], @[@42], @"path"]) {
            assert(!validatedPaths(@{@"created":NSDate.date, @"paths":malformed}));
        }
        assert(!NRRPublishSelection(@[]));
        assert(!NRRPublishSelection(@[[NSURL URLWithString:@"https://example.org/a.csv"]]));
        assert(!NRRPublishSelection(@[[NSURL fileURLWithPath:@"/tmp" isDirectory:YES]]));
        assert(!boardFor(@"nrr-open://selection/tmp/sample.csv"));
        assert(!boardFor(@"nrr-open://selection/12345678-1234-1234-1234-123456789012?path=x"));
        assert(!boardFor(@"nrr-new://text/tmp"));
        NSLog(@"Finder selection validation passed");
        // Some build sandboxes have no connection to the per-user pasteboard server.
        NSPasteboard *probe = [NSPasteboard pasteboardWithUniqueName];
        if (!probe) {
            NSLog(@"Skipping cross-board check (no pasteboard server)");
            return argc == 2 && !strcmp(argv[1], "--require-board") ? 1 : 0;
        }
        [probe releaseGlobally];
        NSURL *url = NRRPublishSelection(@[[NSURL fileURLWithPath:paths[0] isDirectory:NO],
                                           [NSURL fileURLWithPath:paths[1] isDirectory:NO]]);
        assert(url && ![url.absoluteString containsString:@"csv"]);
        // A separate process must be able to consume the private board exactly once.
        NSTask *receiver = [NSTask new];
        receiver.executableURL = [NSURL fileURLWithPath:NSProcessInfo.processInfo.arguments.firstObject];
        receiver.arguments = @[@"--receive", url.absoluteString];
        NSError *error = nil;
        if (![receiver launchAndReturnError:&error]) {
            NSLog(@"Could not start selection receiver: %@", error);
            return 1;
        }
        [receiver waitUntilExit];
        if (receiver.terminationStatus != 0) return 1;
        NSLog(@"Finder selection transfer and replay checks passed");
    }
}
